//! Foreground game pages. An explicit request also accepts the PC in-match drawer.
use super::{labels, normalize, Line, OcrEngine, Pixels, Reader, Region};
use crate::reader::{scenes, season_guard};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::{Duration, Instant},
};

#[path = "lineup_faces.rs"]
mod faces;
#[path = "lineup_pc.rs"]
mod pc;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub(crate) struct Record {
    set: u64,
    version: String,
    title: String,
    ids: Vec<String>,
    carry: Option<String>,
    notes: BTreeMap<String, String>,
    portraits: bool,
    stage: Option<pc::Stage>,
    // Only present for the active row of the in-game collection.
    #[serde(skip_serializing_if = "Option::is_none")]
    folded: Option<bool>,
    tasks: BTreeMap<String, String>,
}

const HEADERS: &[&str] = &[
    "阵容详情",
    "阵容编辑",
    "编辑阵容",
    "成型阵容",
    "阵容组成",
    "阵容名称",
    "保存阵容",
    "阵容预览",
    "阵容分享",
    "阵容站位",
    "阵容攻略",
    "阵容导入",
    "导入阵容",
    "我的阵容",
    "阵容推荐",
    "阵容码",
    "导入代码",
    "运营思路",
    "运营攻略",
    "前期过渡",
    "搜牌节奏",
    "站位分析",
    "装备分析",
    "阵容分析",
    "强化符文推荐",
];
const TOPICS: &[(&str, &str)] = &[
    ("运营思路", "运营思路"),
    ("运营攻略", "运营思路"),
    ("运营节奏", "运营思路"),
    ("运营分析", "运营思路"),
    ("阵容分析", "阵容分析"),
    ("阵容解析", "阵容分析"),
    ("前期过渡", "前期过渡"),
    ("前期运营", "前期过渡"),
    ("开局思路", "前期过渡"),
    ("中期运营", "中期运营"),
    ("后期运营", "后期运营"),
    ("搜牌节奏", "搜牌节奏"),
    ("搜牌思路", "搜牌节奏"),
    ("装备分析", "装备分析"),
    ("装备推荐", "装备分析"),
    ("装备思路", "装备分析"),
    ("站位分析", "站位分析"),
    ("站位思路", "站位分析"),
    ("阵容站位", "站位分析"),
    ("克制分析", "克制分析"),
    ("阵容克制", "克制分析"),
    ("强化符文推荐", "强化符文"),
    ("强化符文分析", "强化符文"),
    ("强化推荐", "强化符文"),
    ("海克斯推荐", "强化符文"),
];
pub(crate) fn covered(src: &Pixels) -> bool {
    pc::Panel::locate(src).is_some() || pc::Panel::applied(src).is_some()
}
pub(crate) fn hint(lines: &[Line]) -> bool {
    lines
        .iter()
        .any(|l| HEADERS.iter().any(|k| l.s.contains(k)))
}
fn topic(s: &str) -> Option<(&'static str, &str)> {
    let text = s.trim_start_matches(['【', '「', '〖', '·', '●', '◆', '《', '丨', '|', '丿']);
    TOPICS.iter().find_map(|(head, name)| {
        text.strip_prefix(head).map(|rest| {
            (
                *name,
                rest.trim_start_matches(['：', ':', '】', '」', '〗', '·']),
            )
        })
    })
}
fn unsafe_line(s: &str) -> bool {
    static EXCLUDE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)https?|www\.|二维码|直播间|关注我|群号|公众号|微信|私信|作者|区服|昵称|账号|聊天|好友|UID|QQ|阵容码|分享码|[0-9]{6}|[a-zA-Z0-9]{14}|[@#<>]"
    ).unwrap()
    });
    EXCLUDE.is_match(s)
}
fn name(lines: &[Line]) -> String {
    for line in lines {
        for label in [
            "阵容名称",
            "阵容名字",
            "阵容名",
            "阵容标题",
            "阵容详情：",
            "阵容详情:",
            "编辑阵容：",
            "编辑阵容:",
        ] {
            if let Some(s) = line.s.strip_prefix(label) {
                let s = s.trim_matches(['：', ':', '「', '」', '【', '】', '·', '|']);
                if (2..=32).contains(&s.chars().count())
                    && !unsafe_line(s)
                    && !s.contains("请输入")
                    && !HEADERS.iter().any(|h| s.contains(h))
                {
                    return s.to_owned();
                }
            }
        }
    }
    String::new()
}
fn read_notes(lines: &[Line]) -> BTreeMap<String, String> {
    let mut notes = BTreeMap::new();
    for header in lines {
        let Some((key, tail)) = topic(&header.s) else {
            continue;
        };
        let mut note = String::new();
        if !unsafe_line(tail) && tail.chars().count() >= 4 {
            note.push_str(tail);
        }
        let mut y = header.y;
        let mut rows: Vec<_> = lines
            .iter()
            .filter(|l| {
                l.y > header.y + header.h * 0.5 && (l.x - header.x).abs() < 300. && l.x < 2410.
            })
            .collect();
        rows.sort_by(|a, b| a.y.total_cmp(&b.y));
        let mut last_h = header.h;
        for row in rows.into_iter().take(8) {
            let text = &row.s;
            if row.y - y > last_h.max(23.) * 2.8
                || topic(text).is_some()
                || unsafe_line(text)
                || text.chars().count() < 5
                || HEADERS.iter().any(|t| text.starts_with(t))
                || [
                    "应用阵容",
                    "推荐阵容",
                    "复制代码",
                    "保存并",
                    "分享阵容",
                    "点击",
                    "展开",
                    "返回",
                    "阵容收藏",
                    "点击查看",
                    "已收藏",
                ]
                .iter()
                .any(|v| text.contains(v))
            {
                break;
            }
            if row.y - y < row.h * 0.55 {
                continue;
            }
            if !note.is_empty()
                && !note.ends_with(['，', '。', '！', '？', '、', ',', '；', '：'])
                && text.starts_with(|c: char| c.is_ascii_digit())
            {
                note.push(' ');
            }
            note.push_str(text);
            y = row.y;
            last_h = row.h;
        }
        if note.chars().count() >= 5 && !unsafe_line(&note) {
            let body: String = note.chars().take(400).collect();
            if notes
                .get(key)
                .is_none_or(|before: &String| before.len() < body.len())
            {
                notes.insert(key.to_owned(), body);
            }
        }
    }
    notes
}

