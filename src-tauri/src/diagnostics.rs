//! Local, opt-in match diagnostics. Only the capture worker can start a file.
//! Never serialize a Frame, a dispatch message, player text, or Rig wire data.
use crate::reader::{shop::Strip, Frame};
use chrono::{DateTime, Local};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{sync_channel, SyncSender},
        Arc, Mutex,
    },
};
const LIMIT: u64 = 12 * 1024 * 1024;
const KEEP: usize = 10;
const PREF: &str = "match-diagnostics.json";

struct Event {
    at: DateTime<Local>,
    game: u64,
    serial: u64,
    kind: &'static str,
    data: Value,
    missed: u64,
}
// The painter can finish during the worker's final foreground check. Only
// hold receipts for that exact publication, never a frame or a future event.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BoardKey {
    pub serial: u64,
    pub publication: u64,
}
struct StagedBoard {
    key: BoardKey,
    at: DateTime<Local>,
    receipts: Vec<(DateTime<Local>, Value)>,
    skipped: u64,
}
#[derive(Default)]
struct Current {
    game: u64,
    stage: u8,
    serial: Option<u64>,
    publication: u64,
    staged: Option<StagedBoard>,
    active: bool,
    request: Option<u64>,
    version: String,
    set: u64,
}
pub struct Log {
    enabled: AtomicBool,
    current: Mutex<Current>,
    tx: SyncSender<Event>,
    missed: AtomicU64,
    base: PathBuf,
    failed: Arc<AtomicBool>,
}

pub(crate) fn clean(line: &str) -> String {
    // Keep only short display labels. Never persist service URLs, credentials,
    // arbitrary ASCII payloads or raw error strings.
    if line.contains(['@', '\\', '{', '}', '=', ':'])
        || line.contains("//")
        || line.contains("sk-")
        || line.contains("Bearer")
        || line
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|t| t.len() > 15)
    {
        return String::new();
    }
    line.chars().filter(|c| !c.is_control()).take(150).collect()
}
fn valid_round(s: &str) -> bool {
    matches!(s.as_bytes(), [b'1'..=b'9', b'-', b'1'..=b'7'])
}

