//! Optional CPU-only inference. Models stay local and live for the duration of a reader.
#[path = "augment_icons.rs"]
mod augment_icons;
#[cfg(test)]
#[path = "identity_replay.rs"]
mod board_comparison;
#[path = "vision/builtin.rs"]
pub(crate) mod builtin;
#[path = "identity.rs"]
mod identity;
#[path = "vision/shop_names.rs"]
mod shop_names;
use super::{normalize, pieces, readouts::rgb, shop, Pixels};
use anyhow::{ensure, Context, Result};
use ort::{session::Session, value::Tensor};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
#[cfg(test)]
use shop_names::name;
use shop_names::{square_pc_title, title, title_key};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::{Duration, Instant},
};

pub(crate) const RUNTIME: &str = "c7151fd9844ad7c7d18525f1177e9ef62d91e4a6ac3583d0be700554a2b2b1d6";
pub(crate) const AUGMENT_SPEC_BYTES: u64 = 256 * 1024;
pub(crate) const AUGMENT_MODEL_BYTES: u64 = 4 * 1024 * 1024;
pub(crate) const IDENTITY_SPEC_BYTES: u64 = 64 * 1024;
pub(crate) const IDENTITY_MODEL_BYTES: u64 = 2 * 1024 * 1024;
static RUNTIME_OK: OnceLock<(PathBuf, bool)> = OnceLock::new();

pub(crate) fn augment_digest(db: &Value) -> Option<String> {
    let hex = db["hex"].as_object()?;
    let mut rows = Vec::with_capacity(hex.len());
    for (id, value) in hex {
        let name = value.as_str()?;
        if !crate::data::valid_id(id) || name.trim().is_empty() {
            return None;
        }
        rows.push((id, name));
    }
    rows.sort_unstable();
    (rows.len() >= 2).then_some(())?;
    Some(digest(&serde_json::to_vec(&rows).ok()?))
}