fn other_set(text: &str, db: &Value) -> bool {
    static SET: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)(?:^|[^A-Za-z])S(\d{1,2})(?:[^0-9]|$)").unwrap());
    SET.captures_iter(text)
        .any(|m| m[1].parse::<u64>().ok() != db["set"].as_u64())
}
fn valid_panel(lines: &[Line], db: &Value) -> bool {
    let mut direct = false;
    let mut page = false;
    let mut strategy = false;
    let mut apply = 0;
    let mut evidence = season_guard::Evidence::default();
    evidence.add(lines);
    if evidence
        .suspect(
            db["set"].as_u64().unwrap_or_default(),
            None,
            &BTreeMap::new(),
        )
        .is_some()
    {
        return false;
    }
    let cues = scenes::Cues::read(lines, &[]);
    if cues.draft || cues.end.result() || cues.scout {
        return false;
    }
    for line in lines {
        let s = &line.s;
        if [
            "购买经验",
            "刷新商店",
            "战斗开始",
            "战斗阶段",
            "备战阶段",
            "返回己方",
            "正在观战",
            "排行榜",
            "聊天频道",
            "回放进度",
        ]
        .iter()
        .any(|v| s.contains(v))
            || other_set(s, db)
        {
            return false;
        }
        if s == "应用" || s == "应用阵容" || s == "使用阵容" {
            apply += 1;
        }
        direct |= [
            "阵容详情",
            "阵容编辑",
            "编辑阵容",
            "保存阵容",
            "阵容预览",
            "阵容名称",
            "导入阵容",
            "阵容导入",
            "阵容攻略",
        ]
        .iter()
        .any(|v| s.contains(v));
        page |= [
            "成型阵容",
            "我的阵容",
            "阵容推荐",
            "阵容组成",
            "最终阵容",
            "已收藏",
            "导入代码",
            "分享阵容",
            "阵容码",
        ]
        .iter()
        .any(|v| s.contains(v));
        strategy |= topic(s).is_some();
    }
    apply <= 1 && (direct || (page || apply == 1) && strategy)
}