impl Log {
    pub fn new(base: &Path) -> Self {
        let enabled = fs::read(base.join("profile").join(PREF))
            .ok()
            .is_some_and(|v| v == b"true");
        let (tx, rx) = sync_channel::<Event>(256);
        let failed = Arc::new(AtomicBool::new(false));
        let error = failed.clone();
        let folder = base.join("logs").join("matches");
        std::thread::spawn(move || {
            crate::low_priority();
            let mut writer = Writer::default();
            while let Ok(event) = rx.recv() {
                if writer.accept(&folder, event).is_err() {
                    error.store(true, Relaxed);
                }
            }
        });
        Self {
            enabled: AtomicBool::new(enabled),
            current: Mutex::default(),
            tx,
            missed: AtomicU64::new(0),
            base: base.to_owned(),
            failed,
        }
    }
    pub fn directory(&self) -> PathBuf {
        self.base.join("logs").join("matches")
    }
    pub fn enabled(&self) -> bool {
        self.enabled.load(Relaxed)
    }
    pub fn active(&self) -> bool {
        self.current.lock().unwrap().active
    }
    pub fn failed(&self) -> bool {
        self.failed.swap(false, Relaxed)
    }
    pub fn configure(&self, on: bool) -> io::Result<()> {
        let dir = self.base.join("profile");
        fs::create_dir_all(&dir)?;
        fs::write(dir.join(PREF), if on { "true" } else { "false" })?;
        self.enabled.store(on, Relaxed);
        if !on {
            self.end("disabled", None);
        }
        Ok(())
    }
    fn emit(&self, s: &Current, kind: &'static str, data: Value) {
        self.emit_at(s, kind, data, Local::now());
    }
    fn emit_at(&self, s: &Current, kind: &'static str, data: Value, at: DateTime<Local>) {
        let missed = self.missed.swap(0, Relaxed);
        if self
            .tx
            .try_send(Event {
                at,
                game: s.game,
                serial: s.serial.unwrap_or_default(),
                kind,
                data,
                missed,
            })
            .is_err()
        {
            self.missed.fetch_add(missed + 1, Relaxed);
        }
    }
    fn close(&self, s: &mut Current, why: &str, place: Option<u8>) {
        s.staged = None;
        if s.active {
            self.emit(
                s,
                "end",
                json!({"reason":why,"place":place.filter(|p|(1..=8).contains(p))}),
            );
            s.active = false;
            s.request = None;
            s.serial = None;
            s.stage = 0;
        }
    }
    pub fn end(&self, why: &str, place: Option<u8>) {
        self.close(&mut self.current.lock().unwrap(), why, place);
    }
    pub fn gap(&self, why: &str) {
        if !self.enabled() {
            return;
        }
        let mut s = self.current.lock().unwrap();
        s.staged = None;
        if s.active && s.serial.is_some() {
            self.emit(&s, "gap", json!({"reason":why}));
            s.serial = None;
        }
    }
    // Called under the overlay lock. No image work or disk I/O here.
    pub fn prepare(&self, key: BoardKey) {
        if !self.enabled() {
            return;
        }
        let mut s = self.current.lock().unwrap();
        if self.enabled()
            && key.publication >= s.publication
            && s.staged
                .as_ref()
                .is_none_or(|b| key.publication > b.key.publication)
        {
            s.staged = Some(StagedBoard {
                key,
                at: Local::now(),
                receipts: Vec::new(),
                skipped: 0,
            });
        }
    }
    pub fn hud(&self, key: BoardKey, data: Value) {
        if !self.enabled() {
            return;
        }
        let mut s = self.current.lock().unwrap();
        if !self.enabled() {
            return;
        }
        if let Some(pending) = &mut s.staged {
            if pending.key == key {
                // Keep a first draw and a possible withdrawal. Bound this
                // even if the worker stalls; report overflow like a full tx.
                if pending.receipts.len() == 2 {
                    pending.receipts.pop();
                    pending.skipped = pending.skipped.saturating_add(1);
                }
                pending.receipts.push((Local::now(), data));
            }
        } else if s.active && s.serial == Some(key.serial) && key.publication >= s.publication {
            s.publication = key.publication;
            self.emit(&s, "hud", data);
        }
    }
    pub fn board(&self, f: &Frame, key: BoardKey, ms: u128, rolling: bool, db: &Value) {
        if !self.enabled() {
            return;
        }
        if f.replay || f.scout || f.lineup_page.is_some() {
            self.gap(if f.replay {
                "replay"
            } else if f.scout {
                "scout"
            } else {
                "lineup_page"
            });
            return;
        }
        if f.season_mismatch.is_some() {
            self.end("season", None);
            return;
        }
        if f.finished {
            self.end("settled", f.place);
            return;
        }
        let round = f.round.as_deref().filter(|s| valid_round(s));
        if !f.matched
            || f.draft
            || round.is_none()
                && f.units.is_empty()
                && f.shop.is_empty()
                && f.economy.level.is_none()
        {
            self.gap(if f.draft { "draft" } else { "unreadable" });
            return;
        }
        let stage = round.map(|s| s.as_bytes()[0] - b'0').unwrap_or(0);
        let e = &f.economy;
        let version = db["version"].as_str().unwrap_or_default();
        let set = db["set"].as_u64().unwrap_or_default();
        let mut s = self.current.lock().unwrap();
        if !self.enabled() || s.staged.as_ref().is_none_or(|pending| pending.key != key) {
            return;
        }
        let pending = s.staged.take().unwrap();
        let serial = key.serial;
        if s.active
            && (s.version != version
                || s.set != set
                || s.stage >= 2 && stage == 1
                || s.stage >= 4 && round == Some("2-1") && e.level.is_some_and(|n| n <= 4))
        {
            self.close(&mut s, "new_game", None);
        }
        if !s.active {
            s.game += 1;
            s.active = true;
            s.version = version.into();
            s.set = set;
            s.serial = Some(serial);
            self.emit_at(&s,"start",json!({"schema":1,"app":env!("BUDDY_APP_VERSION"),"set":set,"version":version,"size":[f.width,f.height]}),pending.at);
        }
        if stage > 0 {
            s.stage = stage;
        }
        s.serial = Some(serial);
        s.publication = key.publication;
        let pieces: Vec<_> = f
            .pieces
            .iter()
            .map(|p| {
                json!({"id":p.name,"bench":p.slot.map(|n|n+1),"star":p.star,
            "confidence":p.confidence,"recovered":p.recovered,"xy":[p.x,p.y]})
            })
            .collect();
        let uncertain = f
            .pieces
            .iter()
            .filter(|p| p.name.is_none() || p.confidence < 82 || p.star == 0)
            .count();
        let mut missing = Vec::new();
        for (key, missing_value) in [
            ("round", round.is_none()),
            ("level", e.level.is_none() || e.level_held),
            ("gold", e.gold.is_none()),
            ("hp", e.hp.is_none()),
        ] {
            if missing_value {
                missing.push(key);
            }
        }
        self.emit_at(&s,"board",json!({"round":round,"combat":f.combat,"rolling":rolling,"level":e.level,"gold":e.gold,"hp":e.hp,
            "levelHeld":e.level_held,"xp":e.xp,"pieces":pieces,"items":f.items,"traits":f.traits,"shop":f.strip.ids,"empty":f.strip.empty,"missions":f.missions,"choices":f.choices,
            "picked":f.picked,"augmentIcons":f.augment_icons,"streak":f.streak,"events":f.events,"uncertain":uncertain,"missing":missing,"inferred":f.inferred,"readMs":ms}),pending.at);
        for (i, (at, data)) in pending.receipts.into_iter().enumerate() {
            if i > 0 && pending.skipped > 0 {
                self.missed.fetch_add(pending.skipped, Relaxed);
            }
            self.emit_at(&s, "hud", data, at);
        }
    }
    pub fn shop(
        &self,
        strip: &Strip,
        serial: u64,
        ms: u128,
        watch_mask: Option<u8>,
        supplement_ms: Option<u128>,
    ) -> bool {
        if !self.enabled() {
            return false;
        }
        let mut s = self.current.lock().unwrap();
        s.staged = None;
        if s.active && s.serial.is_some() {
            s.serial = Some(serial);
            self.emit(
                &s,
                "shop",
                json!({"slots":strip.ids,"empty":strip.empty,"gold":strip.gold,"readMs":ms,"watchMask":watch_mask,"supplementMs":supplement_ms}),
            );
            return true;
        }
        false
    }
    pub fn event(&self, serial: u64, kind: &'static str, data: Value) {
        if !self.enabled() {
            return;
        }
        let s = self.current.lock().unwrap();
        if s.active && s.serial == Some(serial) {
            self.emit(&s, kind, data);
        }
    }
    pub fn outcome(&self, msg: &Value) {
        let (Some(request), Some(status)) = (msg["request"].as_u64(), msg["status"].as_str())
        else {
            return;
        };
        if !matches!(
            status,
            "cancel" | "accepted" | "stale" | "rejected" | "blocked"
        ) {
            return;
        }
        let mut s = self.current.lock().unwrap();
        if self.enabled() && s.active && s.request == Some(request) {
            self.emit(&s, "ai_status", json!({"request":request,"status":status}));
            if status != "cancel" {
                s.request = None;
            }
        }
    }
    #[cfg(feature = "smoke")]
    pub fn sample(plan: &Value) -> Option<Value> {
        Advice::deserialize(plan).ok().map(Advice::safe)
    }
    pub fn advice(&self, msg: &Value) {
        if !self.enabled() {
            return;
        }
        if let (Some(serial), Ok(plan)) =
            (msg["serial"].as_u64(), Advice::deserialize(&msg["plan"]))
        {
            self.event(serial, "plan", plan.safe());
        }
    }
    pub fn ask(&self, serial: Option<u64>, request: u64) -> Option<u64> {
        if !self.enabled() {
            return None;
        }
        let mut s = self.current.lock().unwrap();
        if !s.active || s.serial.is_none() || serial != s.serial {
            return None;
        }
        s.request = Some(request);
        self.emit(&s, "ai_request", json!({"request":request}));
        Some(s.game)
    }
    pub fn reply(&self, game: u64, serial: Option<u64>, data: &Value) {
        let s = self.current.lock().unwrap();
        if !self.enabled() || !s.active || s.game != game {
            return;
        }
        let mut lines = data["text"].as_str().unwrap_or_default().lines();
        let error = data["error"].as_str().map(|e| {
            if e.contains("取消") {
                "cancelled"
            } else if e.contains("超时") {
                "timeout"
            } else if e.contains("限流") {
                "rate_limit"
            } else if e.contains("授权") {
                "auth"
            } else if e.contains("连接") || e.contains("接口") {
                "network"
            } else {
                "rejected"
            }
        });
        self.emit(
            &s,
            "ai_reply",
            json!({"request":data["request"],"origin":serial,"changed":s.serial!=serial,
            "ms":data["ms"],"calls":data["calls"],"tools":data["tools"],"error":error,
            "reasoningSent":data["reasoningSent"].as_str().filter(|s|matches!(*s,
                "default"|"none"|"enabled"|"minimal"|"low"|"medium"|"high"|"xhigh"|"max")),
            "reasoningFallback":data["reasoningFallback"]==true,
            "proposedMark":crate::board_mark::BoardMark::checked(&data["mark"]),
            "markerSource":data["review"]["marker"].as_str().filter(|s|matches!(*s,"linked"|"model")),
            "action":lines.next().map(clean),"reason":lines.next().map(clean)}),
        );
    }
}

