//! Positive scene markers only. These strings live inside the OCR pass; never persist OCR text.
use super::{placement::Evidence, Line};

#[derive(Clone, Default)]
pub(super) struct Cues {
    pub scout: bool,
    pub draft: bool,
    pub end: Evidence,
    pub picked: Vec<String>,
}
impl Cues {
    pub fn read(lines: &[Line], augments: &[(String, String)]) -> Self {
        let mut cues = Self::default();
        let mut has_augments = false;
        for row in lines {
            let s = &row.s;
            let any = |keys: &[&str]| keys.iter().any(|t| s.contains(t));
            cues.scout |= any(&[
                "返回己方",
                "返回我的棋盘",
                "回到我的棋盘",
                "回到己方",
                "返回自己",
                "返回我方",
                "回到自己",
                "回到我方",
                "返回主场",
                "正在观战",
                "查看对手",
                "对手棋盘",
                "返回棋盘视角",
            ]);
            cues.draft |= any(&[
                "选秀阶段",
                "选秀环节",
                "共享选秀",
                "选秀回合",
                "抢装备阶段",
                "共享征召",
                "选秀倒计时",
            ]);
            has_augments |= any(&["已选强化", "我的强化", "已选海克斯", "已获得强化"]);
        }
        cues.end = Evidence::read(lines);
        if cues.scout || cues.draft {
            cues.end.block();
        }
        if has_augments {
            cues.picked = lines
                .iter()
                .filter_map(|l| {
                    augments
                        .iter()
                        .find(|(label, _)| label == &l.s && label.chars().count() >= 2)
                        .map(|(_, id)| id.clone())
                })
                .take(3)
                .collect();
        }
        cues
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn read(s: &[&str]) -> Cues {
        let lines = s
            .iter()
            .map(|s| Line {
                s: s.to_string(),
                x: 1.,
                y: 1.,
                h: 12.,
            })
            .collect::<Vec<_>>();
        Cues::read(&lines, &[("飞升".into(), "2021".into())])
    }
    #[test]
    fn scene_is_not_inferred_from_an_ordinary_task_or_candidate() {
        let a = read(&["飞升", "选秀前刷新", "第2名"]);
        assert!(!a.draft && !a.end.result() && !a.scout && a.picked.is_empty());
        assert!(read(&["返回我的棋盘"]).scout);
        assert!(read(&["选秀阶段"]).draft);
        assert_eq!(read(&["本局排徭第3徭"]).end.place(), Some(3));
        assert!(!read(&["本局排位第3回合"]).end.result());
        assert_eq!(read(&["对局结算", "第4名", "第2名"]).end.place(), None);
        let result = read(&["本局排名", "第4名"]);
        assert!(result.end.result());
        assert_eq!(result.end.place(), Some(4));
        assert_eq!(read(&["我的强化", "飞升"]).picked, vec!["2021"]);
    }
}