pub(crate) fn digest(bytes: &[u8]) -> String {
    hex_digest(&Sha256::digest(bytes))
}
pub(crate) fn hex_digest(hash: &[u8]) -> String {
    use std::fmt::Write;
    hash.iter().fold(String::with_capacity(64), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn runtime(root: &Path) -> bool {
    let path = root.join("onnxruntime.dll");
    if !path.is_file() {
        return false;
    }
    let Ok(path) = path.canonicalize() else {
        return false;
    };
    if let Some((loaded, ok)) = RUNTIME_OK.get() {
        if !ok || *loaded == path {
            return *ok;
        }
    }
    // A damaged DLL must not prevent trying a verified manual installation.
    if !fs::metadata(&path).is_ok_and(|m| m.len() < 32 * 1024 * 1024)
        || !fs::read(&path).is_ok_and(|bytes| digest(&bytes) == RUNTIME)
    {
        return false;
    }
    RUNTIME_OK
        .get_or_init(|| {
            let ok = std::panic::catch_unwind(|| {
                ort::init_from(path.to_string_lossy()).commit().is_ok()
            })
            .unwrap_or(false);
            (path, ok)
        })
        .1
}

#[derive(Clone)]
struct Pack {
    dir: PathBuf,
    manifest: Value,
}
impl Pack {
    fn open(dir: PathBuf) -> Option<Self> {
        let file = dir.join("manifest.json");
        if !fs::metadata(&file).is_ok_and(|f| f.len() <= 128 * 1024) {
            return None;
        }
        let manifest = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
        Some(Self { dir, manifest })
    }

    // Both legacy sidecars and bundled classifiers bind the same JSON
    // specification to the exact ONNX bytes. Bundled pairs must also agree
    // with the enclosing pack's manifest.
    fn classifier<T: serde::de::DeserializeOwned>(
        dir: &Path,
        manifest: Option<&Value>,
        spec: &str,
        model: &str,
        limits: (u64, u64),
        sha256: impl FnOnce(&T) -> &str,
    ) -> Result<(Self, T)> {
        let json = dir.join(spec);
        ensure!((1..=limits.0).contains(&fs::metadata(&json)?.len()));
        ensure!((1..=limits.1).contains(&fs::metadata(dir.join(model))?.len()));
        let bytes = fs::read(json)?;
        let metadata = serde_json::from_slice(&bytes)?;
        let checksum = sha256(&metadata);
        if let Some(m) = manifest {
            ensure!(m[spec] == digest(&bytes) && m[model] == checksum);
        }
        let pack = Self {
            dir: dir.to_owned(),
            manifest: serde_json::json!({(model):checksum}),
        };
        // Validate the pair before selecting it. A damaged primary must
        // not mask a working manual fallback, even if its length is unchanged.
        pack.bytes(model)?;
        Ok((pack, metadata))
    }

    fn bytes(&self, name: &str) -> Result<Vec<u8>> {
        let path = self.dir.join(name);
        ensure!(fs::metadata(&path)?.len() < 32 * 1024 * 1024);
        let bytes = fs::read(path)?;
        ensure!(self.manifest[name].as_str() == Some(digest(&bytes).as_str()));
        Ok(bytes)
    }
    fn load(&self, name: &str) -> Result<Session> {
        let data = self.bytes(name)?;
        let session = Session::builder()?
            .with_intra_threads(1)?
            .with_inter_threads(1)?
            .with_intra_op_spinning(false)?
            .with_inter_op_spinning(false)?
            .commit_from_memory(&data)?;
        ensure!(session.inputs.len() == 1 && session.outputs.len() == 1);
        Ok(session)
    }
}
#[derive(Deserialize)]
pub(crate) struct Roster {
    set: u64,
    labels: Vec<(String, String)>,
}
pub(crate) fn labels(db: &Value) -> Result<Vec<(String, String)>> {
    let mut expected = Vec::new();
    for hero in db["heroes"].as_array().context("弈子")? {
        let id = hero["id"].as_str().context("编号")?;
        let name = hero["name"].as_str().context("名称")?;
        ensure!(crate::data::valid_id(id) && !name.trim().is_empty());
        expected.push((id.to_owned(), name.to_owned()));
    }
    expected.sort();
    ensure!(expected.len() > 30 && !expected.windows(2).any(|p| p[0].0 == p[1].0));
    Ok(expected)
}
pub(crate) fn check_labels(bytes: &[u8], db: &Value) -> Result<Roster> {
    let r: Roster = serde_json::from_slice(bytes)?;
    ensure!(Some(r.set) == db["set"].as_u64() && labels(db)? == r.labels);
    Ok(r)
}
fn roster(pack: &Pack, db: &Value) -> Result<Roster> {
    check_labels(&pack.bytes("names.json")?, db)
}

#[derive(Default, Debug)]
pub(crate) struct IdentityCoverage {
    pub active: Vec<String>,
    pub withdrawn: Vec<String>,
}

fn current_roster(db: &Value) -> Option<Roster> {
    Some(Roster {
        set: db["set"].as_u64()?,
        labels: labels(db).ok()?,
    })
}

#[cfg(test)]
pub(crate) fn check_models(dir: &Path, db: &Value) -> Result<()> {
    let manifest = serde_json::from_slice(&fs::read(dir.join("manifest.json"))?)?;
    ensure!(runtime(dir), "运行库不可用");
    let pack = Pack {
        dir: dir.to_owned(),
        manifest,
    };
    let labels = roster(&pack, db)?;
    let mut names = pack.load("names.onnx")?;
    let logits = names.run(ort::inputs![Tensor::from_array((
        [1, 1, 32, 128],
        vec![0f32; 4096]
    ))?])?;
    ensure!(logits[0].try_extract_tensor::<f32>()?.1.len() == labels.labels.len() + 1);
    let mut board = pack.load("board.onnx")?;
    let boxes = board.run(ort::inputs![Tensor::from_array((
        [1, 3, 288, 512],
        vec![0f32; 3 * 288 * 512]
    ))?])?;
    ensure!(**boxes[0].try_extract_tensor::<f32>()?.0 == [1, 5, 3024]);
    let mut ocr = Ocr::new(&pack)?;
    let result = ocr.net.run(ort::inputs![Tensor::from_array((
        [1, 3, 48, 128],
        vec![0f32; 3 * 48 * 128]
    ))?])?;
    ensure!(
        result[0].try_extract_tensor::<f32>()?.0.last().copied() == Some(ocr.chars.len() as i64)
    );
    if pack.manifest.get("identity.onnx").is_some() || pack.manifest.get("augments.onnx").is_some()
    {
        identity::Classifier::bundled(dir, &pack.manifest, &labels)
            .context("弈子模型清单")?
            .verify()?;
        augment_icons::Classifier::bundled(dir, &pack.manifest, db)
            .context("强化模型清单")?
            .verify()?;
    }
    Ok(())
}
struct Ocr {
    net: Session,
    chars: Vec<String>,
}
impl Ocr {
    fn new(pack: &Pack) -> Result<Self> {
        let net = pack.load("rec.onnx")?;
        let text = net.metadata()?.custom("character")?.context("字典")?;
        let mut chars = vec![String::new()];
        chars.extend(text.lines().map(String::from));
        chars.push(" ".into());
        ensure!(chars.len() == 6625);
        Ok(Self { net, chars })
    }
    fn read(&mut self, b: &Pixels, rect: Rect) -> Result<String> {
        let w = (rect.w * 48 / rect.h).clamp(1, 320);
        let pitch = w.max(128).next_multiple_of(32);
        let mut input = vec![0.0f32; 3 * 48 * pitch];
        for j in 0..48 {
            for i in 0..w {
                let x = rect.x + (2 * i + 1) * rect.w / (w * 2);
                let y = rect.y + (2 * j + 1) * rect.h / 96;
                let [r, g, blue] = rgb(b, x, y);
                for (k, c) in [blue, g, r].iter().enumerate() {
                    input[(k * 48 + j) * pitch + i] = f32::from(*c) / 127.5 - 1.;
                }
            }
        }
        let out = self.net.run(ort::inputs![Tensor::from_array((
            [1, 3, 48, pitch],
            input
        ))?])?;
        let (shape, data) = out[0].try_extract_tensor::<f32>()?;
        ensure!(shape.last().copied() == Some(self.chars.len() as i64));
        decode(data, &self.chars)
    }
}
fn decode(data: &[f32], chars: &[String]) -> Result<String> {
    let mut prev = 0;
    let mut text = String::new();
    for row in data.chunks_exact(chars.len()) {
        let (k, score) = row
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .context("CTC")?;
        if k != 0 && k != prev {
            ensure!(*score > 0.92 && score.is_finite());
            text.push_str(&chars[k]);
        }
        prev = k;
    }
    Ok(normalize(&text))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Rect {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    pc_width: Option<usize>,
}

#[derive(Default)]
pub(crate) struct Local {
    palette: shop::panel::Palette,
    pack: Option<Pack>,
    backup: Option<Pack>,
    name_pack: Option<Pack>,
    roster: Option<Roster>,
    identity: Option<identity::Classifier>,
    #[cfg(test)]
    pub(super) identity_calls: usize,
    augments: Option<augment_icons::Classifier>,
    board: OnceLock<Option<Session>>,
    names: OnceLock<Option<Session>>,
    #[cfg(test)]
    name_trial: Option<Session>,
    ocr: OnceLock<Option<Ocr>>,
    // Bounded per reader/season. Remember failed reads too, never persist input.
    titles: VecDeque<(Vec<u8>, Option<String>)>,
    last: Option<Instant>,
    slow: bool,
}
impl Local {
    pub(crate) fn open(icons: &Path, db: &Value) -> Self {
        let models = icons
            .parent()
            .and_then(Path::parent)
            .unwrap_or(icons)
            .join("models");
        let manual = || Pack::open(models.join("vision"));
        let (primary, backup) = match builtin::candidate(&models, db) {
            Some(pack) => (Some(pack), manual()),
            None => (manual().filter(|p| runtime(&p.dir)), None),
        };
        if let Some(pack) = primary {
            // Keep each network paired with its own manifest. Optional manual
            // files can only fill gaps in this reader, never replace a valid model.
            let sources = || std::iter::once(&pack).chain(backup.iter());
            let (name_pack, roster) = sources()
                .find_map(|p| {
                    let labels = roster(p, db).ok()?;
                    p.bytes("names.onnx").ok()?;
                    Some((p.clone(), labels))
                })
                .unzip();
            let augments = sources()
                .find_map(|p| augment_icons::Classifier::bundled(&p.dir, &p.manifest, db))
                .or_else(|| augment_icons::Classifier::open(&models, db));
            let identity = current_roster(db).and_then(|r| {
                sources()
                    .find_map(|p| identity::Classifier::bundled(&p.dir, &p.manifest, &r))
                    .or_else(|| identity::Classifier::open(&models, &r))
            });
            return Self {
                palette: shop::panel::Palette::from_db(db),
                augments,
                identity,
                pack: Some(pack),
                backup,
                name_pack,
                roster,
                ..Self::default()
            };
        }
        // Augment art has its own complete roster. A standalone installation
        // only needs a verified runtime, never a board or shop model.
        let augments = augment_icons::Classifier::open(&models, db)
            .filter(|_| runtime(&models.join("vision")) || runtime(&models.join("augments")));
        Self {
            augments,
            ..Self::default()
        }
    }
    pub(crate) fn augment_icons(&mut self, b: &Pixels) -> Vec<Vec<String>> {
        self.augments
            .as_mut()
            .map(|net| net.scan(b))
            .unwrap_or_default()
    }
    pub(super) fn identify(
        &mut self,
        pieces: &mut [pieces::Piece],
        high_res: bool,
        visible: impl Fn(&pieces::Piece) -> bool,
    ) {
        #[cfg(test)]
        {
            self.identity_calls += 1;
        }
        if let Some(model) = &mut self.identity {
            model.fill(pieces, high_res, visible);
        }
    }
    pub(super) fn status(&self, text: &mut String) {
        for (ok, label) in [
            (
                self.augments
                    .as_ref()
                    .is_some_and(augment_icons::Classifier::ready),
                "强化 CNN",
            ),
            (self.board.get().is_some_and(Option::is_some), "YOLO11n"),
            (self.names.get().is_some_and(Option::is_some), "卡名 CNN"),
            (self.ocr.get().is_some_and(Option::is_some), "PP-OCRv4"),
            (
                self.identity
                    .as_ref()
                    .is_some_and(identity::Classifier::ready),
                "弈子 CNN",
            ),
        ] {
            if ok {
                text.push_str(" · ");
                text.push_str(label)
            }
        }
    }
    pub(super) fn fill_shop(
        &mut self,
        b: &Pixels,
        strip: &mut shop::Strip,
        keys: &[(String, String)],
        band: bool,
    ) {
        if self.pack.is_none() || b.width < 1280 || b.width > 4096 {
            return;
        }
        // A fast probe may use the warm tiny classifier, but never loads a model or runs PP-OCR.
        if !band && self.roster.is_some() {
            self.names
                .get_or_init(|| self.name_pack.as_ref()?.load("names.onnx").ok());
        }
        let mut budget = 2;
        for i in 0..strip.ids.len() {
            if strip.ids[i].is_some() || strip.guarded(i) {
                continue;
            }
            let rect = title(b, strip.pc, strip.rail, i, band);
            if rect.is_some_and(|r| self.shop_title(b, r, strip, i, band, keys))
                || self.retry_glints(b, rect, strip, i, band, keys)
                || band
            {
                continue;
            }
            let Some(rect) = rect.filter(|r| !square_pc_title(*r)) else {
                continue;
            };
            let slot = &mut strip.ids[i];
            let key = title_key(b, rect);
            if let Some((_, remembered)) = self.titles.iter().find(|(k, _)| *k == key) {
                slot.clone_from(remembered);
                continue;
            }
            if budget == 0 {
                continue;
            }
            self.ocr.get_or_init(|| {
                Ocr::new(self.pack.as_ref()?)
                    .ok()
                    .or_else(|| Ocr::new(self.backup.as_ref()?).ok())
            });
            let Some(Some(ocr)) = self.ocr.get_mut() else {
                break;
            };
            budget -= 1;
            let pad = (rect.h / 9)
                .min(b.height - rect.y - rect.h)
                .min(b.width - rect.x - rect.w);
            let pad = pad.min(rect.x).min(rect.y);
            let padded = Rect {
                x: rect.x - pad,
                y: rect.y - pad,
                w: rect.w + 2 * pad,
                h: rect.h + 2 * pad,
                ..rect
            };
            if let Ok(s) = ocr.read(b, padded) {
                let mut hits = keys
                    .iter()
                    .filter(|(key, _)| *key == s && s.chars().count() >= 2);
                if let Some((_, id)) = hits.next() {
                    if hits.next().is_none() {
                        *slot = Some(id.clone());
                    }
                }
            }
            if self.titles.len() >= 24 {
                self.titles.pop_front();
            }
            self.titles.push_back((key, slot.clone()));
        }
    }
    pub(super) fn refine(&mut self, b: &Pixels, out: &mut Vec<pieces::Piece>, force: bool) {
        let Some(pack) = &self.pack else { return };
        if b.width < 1280 || !crate::viewport::wide(b.width, b.height) || out.len() >= 18 {
            return;
        }
        let interval = if self.slow { 4000 } else { 1700 };
        if !force
            && self
                .last
                .is_some_and(|t| t.elapsed() < Duration::from_millis(interval))
        {
            return;
        }
        self.board.get_or_init(|| {
            pack.load("board.onnx")
                .ok()
                .or_else(|| self.backup.as_ref()?.load("board.onnx").ok())
        });
        let Some(Some(net)) = self.board.get_mut() else {
            return;
        };
        let start = Instant::now();
        if let Ok(boxes) = detect(net, b) {
            pieces::recover(b, out, &boxes);
        }
        self.slow = start.elapsed() > Duration::from_millis(55);
        self.last = Some(start);
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Detection {
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
    pub score: f32,
}
impl Detection {
    fn iou(&self, other: &Self) -> f32 {
        let overlap = |a: f32, w: f32, b: f32, v: f32| {
            ((a + w / 2.).min(b + v / 2.) - (a - w / 2.).max(b - v / 2.)).max(0.)
        };
        let area = overlap(self.cx, self.w, other.cx, other.w)
            * overlap(self.cy, self.h, other.cy, other.h);
        area / (self.w * self.h + other.w * other.h - area).max(0.0001)
    }
}
fn detect(net: &mut Session, b: &Pixels) -> Result<Vec<Detection>> {
    const SIZE: usize = 512 * 288;
    let mut a = vec![0f32; SIZE * 3];
    for y in 0..288 {
        let v = (2 * y + 1) * b.height / 576;
        for x in 0..512 {
            let u = (2 * x + 1) * b.width / 1024;
            let [r, g, blue] = rgb(b, u, v);
            let i = y * 512 + x;
            a[i] = f32::from(r) / 255.;
            a[SIZE + i] = f32::from(g) / 255.;
            a[SIZE * 2 + i] = f32::from(blue) / 255.;
        }
    }
    let out = net.run(ort::inputs![Tensor::from_array(([1, 3, 288, 512], a))?])?;
    let (shape, data) = out[0].try_extract_tensor::<f32>()?;
    ensure!(**shape == [1, 5, 3024]);
    let mut candidates = Vec::new();
    for i in 0..3024 {
        let score = data[4 * 3024 + i];
        if !(0.48..=1.).contains(&score) {
            continue;
        }
        candidates.push(Detection {
            cx: data[i] / 512.,
            cy: data[i + 3024] / 288.,
            w: data[i + 6048] / 512.,
            h: data[i + 9072] / 288.,
            score,
        });
    }
    candidates.sort_unstable_by(|a, b| b.score.total_cmp(&a.score));
    let mut boxes = Vec::new();
    for d in candidates.into_iter().take(250) {
        if !boxes.iter().any(|other| d.iou(other) > 0.45) {
            boxes.push(d)
        }
    }
    Ok(boxes)
}

#[cfg(test)]
pub(crate) fn check_installed_classifiers(icons: &Path, db: &Value, fixtures: &Path) -> Result<()> {
    let mut local = Local::open(icons, db);
    let pixels = |file: &str| image::open(fixtures.join(file)).map(|im| im.to_rgba8());
    let shop = pixels("pc-reference-1.png")?;
    let board = pixels("pc_replay/s27.png")?;
    let frame = |im: &image::RgbaImage| {
        assert_eq!(im.dimensions(), (2560, 1440));
    };
    frame(&shop);
    frame(&board);
    let pc = Pixels {
        width: 2560,
        height: 1440,
        data: shop.as_raw(),
        stride: 2560 * 4,
        bgra: false,
    };
    assert_eq!(
        local.augment_icons(&pc),
        [vec!["1002"], vec!["10810", "20810"], vec!["20857"]]
    );
    let bars = Pixels {
        data: board.as_raw(),
        ..pc
    };
    let mut pieces = pieces::detect(&bars, pieces::BarStyle::Desktop);
    assert_eq!(pieces.len(), 10);
    local.identify(&mut pieces, true, |_| true);
    assert!(pieces.iter().any(|p| p.confidence == 86));
    let mut status = String::new();
    local.status(&mut status);
    assert!(status.contains("弈子 CNN") && status.contains("强化 CNN"));
    Ok(())
}

#[cfg(test)]
pub(super) fn named_experiment(root: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        (1..=48).contains(&name.len())
            && name.as_bytes()[0].is_ascii_alphanumeric()
            && name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')),
        "invalid local experiment name"
    );
    let root = root.canonicalize()?;
    let dir = root.join(name).canonicalize()?;
    ensure!(dir.parent() == Some(root.as_path()) && dir.is_dir());
    Ok(dir)
}

#[cfg(test)]
fn trial_directory(root: &Path, name: &str, model: &str) -> Result<PathBuf> {
    let dir = named_experiment(root, name)?;
    for file in [format!("{model}.json"), format!("{model}.onnx")] {
        let path = dir.join(file).canonicalize()?;
        ensure!(path.parent() == Some(dir.as_path()) && path.is_file());
    }
    Ok(dir)
}

#[cfg(test)]
impl Local {
    pub(super) fn select_replay_identity(&mut self) -> Result<()> {
        let Some(name) = std::env::var_os("BUDDY_IDENTITY_TRIAL") else {
            return Ok(());
        };
        let dir = trial_directory(
            Path::new("../.work/ml/identity-trials"),
            name.to_str().context("invalid identity trial name")?,
            "identity",
        )?;
        let labels = self
            .roster
            .as_ref()
            .context("missing checked Vision runtime or roster")?;
        let mut candidate = identity::Classifier::read(&dir, None, labels)
            .context("identity trial does not match this roster or manifest")?;
        candidate.verify()?;
        println!(
            "verified identity trial {}",
            dir.file_name().unwrap().to_string_lossy()
        );
        self.identity = Some(candidate);
        Ok(())
    }
}

#[cfg(test)]
impl Local {
    // Only the offline, masked PC shop tests opt into this candidate.
    // Reuse the checked pack's runtime. Neither install a DLL nor trust an
    // unverified pack or a trial with a different label ordering.
    pub(super) fn select_replay_names(&mut self, work: &Path) -> Result<String> {
        #[derive(Deserialize)]
        struct Trial {
            #[serde(flatten)]
            roster: Roster,
            sha256: String,
        }
        // Independent snapshots need a warm CNN even when the first row is
        // hidden. Do not warm OCR or seed the reader with another shop.
        let primary = self.name_pack.as_ref().context("missing shop model")?;
        self.names.get_or_init(|| primary.load("names.onnx").ok());
        let model = self
            .names
            .get_mut()
            .and_then(Option::as_mut)
            .context("missing warm shop model")?;
        let mode = std::env::var_os("BUDDY_NAME_MODE");
        let Some(name) = std::env::var_os("BUDDY_NAME_TRIAL") else {
            ensure!(mode.is_none(), "BUDDY_NAME_MODE requires BUDDY_NAME_TRIAL");
            return Ok("baseline".into());
        };
        let mode = mode.unwrap_or_else(|| "fill".into());
        let mode = mode.to_str().context("invalid shop name trial mode")?;
        ensure!(
            matches!(mode, "fill" | "replace"),
            "BUDDY_NAME_MODE must be fill or replace"
        );
        let name = name.to_str().context("invalid shop name trial")?;
        let dir = trial_directory(&work.join("ml/name-trials"), name, "names")?;
        let (pack, spec) = Pack::classifier::<Trial>(
            &dir,
            None,
            "names.json",
            "names.onnx",
            (128 * 1024, 8 * 1024 * 1024),
            |trial| &trial.sha256,
        )?;
        let roster = self.roster.as_ref().context("no checked name roster")?;
        ensure!(
            spec.roster.set == roster.set && spec.roster.labels == roster.labels,
            "shop name trial roster mismatch"
        );
        let mut candidate = pack.load("names.onnx")?;
        let input = Tensor::from_array(([1, 1, 32, 128], vec![0.0f32; 32 * 128]))?;
        {
            let out = candidate.run(ort::inputs![input])?;
            let (shape, scores) = out[0].try_extract_tensor::<f32>()?;
            ensure!(
                **shape == [1, roster.labels.len() as i64 + 1]
                    && scores.iter().all(|s| s.is_finite())
            );
        }
        if mode == "replace" {
            *model = candidate;
            self.name_trial = None;
        } else {
            self.name_trial = Some(candidate);
        }
        Ok(format!("{mode}:{name}"))
    }
}

#[cfg(test)]
impl super::Reader {
    pub(crate) fn clear_replay_previews(&mut self) -> Result<()> {
        self.local
            .identity
            .as_mut()
            .context("missing identity model")?
            .clear_previews();
        Ok(())
    }

    pub(crate) fn verify_replay_baseline(&mut self) -> Result<()> {
        self.local
            .identity
            .as_mut()
            .context("missing baseline identity model")?
            .verify()
    }

    pub(crate) fn select_replay_identity(&mut self) -> Result<()> {
        self.local.select_replay_identity()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_trial_requires_a_local_name_and_both_files() {
        let root = std::env::temp_dir().join(format!("buddy-identity-{}", std::process::id()));
        let trial = root.join("s19-study_01");
        fs::create_dir_all(&trial).unwrap();
        for bad in [
            "", ".", "..", "-other", "../other", "x/y", r"x\y", "x:y", "a.",
        ] {
            assert!(trial_directory(&root, bad, "identity").is_err());
        }
        fs::write(trial.join("identity.json"), b"{}").unwrap();
        assert!(trial_directory(&root, "s19-study_01", "identity").is_err());
        fs::write(trial.join("identity.onnx"), b"model").unwrap();
        assert_eq!(
            trial_directory(&root, "s19-study_01", "identity").unwrap(),
            trial.canonicalize().unwrap()
        );
        for key in ["identity.onnx", "identity.json"] {
            fs::remove_file(trial.join(key)).unwrap();
        }
        fs::remove_dir(trial).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn ctc_collapses_repeats_and_drops_uncertain_text() {
        let chars = ["", "提", "莫"].map(String::from);
        assert_eq!(
            decode(&[0., 1., 0., 0., 1., 0., 1., 0., 0., 0., 0., 1.], &chars).unwrap(),
            "提莫"
        );
        assert!(decode(&[0., 0.65, 0.35], &chars).is_err());
    }
    #[test]
    fn missing_pack_is_a_noop() {
        let v = Local::open(Path::new("nonexistent/metadata/img"), &Value::Null);
        assert!(v.pack.is_none());
        assert!(v.roster.is_none());
    }
    #[test]
    #[ignore = "requires installed model pack, season data and public and simulated 2K fixtures"]
    fn local_models_2k() -> Result<()> {
        let project = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let data = project.join(".work/sync-test");
        let mut db: Value = serde_json::from_slice(&fs::read(data.join("library.json"))?)?;
        let mut local = Local::open(&data.join("img"), &db);
        let pack = local.pack.as_ref().context("模型包")?;
        let names = local.roster.as_ref().context("赛季")?;
        db["heroes"][0]["name"] = Value::from("改名");
        assert!(roster(pack, &db).is_err());
        let mut net = pack.load("names.onnx")?;
        let mut ocr = Ocr::new(pack)?;
        let mut board = pack.load("board.onnx")?;
        let img = image::open(project.join(".work/full-sim.png"))?.to_rgba8();
        let px = |im: &image::RgbaImage| {
            assert_eq!(im.dimensions(), (2560, 1440));
        };
        px(&img);
        let b = Pixels {
            width: 2560,
            height: 1440,
            data: img.as_raw(),
            stride: 10240,
            bgra: false,
        };
        let mut hits = 0;
        let mut ocr_hits = 0;
        let expected = ["约里克", "凯尔", "卡尔萨斯", "安妮", "布隆"];
        for (i, &label) in expected.iter().enumerate() {
            let rect = title(&b, true, None, i, false).context("商店区域")?;
            if let Ok(id) = name(&mut net, &b, rect, names, false) {
                assert_eq!(
                    names.labels.iter().find(|(v, _)| *v == id).unwrap().1,
                    label
                );
                hits += 1;
            }
            if let Ok(s) = ocr.read(&b, rect) {
                if s == label {
                    ocr_hits += 1;
                }
            }
        }
        let keys = names
            .labels
            .iter()
            .map(|(id, n)| (normalize(n), id.clone()))
            .collect::<Vec<_>>();
        let mut strip = shop::Strip {
            pc: true,
            ..Default::default()
        };
        local.fill_shop(&b, &mut strip, &keys, false);
        let full = strip.ids.clone();
        let mut fallback = Local::open(&data.join("img"), &db);
        assert!(fallback.roster.is_none());
        let mut recovered = shop::Strip {
            pc: true,
            ..Default::default()
        };
        fallback.fill_shop(&b, &mut recovered, &keys, false);
        assert_eq!(fallback.titles.len(), 2);
        let initial = recovered.ids.clone();
        assert!(initial[0].is_some() && initial[1].is_some());
        recovered.ids = Default::default();
        fallback.fill_shop(&b, &mut recovered, &keys, false);
        assert_eq!(initial[..2], recovered.ids[..2]);
        assert_eq!(fallback.titles.len(), 4);
        let top = 1440 * 730 / 1000;
        let band = Pixels {
            data: &b.data[top * b.stride..],
            height: 1440 - top,
            ..b
        };
        let start = Instant::now();
        for _ in 0..30 {
            strip.ids = Default::default();
            local.fill_shop(&band, &mut strip, &keys, true);
        }
        println!(
            "2K / five names CNN {hits} CTC {ocr_hits} combined {} fast {} avg {:?}",
            full.iter().flatten().count(),
            strip.ids.iter().flatten().count(),
            start.elapsed() / 30
        );
        for ids in [&full, &strip.ids] {
            for (i, id) in ids.iter().enumerate() {
                if let Some(id) = id {
                    assert!(keys.contains(&(expected[i].into(), id.clone())));
                }
            }
        }
        assert!(hits >= 3 && ocr_hits >= 2 && full.iter().flatten().count() >= 4);
        let real = image::open(project.join(".work/full-board_ingame.png"))?.to_rgba8();
        px(&real);
        let real = Pixels {
            data: real.as_raw(),
            ..b
        };
        let boxes = detect(&mut board, &real)?;
        let mut pieces = pieces::detect(&real, pieces::BarStyle::Classic);
        let before = pieces.len();
        local.refine(&real, &mut pieces, true);
        assert!(pieces
            .iter()
            .filter(|p| p.recovered)
            .all(|p| p.name.is_none() && p.star == 0));
        let start = Instant::now();
        for _ in 0..15 {
            let _ = detect(&mut board, &real)?;
        }
        println!(
            "2K / public frame boxes {} bars {before} fused {} avg {:?}",
            boxes.len(),
            pieces.len(),
            start.elapsed() / 15
        );
        assert!(boxes.len() >= 3);
        // Hide one end of every health bar to exercise the detector rescue path.
        let mut damaged = real.data.to_vec();
        for p in pieces.iter().filter(|p| !p.recovered) {
            let x = p.x as usize * 2560 / 1000;
            let y = p.y as usize * 1440 / 1000;
            for row in y - 2..y + 14 {
                for col in x - 57..x - 9 {
                    let offset = row * real.stride + col * 4;
                    damaged[offset..offset + 3].fill(40);
                }
            }
        }
        let occluded = Pixels {
            data: &damaged,
            ..real
        };
        let mut partial = pieces::detect(&occluded, pieces::BarStyle::Classic);
        let baseline = partial.len();
        let detections = detect(&mut board, &occluded)?;
        pieces::recover(&occluded, &mut partial, &detections);
        println!(
            "2K / occluded original {before} bars {baseline} fused {}",
            partial.len()
        );
        assert!(partial.len() > baseline && partial.len() <= before);
        assert!(partial.iter().all(|p| pieces
            .iter()
            .any(|old| old.x.abs_diff(p.x) < 30 && old.y.abs_diff(p.y) < 30)));
        let blank = vec![0; 1440 * 10240];
        let empty = Pixels { data: &blank, ..b };
        let mut p = vec![];
        pieces::recover(&empty, &mut p, &boxes);
        assert!(p.is_empty());
        Ok(())
    }
}