type Movement = (String, Option<String>, Option<u8>, Vec<String>, Vec<String>);
// Explicit fields only. No full context, configuration, history, OCR, or free-form notes.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Advice {
    round: String,
    locked: bool,
    lineup: Vec<String>,
    gear: Vec<(String, String, Option<String>, String)>,
    action: String,
    why: String,
    budget: String,
    next: String,
    strategy: Vec<String>,
    level: Option<u8>,
    gold: Option<u16>,
    hp: Option<u16>,
    target: Option<u8>,
    level_cost: Option<u16>,
    level_at: Option<u16>,
    reserve: Option<u16>,
    roll_id: Option<String>,
    roll_max: Option<u16>,
    stop: Option<u16>,
    shop: Vec<String>,
    buy: Vec<String>,
    carry: Option<String>,
    augments: Vec<String>,
    pressure: Option<f64>,
    protection: Option<u16>,
    checking_investment: bool,
    streak: Option<i16>,
    compared: Option<u8>,
    stronger: Option<u8>,
    loss: Option<u16>,
    phase: String,
    progress: Option<u16>,
    panel: bool,
    ready: bool,
    confirm: bool,
    estimated: Option<u16>,
    goal: Vec<String>,
    tenth: Option<String>,
    moves: Vec<Movement>,
    manual: bool,
    ai: bool,
}
impl Advice {
    fn safe(self) -> Value {
        let id = |s: String| {
            if crate::data::valid_id(&s) {
                s
            } else {
                String::new()
            }
        };
        let ids = |v: Vec<String>| {
            v.into_iter()
                .take(20)
                .map(id)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        };
        let labels = |v: Vec<String>| {
            v.into_iter()
                .take(12)
                .map(|s| clean(&s))
                .collect::<Vec<_>>()
        };
        let changes=self.moves.into_iter().take(10).map(|(add,off,count,gain,lose)|json!({
            "in":id(add),"out":off.map(id),"estimate":count,"gain":labels(gain),"lose":labels(lose)
        })).collect::<Vec<_>>();
        let gear = self
            .gear
            .into_iter()
            .take(3)
            .map(|(item, owner, now, mode)| {
                json!({
                    "item":id(item),"owner":id(owner),"receiver":now.map(id),"mode":clean(&mode)
                })
            })
            .collect::<Vec<_>>();
        let quest=(!self.phase.is_empty()).then(||json!({"phase":clean(&self.phase),"count":self.progress,"panel":self.panel,
            "estimated":self.estimated,"ready":self.ready,"manualUnlock":self.confirm,"target":ids(self.goal),"tenth":self.tenth.map(id)}));
        json!({"round":clean(&self.round),"locked":self.locked,"lineup":ids(self.lineup),"carry":self.carry.map(id),
            "action":clean(&self.action),"why":clean(&self.why),"budget":clean(&self.budget),"next":clean(&self.next),
            "rules":labels(self.strategy),"level":self.level,"gold":self.gold,"hp":self.hp,"manual":self.manual,
            "targetLevel":self.target,"levelCost":self.level_cost,"levelAt":self.level_at,"reserve":self.reserve,
            "roll":{"id":self.roll_id.map(id),"max":self.roll_max,"stop":self.stop},
            "shopTargets":ids(self.shop),"buy":ids(self.buy),"augments":ids(self.augments),"pressure":self.pressure,
            "protection":self.protection.filter(|n|matches!(n,0|80)),"checkingInvestment":self.checking_investment,
            "streak":self.streak.filter(|n|(-30..=30).contains(n)),"compared":self.compared.filter(|n|*n<=7),
            "stronger":self.stronger.filter(|n|*n<=7),"loss":self.loss,"quest":quest,"moves":changes,"gear":gear,"ai":self.ai})
    }
}

