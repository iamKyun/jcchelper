use crate::viewport::Viewport;
use anyhow::{anyhow, bail, ensure, Context, Result};
use std::{
    mem::size_of,
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{factory, Interface, BOOL},
    Foundation::TimeSpan,
    Graphics::{
        Capture::*,
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{CloseHandle, HMODULE, HWND, LPARAM, RECT},
        Graphics::{Direct3D::D3D_DRIVER_TYPE_HARDWARE, Direct3D11::*, Dxgi::IDXGIDevice},
        System::{
            Diagnostics::ToolHelp::*,
            WinRT::{Direct3D11::*, Graphics::Capture::IGraphicsCaptureItemInterop},
        },
        UI::WindowsAndMessaging::*,
    },
};

/// BGRA from WGC or RGBA from a user-provided screenshot. Pixels are never serialized.
pub struct Pixels<'a> {
    pub data: &'a [u8],
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub bgra: bool,
}

impl Pixels<'_> {
    pub fn gray(&self, x: usize, y: usize) -> u8 {
        let p = &self.data[y * self.stride + x * 4..][..4];
        let (r, b) = if self.bgra {
            (p[2], p[0])
        } else {
            (p[0], p[2])
        };
        ((r as u16 * 3 + p[1] as u16 * 4 + b as u16) / 8) as u8
    }
}

// The PC client may use Unity's executable stem as its title. Only consider
// visible windows owned by jkchess_hd.exe (checked below) in either case.
fn is_game_title(title: &str) -> bool {
    title.starts_with("金铲铲之战") || title.eq_ignore_ascii_case("jkchess_hd")
}

// Window handles can be recycled. Only the exact visible game client can
// authorize live reads or receive an overlay, never the launcher or a popup.
pub(crate) fn foreground_client(hwnd: HWND, pid: u32) -> Option<RECT> {
    let mut actual = 0;
    let mut rect = RECT::default();
    unsafe {
        if hwnd.0.is_null() || pid == 0 || GetForegroundWindow() != hwnd {
            return None;
        }
        GetWindowThreadProcessId(hwnd, Some(&mut actual));
        if actual != pid || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return None;
        }
        GetClientRect(hwnd, &mut rect).ok()?;
    }
    (rect.right > 0 && rect.bottom > 0).then_some(rect)
}

struct Candidate {
    hwnd: HWND,
    pids: Vec<u32>,
}
unsafe extern "system" fn check_title(hwnd: HWND, arg: LPARAM) -> BOOL {
    let c = &mut *(arg.0 as *mut Candidate);
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if !c.pids.contains(&pid) || !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let mut name = [0u16; 128];
    let n = GetWindowTextW(hwnd, &mut name);
    let title = String::from_utf16_lossy(&name[..n as usize]);
    if is_game_title(&title) {
        c.hwnd = hwnd;
        if !IsIconic(hwnd).as_bool() {
            return BOOL(0);
        }
    }
    BOOL(1)
}

fn find_game() -> Result<HWND> {
    // Match the game executable before inspecting a window title. The launcher
    // has almost the same title and can remain in front of the client.
    let mut c = Candidate {
        hwnd: HWND::default(),
        pids: Vec::new(),
    };
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut row = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut row).is_ok();
        let target: Vec<_> = "jkchess_hd.exe".encode_utf16().collect();
        while ok {
            if row.szExeFile[target.len()] == 0
                && row.szExeFile[..target.len()]
                    .iter()
                    .zip(&target)
                    .all(|(&a, &b)| a < 128 && (a as u8).to_ascii_lowercase() == b as u8)
            {
                c.pids.push(row.th32ProcessID);
            }
            ok = Process32NextW(snap, &mut row).is_ok();
        }
        let _ = CloseHandle(snap);
        ensure!(!c.pids.is_empty(), "等待金铲铲 PC 版启动");
        let _ = EnumWindows(Some(check_title), LPARAM(&mut c as *mut Candidate as isize));
        ensure!(!c.hwnd.0.is_null(), "等待金铲铲 PC 版游戏窗口");
        ensure!(!IsIconic(c.hwnd).as_bool(), "游戏已最小化，还原窗口后继续");
    }
    Ok(c.hwnd)
}
pub struct Capture {
    window: HWND,
    pid: u32,
    item: GraphicsCaptureItem,
    size: SizeInt32,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    _device: IDirect3DDevice,
    cpu: ID3D11Texture2D,
    context: ID3D11DeviceContext,
    interval: u64,
}
pub(crate) enum Read<T> {
    Idle,
    Resized,
    Frame(T),
}

