//! Explicit guide import, independent of live captures, tracking and target selection.
//! All coordinates and item ownership come from this board. Season data supplies
//! reference art and optional labels only. A matching composition is never a fill.
use super::{formation::Layout, poster};
use crate::{data::list, reader::poster_labels};
use anyhow::{ensure, Context, Result};
use grid::Grid;
use image::RgbImage;
use portraits::{Bank, Hit};
use serde_json::{json, Value};
use std::{collections::BTreeSet, path::Path};

mod gear;
mod grid;
mod portraits;
#[cfg(test)]
mod tests;
mod variants;

struct Cell {
    x: f32,
    y: f32,
    row: u8,
    col: u8,
    hit: Hit,
}

fn cells(db: &Value, bank: &Bank, img: &RgbImage, grid: Grid) -> Vec<Cell> {
    let mut occupied = Vec::new();
    for r in 0..4 {
        for c in 0..7 {
            let x = grid.x + (c as f32 + f32::from(r % 2) * 0.5) * grid.dx;
            let y = grid.y + r as f32 * grid.dy;
            let hit = bank.read(img, x, y, grid.dx);
            if !matches!(hit, Hit::Empty) {
                occupied.push(Cell {
                    x,
                    y,
                    row: r + 1,
                    col: c + 1,
                    hit,
                });
            }
        }
    }
    let centers: Vec<_> = occupied
        .iter()
        .filter(|p| matches!(p.hit, Hit::NeedsName(_)))
        .map(|p| (p.x, p.y))
        .collect();
    if !centers.is_empty() {
        let mut labels = poster_labels::labels(db, img, &centers, grid.dx).into_iter();
        for cell in &mut occupied {
            if let Hit::NeedsName(id) = &cell.hit {
                if labels.next().flatten().as_ref() == Some(id) {
                    cell.hit = Hit::Card(id.clone());
                }
            }
        }
    }
    occupied
}

// Only suggest the name and carry if there is a unique full match in this
// catalogue and the carry also has equipment in this image. Never copy slots.
fn suggestion<'a>(db: &'a Value, board: &Layout) -> Option<(&'a str, &'a str)> {
    let ids: BTreeSet<_> = board.slots.iter().map(|s| s.0.as_str()).collect();
    if ids.len() != board.slots.len() {
        return None;
    }
    let mut found = list(&db["comps"]).iter().filter(|comp| {
        let units: Vec<_> = list(&comp["heroes"])
            .iter()
            .filter(|h| h["heroType"] == 0)
            .collect();
        units.len() == ids.len()
            && units
                .iter()
                .filter_map(|u| u["heroId"].as_str())
                .collect::<BTreeSet<_>>()
                == ids
    });
    let matched = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let name = matched["name"].as_str().filter(|n| {
        !n.is_empty()
            && n.chars().count() <= 28
            && n.chars().all(|ch| {
                ch.is_ascii_alphanumeric() || matches!(ch, '·' | ' ' | '\u{4e00}'..='\u{9fff}')
            })
    })?;
    let mut leaders = list(&matched["heroes"])
        .iter()
        .filter(|u| u["heroType"] == 0 && u["isCarry"] == true);
    let id = leaders.next()?["heroId"].as_str()?;
    (leaders.next().is_none() && board.slots.iter().any(|s| s.0 == id && !s.4.is_empty()))
        .then_some((name, id))
}

pub(super) fn recognize(db: &Value, dir: &Path, img: &RgbImage) -> Result<Value> {
    let grids = grid::detect(img);
    ensure!(
        !grids.is_empty(),
        "没找到完整的四排棋盘。请换张清晰的攻略图，或试试 AI 识图。"
    );
    if let Some(regions) = grid::regions(img, &grids) {
        // Neither geometry nor population identifies the final board. Wait
        // for an explicit choice before reading any portraits or side lists.
        return Ok(json!({"regions":regions, "size":img.dimensions()}));
    }
    ensure!(
        grids.len() == 1,
        "图中有多种可能的站位，请裁剪到一张完整棋盘，或试试 AI 识图。"
    );
    let grid = grids[0];
    let bank = Bank::load(db, dir).context("本季头像还没下载完整，请先在设置中同步阵容数据。")?;
    let occupied = cells(db, &bank, img, grid);
    let gear = gear::Gear::load(db, dir);
    let mut unresolved = Vec::new();
    let mut board = Layout {
        index: 2,
        level: occupied.len().clamp(1, 10) as u8,
        slots: vec![],
        carry: None,
    };
    for cell in occupied {
        let Hit::Card(id) = cell.hit else {
            unresolved.push(json!([null, cell.row, cell.col]));
            continue;
        };
        let (items, stars) = gear.read(img, cell.x, cell.y, grid.dx);
        board.slots.push((id, cell.row, cell.col, stars, items));
    }
    ensure!(
        board.slots.len() >= 2 && board.slots.len() >= unresolved.len(),
        "能核对的本季头像太少。请换张更清晰的图，或试试 AI 识图。"
    );
    let mut extras = Vec::new();
    let mut lineups = Vec::new();
    let mut title = None;
    let mut inferred = false;
    if unresolved.is_empty() {
        let confirmed = board.slots.iter().map(|s| s.0.clone()).collect::<Vec<_>>();
        for ids in variants::variants(db, dir, img, &confirmed) {
            let group = json!({"level":ids.len(),"ids":ids});
            match ids.len().cmp(&confirmed.len()) {
                std::cmp::Ordering::Less => lineups.push(group),
                std::cmp::Ordering::Greater => extras.push(group),
                std::cmp::Ordering::Equal => (),
            }
        }
        if let Some((name, carry)) = suggestion(db, &board) {
            title = Some(name.to_owned());
            inferred = true;
            board.carry = Some(carry.to_owned());
        } else {
            title = poster_labels::title(db, img, (grid.x, grid.y), grid.dx, &confirmed);
        }
    }
    let mut candidate = json!({"boards":[board],"extras":extras,"lineups":lineups});
    if let Some(raw) = candidate["boards"][0]["slots"].as_array_mut() {
        raw.extend(unresolved);
    }
    let mut result = poster::check(db, candidate)?;
    ensure!(
        list(&result["boards"][0]["slots"]).len() >= 2,
        "没有核对到足够的不同弈子，请换一张图。"
    );
    if let Some(title) = title {
        result["title"] = json!(title);
    }
    if let Some(warnings) = result["warnings"].as_array_mut() {
        if inferred {
            warnings.push(json!("名称和主 C 参考了本季同名单阵容，请核对。"));
        }
    }
    Ok(result)
}
