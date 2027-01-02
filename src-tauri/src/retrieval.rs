//! Version-scoped, local TF-IDF index for Rig. No embedding API or network access.
use super::{open, s, V};
use anyhow::Result;
use serde_json::json;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

static INDEX: Mutex<Option<Index>> = Mutex::new(None);
type Term = (char, char);
struct Index {
    path: PathBuf,
    version: String,
    modified: Option<SystemTime>,
    rows: Vec<V>,
    postings: BTreeMap<Term, Vec<(usize, f32)>>,
}

fn terms(text: &str) -> BTreeMap<Term, f32> {
    let normal = text
        .to_ascii_lowercase()
        .replace("海克斯", "强化")
        .replace("出装", "装备")
        .replace("搜牌", "刷新")
        .replace("d 牌", "刷新")
        .replace("d牌", "刷新")
        .replace("开锁", "解锁")
        .replace("站法", "站位");
    let mut counts = BTreeMap::new();
    let mut prev = None;
    for c in normal.chars().take(1500) {
        if !c.is_alphanumeric() {
            prev = None;
            continue;
        }
        *counts.entry((c, '\0')).or_default() += 0.25;
        if let Some(p) = prev {
            *counts.entry((p, c)).or_default() += 1.;
        }
        prev = Some(c);
    }
    counts
}

fn norm(m: &BTreeMap<Term, f32>) -> f32 {
    m.values()
        .map(|v| v * v)
        .sum::<f32>()
        .sqrt()
        .max(f32::EPSILON)
}

impl Index {
    fn idf(&self, t: &Term) -> f32 {
        let df = self.postings.get(t).map_or(0, Vec::len);
        1. + ((1. + self.rows.len() as f32) / (1. + df as f32)).ln()
    }
    fn build(dir: &Path, version: &str, modified: Option<SystemTime>) -> Result<Self> {
        let db = open(dir)?;
        let mut query=db.prepare("SELECT comp,kind,heading,body,url,stamp FROM facts WHERE version=?1
            AND kind IN ('弈子','强化','装备','DataTFT','DataTFT 攻略','社区攻略','过渡样本','本地推算','羁绊机制','赛季机制','条件补充','教练策略','阵容运营','运营参考')
            ORDER BY CASE kind WHEN '弈子' THEN 0 WHEN '羁绊机制' THEN 1 WHEN '社区攻略' THEN 3 WHEN '本地推算' THEN 4 WHEN '过渡样本' THEN 6 ELSE 5 END, rowid")?;
        let rows=query.query_map([version],|r|Ok(json!({"id":r.get::<_,String>(0)?,"source":r.get::<_,String>(1)?,"title":r.get::<_,String>(2)?,"body":r.get::<_,String>(3)?,"url":r.get::<_,String>(4)?,"date":r.get::<_,String>(5)?})))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut index = Self {
            path: dir.to_owned(),
            version: version.to_owned(),
            modified,
            rows,
            postings: BTreeMap::new(),
        };
        for (i, row) in index.rows.iter().enumerate() {
            let mut counts = terms(s(&row["body"]));
            for (term, f) in terms(s(&row["title"])) {
                *counts.entry(term).or_default() += f * 4.;
            }
            for (t, c) in counts {
                index.postings.entry(t).or_default().push((i, c.sqrt()));
            }
        }
        let mut lengths = vec![0f32; index.rows.len()];
        for (term, list) in &index.postings {
            let idf = index.idf(term);
            for &(i, c) in list {
                lengths[i] += (c * idf).powi(2);
            }
        }
        for values in index.postings.values_mut() {
            let idf = 1. + ((1. + lengths.len() as f32) / (1. + values.len() as f32)).ln();
            for (i, v) in values {
                *v *= idf / lengths[*i].sqrt().max(f32::EPSILON);
            }
        }
        Ok(index)
    }
    fn find(&self, q: &str) -> V {
        let mut weights = terms(q);
        for (t, w) in &mut weights {
            *w = w.sqrt() * self.idf(t);
        }
        let mag = norm(&weights);
        let mut scores = vec![(0f32, 0usize); self.rows.len()];
        for (term, w) in weights {
            if let Some(list) = self.postings.get(&term) {
                for &(i, v) in list {
                    scores[i].0 += v * w / mag;
                    scores[i].1 += usize::from(term.1 != '\0');
                }
            }
        }
        let mut ranked = vec![];
        for (i, (cos, common)) in scores.into_iter().enumerate() {
            let row = &self.rows[i];
            let title = s(&row["title"]);
            let rank = if title == q {
                3
            } else if title.contains(q) {
                2
            } else if s(&row["body"]).contains(q) {
                1
            } else if common > 0 && cos >= 0.08 && (common >= 2 || q.chars().count() <= 3) {
                0
            } else {
                continue;
            };
            ranked.push((rank, cos, i));
        }
        ranked.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.total_cmp(&a.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        V::Array(
            ranked
                .into_iter()
                .take(48)
                .map(|(_, _, i)| self.rows[i].clone())
                .collect(),
        )
    }
}

pub(super) fn invalidate(dir: &Path) {
    let mut index = INDEX.lock().unwrap_or_else(|e| e.into_inner());
    if index.as_ref().is_some_and(|i| i.path == dir) {
        *index = None;
    }
}

pub(super) fn search(dir: &Path, version: &str, q: &str) -> Result<V> {
    let q = q.trim();
    if q.is_empty() || version.is_empty() {
        return Ok(json!([]));
    }
    let mut index = INDEX.lock().unwrap_or_else(|e| e.into_inner());
    let modified = dir
        .join("knowledge.sqlite3")
        .metadata()
        .and_then(|m| m.modified())
        .ok();
    if index
        .as_ref()
        .is_none_or(|i| i.path != dir || i.version != version || i.modified != modified)
    {
        *index = Some(Index::build(dir, version, modified)?);
    }
    Ok(index.as_ref().unwrap().find(q))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranking_version_alias_and_refresh() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("buddy-rag-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let db = open(&dir)?;
        db.execute("DELETE FROM facts", [])?;
        for (v, title, body) in [
            ("19.2", "凯尔", "推荐装备 羊刀"),
            ("19.2", "琴女", "强化 音浪"),
            ("19.1", "凯尔出装", "旧版本"),
        ] {
            db.execute(
                "INSERT INTO facts VALUES(?1,'1','弈子',?2,?3,'','')",
                [v, title, body],
            )?;
        }
        assert_eq!(search(&dir, "19.2", "凯尔出装")?[0]["title"], "凯尔");
        assert_eq!(search(&dir, "19.2", "海克斯")?[0]["title"], "琴女");
        assert_eq!(search(&dir, "19.2", "完全无关")?, json!([]));
        assert_eq!(search(&dir, "19.1", "凯尔出装")?[0]["title"], "凯尔出装");
        db.execute("DELETE FROM facts", [])?;
        invalidate(&dir);
        assert_eq!(search(&dir, "19.1", "凯尔出装")?, json!([]));
        drop(db);
        std::fs::remove_file(dir.join("knowledge.sqlite3"))?;
        std::fs::remove_dir(dir)?;
        Ok(())
    }
}