fn parse(lines: &[Line], db: &Value, icons: impl FnOnce() -> Vec<String>) -> Option<Record> {
    let heroes: Vec<_> = crate::data::list(&db["heroes"])
        .iter()
        .filter_map(|h| Some((normalize(h["name"].as_str()?), h["id"].as_str()?)))
        .filter(|(s, _)| !s.is_empty())
        .collect();
    let mut ids = Vec::new();
    let mut carry = None;
    let mut count = None;
    let mut rows: Vec<(f32, Vec<&str>)> = Vec::new();
    static TOTAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:阵容人数|阵容弈子|已选弈子|阵容组成|成型阵容)[:：（(]?([0-9]{1,2})(?:人|/|[)）]|$)").unwrap()
    });
    for line in lines {
        let s = &line.s;
        if let Some(n) = TOTAL.captures(s) {
            count = n[1].parse::<usize>().ok();
        }
        let text = normalize(s).replace(['、', '；', ';', '★', '☆', '⭐'], "");
        let marked = text.starts_with("主C") || text.ends_with("主C");
        let clean = text
            .trim_start_matches("主C")
            .trim_end_matches("主C")
            .trim_start_matches("阵容组成")
            .trim_start_matches("成型阵容");
        if let Some(group) = labels(clean, &heroes) {
            if marked && group.len() == 1 {
                carry = Some(group[0].to_owned());
                continue;
            }
            let idx = rows
                .iter()
                .position(|(y, _)| (*y - line.y).abs() < line.h.max(22.) * 0.8);
            if let Some(i) = idx {
                rows[i].1.extend(group);
            } else {
                rows.push((line.y, group));
            }
        }
    }
    rows.sort_by_key(|(_, group)| std::cmp::Reverse(group.len()));
    // Ignore alternate or item examples when a complete formation row is visible.
    if let Some((_, row)) = rows.first().filter(|(_, row)| row.len() >= 4) {
        if rows
            .get(1)
            .is_some_and(|(_, other)| other.len() >= 4 && other != row)
        {
            return None;
        }
        ids.extend(row.iter().map(|id| id.to_string()));
    } else {
        for (_, row) in rows {
            ids.extend(row.into_iter().map(str::to_owned));
        }
    }
    let mut unique = std::collections::BTreeSet::new();
    ids.retain(|id| unique.insert(id.clone()));
    if let Some(id) = &carry {
        if !ids.contains(id) && ids.len() < 4 {
            ids.insert(0, id.clone());
        }
    }
    let mut portraits = false;
    if ids.len() < 4 || count.is_some_and(|n| n > ids.len()) {
        let row = icons();
        if row.len() >= 4 && ids.iter().all(|id| row.contains(id)) {
            ids = row;
            portraits = true;
        }
    }
    if !(3..=12).contains(&ids.len())
        || count.is_some_and(|n| n != ids.len())
        || carry.as_ref().is_some_and(|id| !ids.contains(id))
    {
        return None;
    }
    if let Some(id) = &carry {
        ids.sort_by_key(|unit| unit != id);
    }
    Some(Record {
        set: db["set"].as_u64()?,
        version: db["version"].as_str()?.to_owned(),
        title: name(lines),
        ids,
        carry,
        notes: read_notes(lines),
        portraits,
        stage: None,
        folded: None,
        tasks: BTreeMap::new(),
    })
}