#[derive(Default)]
struct Writer {
    file: Option<File>,
    game: u64,
    bytes: u64,
    seq: u64,
    last: HashMap<&'static str, Value>,
    pending: Option<(String, String)>,
}
fn prune(dir: &Path) -> io::Result<()> {
    let mut files: Vec<_> = fs::read_dir(dir)?
        .flatten()
        .filter(|f| {
            let name = f.file_name();
            let n = name.to_string_lossy();
            n.strip_prefix("match-")
                .and_then(|s| s.strip_suffix(".jsonl"))
                .is_some_and(|s| {
                    s.len() == 19
                        && s.as_bytes().iter().enumerate().all(|(i, b)| {
                            if i == 8 || i == 15 {
                                *b == b'-'
                            } else {
                                b.is_ascii_digit()
                            }
                        })
                })
                && f.file_type().is_ok_and(|t| t.is_file())
        })
        .map(|e| e.path())
        .collect();
    files.sort_unstable();
    for path in files.iter().rev().skip(KEEP) {
        fs::remove_file(path)?;
    }
    Ok(())
}
impl Writer {
    fn accept(&mut self, dir: &Path, mut e: Event) -> io::Result<()> {
        if e.kind == "start" {
            *self = Self::default();
            fs::create_dir_all(dir)?;
            let name = format!("match-{}.jsonl", e.at.format("%Y%m%d-%H%M%S-%3f"));
            let mut target = dir.join(name);
            for _ in 0..100 {
                match File::create_new(&target) {
                    Ok(file) => {
                        self.file = Some(file);
                        break;
                    }
                    Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                        e.at += chrono::Duration::milliseconds(1);
                        target =
                            dir.join(format!("match-{}.jsonl", e.at.format("%Y%m%d-%H%M%S-%3f")));
                    }
                    Err(err) => return Err(err),
                }
            }
            if self.file.is_none() {
                return Err(io::Error::other("cannot open log"));
            }

            self.game = e.game;
            prune(dir)?;
        }
        if self.game != e.game || self.file.is_none() {
            return Ok(());
        }
        if e.kind == "gap" || e.missed > 0 {
            self.last.clear();
            self.pending = None;
        }
        if e.kind == "board"
            && self
                .last
                .get("board")
                .is_some_and(|p| p["round"] != e.data["round"])
        {
            self.pending = None;
        }
        if e.kind == "shop" {
            self.last.remove("plan");
            self.last.remove("board");
        }
        if e.kind == "board" {
            self.last.remove("shop");
        }
        if e.kind == "plan" {
            self.pending = e.data["moves"][0]["in"]
                .as_str()
                .filter(|id| !id.is_empty())
                .map(|id| {
                    (
                        id.into(),
                        e.data["moves"][0]["out"]
                            .as_str()
                            .unwrap_or_default()
                            .into(),
                    )
                });
        }
        if e.kind == "board" {
            if let Some((add, off)) = &self.pending {
                let field = |id: &str| {
                    crate::data::list(&e.data["pieces"]).iter().any(|p| {
                        p["bench"].is_null()
                            && p["id"] == id
                            && p["confidence"].as_u64().is_some_and(|n| n >= 82)
                    })
                };
                let benched = |id: &str| {
                    crate::data::list(&e.data["pieces"]).iter().any(|p| {
                        p["bench"].is_number()
                            && p["id"] == id
                            && p["confidence"].as_u64().is_some_and(|n| n >= 82)
                    })
                };
                if field(add)
                    && !benched(add)
                    && (off.is_empty() || !field(off) && benched(off))
                    && e.data["uncertain"] == 0
                    && e.data["combat"] == false
                {
                    e.data["observedChange"] = json!({"in":add,"out":off});
                    self.pending = None;
                }
            }
        }
        if matches!(e.kind, "board" | "plan" | "hud" | "shop") {
            let mut key = e.data.clone();
            if let Some(obj) = key.as_object_mut() {
                obj.remove("readMs");
                obj.remove("observedChange");
                if matches!(e.kind, "shop" | "hud") {
                    // A return to the same five IDs after a full read is a new
                    // observation. Its native receipt references this serial.
                    obj.insert("serial".into(), json!(e.serial));
                }
            }
            if e.kind == "board" {
                if let Some(pieces) = key["pieces"].as_array_mut() {
                    for p in pieces {
                        if let Some(obj) = p.as_object_mut() {
                            obj.remove("xy");
                            obj.remove("confidence");
                        }
                    }
                }
            }
            if self.last.get(e.kind) == Some(&key) && e.data["observedChange"].is_null() {
                return Ok(());
            }
            self.last.insert(e.kind, key);
        }
        self.seq += 1;
        let mut line = serde_json::to_vec(
            &json!({"time":e.at.to_rfc3339_opts(chrono::SecondsFormat::Millis,true),
            "seq":self.seq,"serial":e.serial,"kind":e.kind,"data":e.data,"dropped":e.missed}),
        )?;
        line.push(b'\n');
        if self.bytes + line.len() as u64 + 20 > LIMIT {
            if let Some(mut f) = self.file.take() {
                f.write_all(b"{\"kind\":\"limit\"}\n")?;
            }
            return Err(io::Error::other("log size limit"));
        }
        self.bytes += line.len() as u64;
        if let Some(f) = self.file.as_mut() {
            f.write_all(&line)?;
        }
        if e.kind == "end" {
            self.file = None;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::pieces::Piece;
    use std::sync::mpsc::Receiver;
    impl Log {
        fn frame(&self, f: &Frame, serial: u64, ms: u128, rolling: bool, db: &Value) {
            let key = BoardKey {
                serial,
                publication: serial,
            };
            self.prepare(key);
            self.board(f, key, ms, rolling, db);
        }
    }
    fn isolated() -> (Log, Receiver<Event>) {
        let (tx, rx) = sync_channel(128);
        let log = Log {
            enabled: AtomicBool::new(true),
            current: Mutex::default(),
            tx,
            missed: AtomicU64::new(0),
            base: PathBuf::new(),
            failed: Arc::new(AtomicBool::new(false)),
        };
        (log, rx)
    }
    fn board() -> Frame {
        let mut f = Frame {
            round: Some("4-5".into()),
            matched: true,
            ..Frame::default()
        };
        f.economy.gold = Some(55);
        f.economy.level = Some(9);
        f.strip.ids = [
            Some("2556".into()),
            None,
            Some("2556".into()),
            None,
            Some("3554".into()),
        ];
        f.pieces = ["2556", "4561"]
            .into_iter()
            .enumerate()
            .map(|(i, id)| Piece {
                x: 110 + i as u16,
                y: 98,
                star: 1,
                slot: (i == 1).then_some(2),
                name: Some(id.into()),
                preview: "private_image".into(),
                feature: vec![7; 1500],
                confidence: 97,
                recovered: false,
                contour_only: false,
                overlap: false,
            })
            .collect();
        f
    }
    fn drain(rx: &Receiver<Event>, dir: &Path) -> io::Result<Vec<Value>> {
        let mut w = Writer::default();
        for e in rx.try_iter() {
            w.accept(dir, e)?;
        }
        drop(w);
        let mut files = fs::read_dir(dir)?
            .map(|x| x.unwrap().path())
            .collect::<Vec<_>>();
        files.sort();
        let mut lines = vec![];
        for path in files {
            let text = fs::read_to_string(path)?;
            assert!(
                !text.contains("private_")
                    && !text.contains("preview")
                    && !text.contains("feature")
            );
            for line in text.lines() {
                lines.push(serde_json::from_str(line)?);
            }
        }
        Ok(lines)
    }
    #[test]
    fn hud_racing_full_read_is_kept_after_the_verified_board() -> io::Result<()> {
        let (log, rx) = isolated();
        let db = json!({"set":19,"version":"19.2d"});
        let mut f = board();
        // Reproduce the painter running between publish_board and the worker's
        // final foreground check, without windows, threads or timing sleeps.
        let hub = crate::overlay::Hub::default();
        hub.configure(&json!({"enabled":true}));
        let publish = |focus, frame: &Frame| {
            hub.publish_board(
                focus,
                (1, 2),
                (1920, 1080).into(),
                frame,
                None,
                10_000,
                Some(&log),
            )
        };
        assert!(publish(hub.focus_epoch() + 1, &f).is_none());
        assert!(log.current.lock().unwrap().staged.is_none());
        f.strip.gold = f.economy.gold;
        let first = publish(hub.focus_epoch(), &f).unwrap();
        log.hud(first, json!({"shown":true,"action":"留意来牌"}));
        assert!(rx.try_recv().is_err());
        log.board(&f, first, 18, false, &db);
        f.economy.gold = Some(38);
        f.strip.gold = f.economy.gold;
        let next = publish(hub.focus_epoch(), &f).unwrap();
        assert_ne!(first.serial, next.serial);
        log.hud(next, json!({"shown":true,"action":"暂缓刷新"}));
        log.board(&f, next, 22, false, &db);
        let dir = tempfile::tempdir()?;
        let rows = drain(&rx, dir.path())?;
        let observed: Vec<_> = rows
            .iter()
            .map(|e| (e["kind"].as_str().unwrap(), e["serial"].as_u64().unwrap()))
            .collect();
        assert_eq!(
            observed,
            [
                ("start", first.serial),
                ("board", first.serial),
                ("hud", first.serial),
                ("board", next.serial),
                ("hud", next.serial)
            ]
        );
        assert_eq!(rows[1]["data"]["gold"], 55);
        assert_eq!(rows[3]["data"]["gold"], 38);
        assert_eq!(rows[4]["data"], json!({"shown":true,"action":"暂缓刷新"}));
        Ok(())
    }

    #[test]
    fn hud_stage_is_cancelled_without_starting_a_file() -> io::Result<()> {
        let db = json!({"set":19, "version":"19.2d"});
        let key = BoardKey {
            serial: 3,
            publication: 10,
        };
        let dir = tempfile::tempdir()?;
        for boundary in [
            "pause",
            "background",
            "clear",
            "disable",
            "off",
            "preview",
            "scout",
            "draft",
            "lineup",
            "settled",
            "season",
            "unreadable",
        ] {
            let (mut log, rx) = isolated();
            log.base = dir.path().to_owned();
            let mut f = board();
            if boundary == "off" {
                log.configure(false)?;
            }
            log.prepare(key);
            log.hud(key, json!({"shown":true, "action":"private_cancelled"}));
            match boundary {
                "clear" => log.end("clear", None),
                "pause" | "background" => log.gap("background"),
                "disable" | "off" => {
                    log.configure(false)?;
                    log.configure(true)?;
                }
                "preview" => f.replay = true,
                "scout" => f.scout = true,
                "draft" => f.draft = true,
                "lineup" => f.lineup_page = Some("read"),
                "settled" => f.finished = true,
                "season" => f.season_mismatch = Some(17),
                _ => f = Frame::default(),
            }
            log.board(&f, key, 18, false, &db);
            log.hud(key, json!({"shown":true, "action":"private_stale"}));
            assert!(!log.active(), "{boundary}");
            assert!(rx.try_recv().is_err(), "{boundary}");
            assert!(log.current.lock().unwrap().staged.is_none(), "{boundary}");
        }
        assert!(!dir.path().join("logs").exists());
        Ok(())
    }
    #[test]
    fn old_receipts_cannot_replace_a_new_publication_or_cross_games() -> io::Result<()> {
        let (log, rx) = isolated();
        let db = json!({"set":19, "version":"19.2d"});
        let mut f = board();
        let old = BoardKey {
            serial: 10,
            publication: 11,
        };
        let newer = BoardKey {
            serial: 10,
            publication: 12,
        };
        let next = BoardKey {
            serial: 11,
            publication: 13,
        };
        log.prepare(old);
        log.hud(old, json!({"shown":true, "action":"private_old"}));
        log.prepare(newer);
        log.hud(newer, json!({"shown":true, "action":"准备"}));
        log.prepare(old);
        log.board(&f, old, 50, false, &db);
        log.hud(old, json!({"shown":true, "action":"private_late"}));
        log.board(&f, newer, 52, false, &db);
        log.hud(old, json!({"shown":true, "action":"private_earlier"}));
        log.hud(newer, json!({"shown":true, "action":"准备"}));
        f.round = Some("1-2".into());
        log.prepare(next);
        log.hud(
            newer,
            json!({"shown":true, "action":"private_previous_game"}),
        );
        log.hud(next, json!({"shown":true, "action":"新一局"}));
        log.board(&f, next, 70, false, &db);
        log.hud(newer, json!({"shown":true, "action":"private_late_game"}));
        log.gap("background");
        log.hud(next, json!({"shown":true, "action":"private_lost_focus"}));
        let dir = tempfile::tempdir()?;
        let rows = drain(&rx, dir.path())?;
        let observed: Vec<_> = rows.iter().map(|r| r["kind"].as_str().unwrap()).collect();
        assert_eq!(
            observed,
            ["start", "board", "hud", "end", "start", "board", "hud", "gap"]
        );
        assert_eq!(rows[2]["data"]["action"], "准备");
        assert_eq!(rows[6]["data"]["action"], "新一局");
        Ok(())
    }
    #[test]
    fn hud_early_draw_and_withdrawal_are_bounded_and_separate_from_shop() -> io::Result<()> {
        let (log, rx) = isolated();
        let db = json!({"set":19, "version":"19.2d"});
        let f = board();
        let key = BoardKey {
            serial: 5,
            publication: 7,
        };
        log.prepare(key);
        log.event(5, "shopPaint", json!("private_unverified"));
        log.hud(key, json!({"shown":true,"action":"先留牌"}));
        for _ in 0..5 {
            log.hud(key, json!({"shown":true, "action":"中间状态"}));
        }
        log.hud(key, json!({"shown":false}));
        assert!(rx.try_recv().is_err());
        log.board(&f, key, 80, false, &db);
        log.hud(key, json!({"shown":false}));
        assert!(log.shop(&f.strip, 6, 9, Some(1), None));
        log.hud(key, json!({"shown":true, "action":"private_old_shop"}));
        log.hud(
            BoardKey {
                serial: 6,
                publication: 8,
            },
            json!({"shown":false}),
        );
        let dir = tempfile::tempdir()?;
        let rows = drain(&rx, dir.path())?;
        let observed: Vec<_> = rows.iter().map(|r| r["kind"].as_str().unwrap()).collect();
        assert_eq!(observed, ["start", "board", "hud", "hud", "shop", "hud"]);
        assert_eq!(rows[2]["data"]["action"], "先留牌");
        assert_eq!(rows[3]["data"]["shown"], false);
        assert_eq!(rows[3]["dropped"], 5);
        assert_eq!(rows[5]["serial"], 6);
        Ok(())
    }

    #[test]
    fn shop_receipts_require_the_same_live_observation() -> io::Result<()> {
        let (log, rx) = isolated();
        let mut f = board();
        f.strip.empty[1] = true;
        let db = json!({"set":19,"version":"19.2d"});
        assert!(!log.shop(&f.strip, 1, 8, None, None));
        log.frame(&f, 2, 60, false, &db);
        assert!(log.shop(&f.strip, 3, 10, Some(5), None));
        assert!(log.shop(&f.strip, 3, 11, Some(5), None));
        assert!(log.shop(&f.strip, 4, 12, Some(5), Some(122)));
        log.event(3, "shopPaint", json!("private_outdated"));
        log.event(
            4,
            "shopPaint",
            json!({"mask":5,"paintMs":21,"reused":false}),
        );
        log.gap("background");
        log.event(4, "shopPaint", json!("private_after_gap"));
        let d = tempfile::tempdir()?;
        let rows = drain(&rx, d.path())?;
        let shops: Vec<_> = rows.iter().filter(|row| row["kind"] == "shop").collect();
        assert_eq!(shops.len(), 2);
        assert_eq!(
            shops[0]["data"]["empty"],
            json!([false, true, false, false, false])
        );
        assert_eq!(shops[0]["data"]["watchMask"], 5);
        assert_eq!(shops[0]["data"].get("supplementMs"), Some(&Value::Null));
        assert_eq!(shops[1]["data"]["supplementMs"], 122);
        assert_eq!(shops[1]["serial"], 4);
        let paints: Vec<_> = rows
            .iter()
            .filter(|row| row["kind"] == "shopPaint")
            .collect();
        assert_eq!(paints.len(), 1);
        assert_eq!(paints[0]["serial"], 4);
        assert_eq!(
            paints[0]["data"],
            json!({"mask":5,"paintMs":21,"reused":false})
        );
        Ok(())
    }

    #[test]
    fn only_own_board_and_current_actions() -> io::Result<()> {
        let (log, rx) = isolated();
        let db = json!({"set":19,"version":"19.2d"});
        let mut f = board();
        for x in [
            Frame {
                replay: true,
                ..f.clone()
            },
            Frame {
                scout: true,
                ..f.clone()
            },
            Frame {
                draft: true,
                ..f.clone()
            },
            Frame {
                lineup_page: Some("read"),
                ..f.clone()
            },
            Frame {
                season_mismatch: Some(17),
                ..f.clone()
            },
            Frame::default(),
        ] {
            log.frame(&x, 1, 100, false, &db);
        }
        assert!(!log.active() && rx.try_recv().is_err());
        log.frame(&f, 3, 29, false, &db);
        log.frame(&f, 3, 28, false, &db);
        log.advice(&json!({"serial":2,"plan":{"action":"private_stale"}}));
        log.advice(&json!({"serial":3,"plan":{"action":"下贾克斯，上梅尔","phase":"拼九羁绊","progress":5,"panel":false,
            "moves":[["4561","2556",7,["法师","R&B"],[]]],"rivals":["private_rival"],"key":"private_key","reason":"private_text",
            "levelCost":28,"rollMax":3,"stop":49,"gear":[["2010","5564","2551","代拿"]]}}));
        let game = log.ask(Some(3), 7).unwrap();
        f.pieces[0].slot = Some(2);
        f.pieces[1].slot = None;
        f.economy.level_held = true;
        log.frame(&f, 4, 30, false, &db);
        assert!(log.shop(&f.strip, 5, 1, Some(4), None));
        assert!(log.shop(&f.strip, 5, 2, Some(4), None));
        log.reply(game,Some(3),&json!({"request":7,"text":"先留钱，不刷新\nhttps://private_key","ms":321,"calls":1,"tools":["read_board","mark_board"],"review":{"marker":"model","unknown":"private_config"},"mark":{"kind":"position","id":"4561","row":3,"col":2}}));
        log.outcome(&json!({"request":7,"status":"stale"}));
        log.gap("background");
        assert!(!log.shop(&f.strip, 5, 2, Some(4), None));
        log.event(5, "hud", json!("private_stale"));
        f.scout = true;
        log.frame(&f, 6, 30, false, &db);
        f.scout = false;
        f.finished = true;
        f.place = Some(3);
        log.frame(&f, 7, 30, false, &db);
        let d = tempfile::tempdir()?;
        let rows = drain(&rx, d.path())?;
        assert_eq!(
            rows.iter()
                .map(|v| v["kind"].as_str().unwrap())
                .collect::<Vec<_>>(),
            [
                "start",
                "board",
                "plan",
                "ai_request",
                "board",
                "shop",
                "ai_reply",
                "ai_status",
                "gap",
                "end"
            ]
        );
        assert_eq!(
            rows[1]["data"]["shop"],
            json!(["2556", null, "2556", null, "3554"])
        );
        assert_eq!(rows[2]["data"]["moves"][0]["estimate"], 7);
        assert_eq!(rows[2]["data"]["roll"]["stop"], 49);
        assert_eq!(rows[4]["data"]["observedChange"]["in"], "4561");
        assert_eq!(rows[4]["data"]["levelHeld"], true);
        assert_eq!(rows[4]["data"]["level"], 9);
        assert!(rows[4]["data"]["missing"]
            .as_array()
            .unwrap()
            .contains(&json!("level")));
        assert_eq!(rows[6]["data"]["changed"], true);
        assert_eq!(rows[6]["data"]["markerSource"], "model");
        assert_eq!(
            rows[6]["data"]["proposedMark"],
            json!({"kind":"position","id":"4561","row":3,"col":2})
        );
        assert!(crate::board_mark::BoardMark::checked(
            &json!({"kind":"equip","id":"4561","item":"private_text"})
        )
        .is_none());
        assert!(crate::board_mark::BoardMark::checked(
            &json!({"kind":"deploy","id":"4561","off":"","extra":"private_text"})
        )
        .is_none());
        assert_eq!(rows[9]["data"]["place"], 3);
        Ok(())
    }
    #[test]
    fn boundaries_and_retention() -> io::Result<()> {
        let (log, rx) = isolated();
        let mut f = board();
        let db = json!({"version":"19.2d","set":19});
        log.frame(&f, 1, 20, false, &db);
        let old = log.ask(Some(1), 4).unwrap();
        f.round = Some("1-2".into());
        log.frame(&f, 2, 20, false, &db);
        log.reply(old, Some(1), &json!({"text":"private_answer"}));
        log.end("clear", None);
        let dir = tempfile::tempdir()?;
        let rows = drain(&rx, dir.path())?;
        assert_eq!(rows.iter().filter(|e| e["kind"] == "start").count(), 2);
        assert_eq!(rows.iter().filter(|e| e["kind"] == "end").count(), 2);
        fs::write(dir.path().join("match-user.jsonl"), "keep")?;
        for i in 1..=14 {
            fs::write(
                dir.path()
                    .join(format!("match-202001{i:02}-183412-004.jsonl")),
                "",
            )?;
        }
        prune(dir.path())?;
        assert_eq!(fs::read_dir(dir.path())?.count(), KEEP + 1);
        assert!(dir.path().join("match-user.jsonl").exists());
        Ok(())
    }
    #[test]
    fn opt_in_excludes_previews_and_persists_live_events() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let db = json!({"version":"19.2d","set":19});
        let log = Log::new(dir.path());
        let f = board();
        log.frame(&f, 1, 20, false, &db);
        assert!(!log.enabled() && !log.active());
        log.configure(true)?;
        assert!(Log::new(dir.path()).enabled());
        log.frame(&f, 2, 10, false, &db);
        log.configure(false)?;
        assert!(!log.active() && !Log::new(dir.path()).enabled());
        log.frame(&f, 3, 10, false, &db);
        for _ in 0..100 {
            if let Ok(files) = fs::read_dir(log.directory()) {
                if let Some(Ok(file)) = files.into_iter().next() {
                    if fs::read_to_string(file.path())?.contains("disabled") {
                        return Ok(());
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("missing local match log")
    }
}