// The WinRT binding represents a successful null interface as Error::empty().
// A failed HRESULT must not look like a static frame pool to the live reader.
fn available<T>(result: windows::core::Result<T>) -> Result<Option<T>> {
    match result {
        Ok(frame) => Ok(Some(frame)),
        Err(e) if e.code() == windows::core::Error::empty().code() => Ok(None),
        Err(e) => Err(e.into()),
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
        let _ = self._device.Close();
    }
}
impl Capture {
    fn same_window(&self) -> bool {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(self.window, Some(&mut pid));
            pid == self.pid && IsWindowVisible(self.window).as_bool()
        }
    }

    pub fn background(&self) -> bool {
        self.same_window() && !self.foreground()
    }

    // Keep the game HWND and PID stable across a pool restart. Only frames
    // delivered by the newly opened session may resume a live game.
    pub fn restart(slot: &mut Option<Self>, interval: u64) -> Result<&Self> {
        let old = slot.take().context("等待游戏窗口")?;
        let (window, pid) = (old.window, old.pid);
        drop(old);
        let fresh = Self::open(window, interval)?;
        ensure!(fresh.pid == pid, "游戏进程已切换，正在重新识别");
        Ok(slot.insert(fresh))
    }

    pub fn refresh(slot: &mut Option<Self>, interval: u64) -> Result<&Self> {
        let existing = slot.as_ref().filter(|s| s.same_window());
        let hwnd = if let Some(active) = existing {
            ensure!(
                !unsafe { IsIconic(active.window) }.as_bool(),
                "游戏已最小化，还原窗口后继续"
            );
            active.window
        } else {
            find_game()?
        };
        if !slot.as_ref().is_some_and(|s| {
            existing.is_some() && s.window == hwnd && s.item.Size().ok() == Some(s.size)
        }) {
            *slot = None;
            *slot = Some(Self::open(hwnd, interval)?);
        }
        let this = slot.as_mut().unwrap();
        if this.interval != interval {
            this.set_interval(interval);
        }
        Ok(this)
    }
    pub fn set_interval(&mut self, ms: u64) {
        if self.interval == ms {
            return;
        }
        // Use a slightly faster capture cadence than the OCR timer so fresh frames are available.
        // Older systems lacking MinUpdateInterval keep their default cadence.
        let delay = if ms < 800 {
            ms.clamp(45, 380)
        } else {
            (ms / 2).clamp(400, 950)
        };
        let _ = self.session.SetMinUpdateInterval(TimeSpan {
            Duration: delay as i64 * 10_000,
        });
        self.interval = ms;
    }
    pub fn open(hwnd: HWND, interval: u64) -> Result<Self> {
        ensure!(
            GraphicsCaptureSession::IsSupported()?,
            "系统不支持窗口捕获，可导入截图"
        );
        unsafe {
            let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            let item: GraphicsCaptureItem = interop
                .CreateForWindow(hwnd)
                .context("无法捕获窗口，可改用无边框模式")?;
            let size = item.Size()?;
            ensure!(size.Width > 0 && size.Height > 0, "游戏窗口尚未就绪");
            let (mut dev, mut ctx) = (None, None);
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            )?;
            let dev = dev.context("无法创建图形设备")?;
            let context = ctx.context("无法建立图形上下文")?;
            let dxgi: IDXGIDevice = dev.cast()?;
            let d3d: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &d3d,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                2,
                size,
            )?;
            let session = pool.CreateCaptureSession(&item)?;
            let _ = session.SetIsCursorCaptureEnabled(false);
            let desc = D3D11_TEXTURE2D_DESC {
                Width: size.Width as u32,
                Height: size.Height as u32,
                MipLevels: 1,
                ArraySize: 1,
                Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..Default::default()
            };
            let mut stage = None;
            dev.CreateTexture2D(&desc, None, Some(&mut stage))?;
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let mut this = Self {
                pid,
                window: hwnd,
                item,
                size,
                pool,
                session,
                _device: d3d,
                context,
                cpu: stage.context("无法分配读回纹理")?,
                interval: 0,
            };
            this.set_interval(interval);
            this.session.StartCapture()?;
            Ok(this)
        }
    }
    pub fn read<T>(&self, process: impl FnOnce(Pixels<'_>) -> Result<T>) -> Result<T> {
        match self.board(process)? {
            Read::Frame(frame) => Ok(frame),
            Read::Idle => bail!("暂时没有画面，请检查全屏模式或窗口状态"),
            Read::Resized => bail!("窗口分辨率已改变，正在重新适配"),
        }
    }
    pub fn target(&self) -> (isize, u32) {
        (self.window.0 as isize, self.pid)
    }
    pub fn foreground(&self) -> bool {
        foreground_client(self.window, self.pid).is_some()
    }
    pub fn foreground_at(&self, area: Viewport) -> bool {
        foreground_client(self.window, self.pid).is_some_and(|rect| {
            (rect.right as usize, rect.bottom as usize) == area.client
                && self.item.Size().ok() == Some(self.size)
        })
    }
    // A static surface may exhaust the WGC queue without losing the window.
    // Only the live reader can decide whether a previous pin is still valid.
    pub(crate) fn board<T>(
        &self,
        process: impl FnOnce(Pixels<'_>) -> Result<T>,
    ) -> Result<Read<T>> {
        self.read_region(None, process)
    }
    // Never wait on a static game frame. A layout change requires a full read.
    pub fn shop<T>(
        &self,
        area: Viewport,
        process: impl FnOnce(Pixels<'_>) -> Result<T>,
    ) -> Result<Read<T>> {
        self.read_region(Some(area), process)
    }
    fn read_region<T>(
        &self,
        shop: Option<Viewport>,
        process: impl FnOnce(Pixels<'_>) -> Result<T>,
    ) -> Result<Read<T>> {
        let deadline = Instant::now() + Duration::from_millis(1450);
        let mut frame = loop {
            if let Some(frame) = available(self.pool.TryGetNextFrame())? {
                break frame;
            }
            if shop.is_some() || Instant::now() >= deadline {
                return Ok(Read::Idle);
            }
            thread::sleep(Duration::from_millis(24));
        };
        if let Ok(newer) = self.pool.TryGetNextFrame() {
            let _ = frame.Close();
            frame = newer;
        }
        if frame.ContentSize()? != self.size {
            frame.Close()?;
            return Ok(Read::Resized);
        }
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let (w, h) = (self.size.Width as usize, self.size.Height as usize);
        let mut rect = RECT::default();
        unsafe {
            GetClientRect(self.window, &mut rect)?;
        }
        let (cw, ch) = (rect.right as usize, rect.bottom as usize);
        let (left, top, width, height) =
            if cw > 0 && ch > 0 && cw <= w && ch <= h && w - cw <= 64 && h - ch <= 154 {
                let pad = (w - cw) / 2;
                (pad, (h - ch).saturating_sub(pad), cw, ch)
            } else {
                (0, 0, w, h)
            };
        if shop.is_some_and(|old| old.client != (width, height)) {
            frame.Close()?;
            return Ok(Read::Resized);
        }
        unsafe {
            let texture: ID3D11Texture2D = access.GetInterface()?;
            let copy = |(x, y, sw, sh): (usize, usize, usize, usize)| -> Result<()> {
                ensure!(
                    x + sw <= width && y + sh <= height && sw > 0 && sh > 0,
                    "画面位置无效"
                );
                let area = D3D11_BOX {
                    left: (left + x) as u32,
                    top: (top + y) as u32,
                    front: 0,
                    right: (left + x + sw) as u32,
                    bottom: (top + y + sh) as u32,
                    back: 1,
                };
                self.context.CopySubresourceRegion(
                    &self.cpu,
                    0,
                    x as u32,
                    y as u32,
                    0,
                    &texture,
                    0,
                    Some(&area),
                );
                Ok(())
            };
            if let Some(area) = shop {
                copy(area.shop())?;
                if let Some(edges) = area.probe_edges() {
                    for edge in edges {
                        copy(edge)?;
                    }
                }
            } else {
                copy((0, 0, width, height))?;
            }
            frame.Close()?;
        }
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            self.context
                .Map(&self.cpu, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        }
        struct Guard<'a>(&'a Capture);
        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                unsafe {
                    self.0.context.Unmap(&self.0.cpu, 0);
                }
            }
        }
        let _guard = Guard(self);
        let stride = mapped.RowPitch as usize;
        if mapped.pData.is_null() || stride < w * 4 {
            return Err(anyhow!("无法取得窗口像素"));
        }
        // All borrowed pixels expire before Unmap. No second desktop-sized CPU buffer.
        let data =
            unsafe { std::slice::from_raw_parts(mapped.pData as *const u8, stride * height) };
        let src = Pixels {
            data,
            width,
            height,
            stride,
            bgra: true,
        };
        let pixels = if let Some(area) = shop {
            // detect() reads exactly the edges staged above, or no pixels
            // on a standard widescreen client. Never expose stale shop data.
            if area != Viewport::detect(&src) {
                return Ok(Read::Resized);
            }
            area.shop_pixels(&src)
        } else {
            src
        };
        process(pixels).map(Read::Frame)
    }
}

#[test]
fn idle_is_a_null_frame_not_a_failed_capture() {
    assert_eq!(available(Ok(7)).unwrap(), Some(7));
    assert_eq!(
        available::<u8>(Err(windows::core::Error::empty())).unwrap(),
        None
    );
    let failed = windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL);
    assert!(available::<u8>(Err(failed)).is_err());
}

#[test]
fn accepts_client_titles_only() {
    assert!(is_game_title("金铲铲之战"));
    assert!(is_game_title("金铲铲之战 PC版"));
    assert!(is_game_title("jkchess_hd"));
    assert!(is_game_title("JKCHESS_HD"));
    for name in [
        "",
        "jkchess",
        "jkchess_hd Launcher",
        "jkchess_hd.exe",
        "金铲铲搭子",
    ] {
        assert!(!is_game_title(name));
    }
}