#[derive(Default)]
pub(crate) struct Watch {
    dir: PathBuf,
    bank: Option<faces::Bank>,
    cards: Option<pc::Cards>,
    stamp: Vec<u8>,
    last: Option<Instant>,
    panel: bool,
    candidate: Option<Record>,
    sent: Option<Record>,
    ready: Option<Record>,
}
impl Watch {
    pub(crate) fn new(dir: &Path) -> Self {
        Self {
            dir: dir.into(),
            ..Self::default()
        }
    }
    pub(crate) fn refresh_art(&mut self) {
        self.bank = None;
        self.cards = None;
        self.stamp.clear();
        self.last = None;
        // Always confirm twice against the same set of reference images.
        self.candidate = None;
        self.ready = None;
    }
    pub(crate) fn reset(&mut self) {
        self.stamp.clear();
        self.last = None;
        self.panel = false;
        self.sent = None;
        self.ready = None;
        self.candidate = None;
    }
    pub(crate) fn take(&mut self) -> Option<Record> {
        self.ready.take()
    }
    pub(crate) fn pending(&self) -> bool {
        self.candidate.is_some()
    }
    pub(crate) fn status(&self) -> &'static str {
        if self.panel && self.last.is_none() {
            "covered"
        } else if self.pending() {
            "checking"
        } else if self.sent.is_some() {
            "read"
        } else {
            "incomplete"
        }
    }
    fn confirm(&mut self, record: Option<Record>) {
        if let Some(rec) = record {
            if Some(&rec) == self.sent.as_ref() {
                self.candidate = None;
                return;
            }
            if self.candidate.as_ref() == Some(&rec) {
                self.ready = Some(rec.clone());
                self.sent = Some(rec);
                self.candidate = None;
            } else {
                self.candidate = Some(rec);
            }
        } else {
            self.candidate = None;
            self.sent = None;
        }
    }
    pub(crate) fn observe(
        &mut self,
        engine: &OcrEngine,
        src: &Pixels,
        db: &Value,
        header: bool,
        targeted: bool,
    ) -> bool {
        let pc = pc::Panel::locate(src).or_else(|| pc::Panel::applied(src));
        if !targeted && pc.as_ref().is_some_and(pc::Panel::collection) {
            self.reset();
            self.panel = true;
            return true;
        }
        if pc.is_none() && (targeted || !header && !self.pending()) {
            self.reset();
            return false;
        }
        let stamp = pc
            .as_ref()
            .map(pc::Panel::stamp)
            .unwrap_or_else(|| Region(0, 0, 1000, 1000).key(src));
        let changed = stamp.len() != self.stamp.len()
            || stamp
                .iter()
                .zip(&self.stamp)
                .filter(|(a, b)| a.abs_diff(**b) > 25)
                .take(7)
                .count()
                >= 7;
        let elapsed = self.last.map(|t| t.elapsed()).unwrap_or(Duration::MAX);
        if !self.pending() && !changed && elapsed < Duration::from_secs(15) {
            return self.panel;
        }
        self.last = Some(Instant::now());
        self.stamp = stamp;
        if let Some(pc) = pc {
            self.panel = true;
            let rec = pc.read(engine, db, &mut self.cards, &self.dir);
            self.confirm(rec);
            return true;
        }
        let all = Region(0, 0, 1000, 1000);
        let Ok(lines) = Reader::ocr_text(engine, src, all, 2560, false, true) else {
            self.candidate = None;
            return self.panel;
        };
        self.panel = valid_panel(&lines, db);
        if !self.panel {
            self.sent = None;
            self.candidate = None;
            return false;
        }
        let rec = parse(&lines, db, || {
            self.bank
                .get_or_insert_with(|| faces::Bank::load(db, &self.dir))
                .row(src)
        });
        self.confirm(rec);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn lines(text: &[&str]) -> Vec<Line> {
        text.iter()
            .enumerate()
            .map(|(i, s)| Line {
                s: (*s).into(),
                x: 230.,
                y: i as f32 * 44.,
                h: 34.,
            })
            .collect()
    }
    fn library() -> Value {
        json!({"set":19,"version":"19.a","heroes":[{"id":"1","name":"凯尔"},{"id":"2","name":"纳尔"},{"id":"3","name":"凯南"},{"id":"4","name":"安妮"}]})
    }
    #[test]
    fn rejects_mixed_scenes_and_incomplete_rosters() {
        let db = library();
        for text in [
            "S16",
            "购买经验",
            "战斗开始",
            "正在观战",
            "回放进度",
            "刷新商店",
        ] {
            assert!(!valid_panel(
                &lines(&["阵容详情", "凯尔纳尔凯南安妮", text]),
                &db
            ));
        }
        assert!(!valid_panel(
            &lines(&["阵容推荐", "应用", "应用", "前期过渡"]),
            &db
        ));
        assert!(parse(
            &lines(&["阵容详情", "阵容人数5人", "凯尔纳尔凯南安妮"]),
            &db,
            Vec::new
        )
        .is_none());
        assert!(parse(
            &lines(&["阵容详情", "凯尔纳尔凯南安妮", "纳尔凯尔凯南安妮"]),
            &db,
            Vec::new
        )
        .is_none());
        assert!(parse(
            &lines(&["阵容详情", "运营思路", "拿到凯尔纳尔凯南安妮再升人口"]),
            &db,
            Vec::new
        )
        .is_none());
    }
    #[test]
    fn notes_are_scoped_and_unrelated_lines_are_discarded() {
        let notes = read_notes(&lines(&[
            "丨前期过渡",
            "优先稳住血量。",
            "作者：不收录",
            "不是本段攻略",
            "《搜牌节奏",
            "建议升八级启动。",
            "阵容码#不收录",
        ]));
        assert_eq!(
            notes,
            BTreeMap::from([
                ("前期过渡".into(), "优先稳住血量。".into()),
                ("搜牌节奏".into(), "建议升八级启动。".into())
            ])
        );
        assert!(read_notes(&lines(&["运营思路", "用户UID123456789"])).is_empty());
    }
    #[test]
    fn requires_two_consecutive_confirmations_and_reset_breaks_a_pair() {
        let mut watch = Watch::default();
        let data = parse(
            &lines(&["阵容详情", "阵容名称：自选", "主C凯南", "凯尔纳尔凯南安妮"]),
            &library(),
            Vec::new,
        )
        .unwrap();
        assert_eq!(data.ids, ["3", "1", "2", "4"]);
        let offer = Some(data);
        watch.confirm(offer.clone());
        assert!(watch.pending());
        watch.refresh_art();
        assert!(!watch.pending());
        watch.confirm(offer.clone());
        assert!(watch.pending() && watch.take().is_none());
        watch.reset();
        watch.confirm(offer.clone());
        watch.confirm(None);
        watch.confirm(offer.clone());
        assert!(watch.take().is_none());
        watch.confirm(offer.clone());
        assert_eq!(watch.take(), offer);
        watch.refresh_art();
        watch.confirm(offer.clone());
        watch.confirm(offer);
        assert!(!watch.pending() && watch.take().is_none());
    }
}
