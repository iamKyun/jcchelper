//! Listen only for the end of a drag that began on our own handle. This does
//! not capture the mouse, disable legacy events, or put a hook in the game.
//! The existing Tauri foreground registration is put back on every exit.
use super::*;
use windows::Win32::UI::Input::{
    GetRawInputData, GetRegisteredRawInputDevices, RegisterRawInputDevices, HRAWINPUT, RAWINPUT,
    RAWINPUTDEVICE, RAWINPUTHEADER, RAWMOUSE, RIDEV_DEVNOTIFY, RIDEV_INPUTSINK, RIDEV_REMOVE,
    RID_INPUT, RIM_TYPEMOUSE,
};

const DEVICE_SIZE: u32 = size_of::<RAWINPUTDEVICE>() as u32;

fn registration() -> Option<Option<RAWINPUTDEVICE>> {
    // The app normally registers only the mouse and keyboard. Fall back to
    // normal window messages if any registration cannot be enumerated.
    let mut list = [RAWINPUTDEVICE::default(); 16];
    let mut len = list.len() as u32;
    let n = unsafe { GetRegisteredRawInputDevices(Some(list.as_mut_ptr()), &mut len, DEVICE_SIZE) };
    Some(
        list.get(..n as usize)?
            .iter()
            .copied()
            .find(|d| d.usUsagePage == 1 && d.usUsage == 2),
    )
}

pub(super) struct Release {
    active: RAWINPUTDEVICE,
    restore: RAWINPUTDEVICE,
    primary_up: u32,
}

impl Release {
    pub(super) fn listen(handle: HWND) -> Option<Self> {
        let old = registration()?;
        // Never displace a listener that asked for background or exclusive
        // access. Tauri's default is a foreground-only device notification.
        if old.is_some_and(|d| d.dwFlags != RIDEV_DEVNOTIFY) {
            return None;
        }
        let active = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: handle,
        };
        let restore = old.unwrap_or(RAWINPUTDEVICE {
            hwndTarget: HWND::default(),
            dwFlags: RIDEV_REMOVE,
            ..active
        });
        let primary_up = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
            RI_MOUSE_RIGHT_BUTTON_UP
        } else {
            RI_MOUSE_LEFT_BUTTON_UP
        };
        unsafe { RegisterRawInputDevices(&[active], DEVICE_SIZE) }.ok()?;
        Some(Self {
            active,
            restore,
            primary_up,
        })
    }

    pub(super) fn released(&self, msg: &MSG) -> bool {
        if msg.hwnd != self.active.hwndTarget || msg.message != WM_INPUT {
            return false;
        }
        let mut data = RAWINPUT::default();
        let mut bytes = size_of::<RAWINPUT>() as u32;
        // Only inspect the primary-up bit. No device ID, pointer deltas,
        // other buttons or raw events are retained or forwarded.
        let copied = unsafe {
            GetRawInputData(
                HRAWINPUT(msg.lParam.0 as _),
                RID_INPUT,
                Some(std::ptr::from_mut(&mut data).cast()),
                &mut bytes,
                size_of::<RAWINPUTHEADER>() as u32,
            )
        };
        copied != u32::MAX
            && copied as usize >= size_of::<RAWINPUTHEADER>() + size_of::<RAWMOUSE>()
            && data.header.dwType == RIM_TYPEMOUSE.0
            && unsafe { data.data.mouse.Anonymous.Anonymous.usButtonFlags as u32 } & self.primary_up
                != 0
    }
}

impl Drop for Release {
    fn drop(&mut self) {
        // If another component re-registered in the meantime, leave it alone.
        if registration().is_none_or(|current| current == Some(self.active)) {
            if self.restore.dwFlags == RIDEV_DEVNOTIFY
                && !unsafe { IsWindow(self.restore.hwndTarget.into()).as_bool() }
            {
                self.restore.dwFlags = RIDEV_REMOVE;
                self.restore.hwndTarget = HWND::default();
            }
            let _ = unsafe { RegisterRawInputDevices(&[self.restore], DEVICE_SIZE) };
        }
    }
}
