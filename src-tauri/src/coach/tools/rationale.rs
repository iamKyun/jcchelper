//! A valid single action does not authorize a second order hidden in its
//! explanation. Reuse the checked spend for both the timeline and the HUD.
use super::Snapshot;
use regex::Regex;
use std::sync::LazyLock;

// Remove only non-imperative references, then inspect the entire sentence.
// A negation or an "if" at the start cannot excuse a later instruction.
static REFERENCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?:核对|复核|重算|再算|确认)(?:升级|刷新|搜牌|买牌)(?:费用|成本|预算|条件)",
        r"|(?:如果|若|一旦|等)?(?:刷到|搜到)(?:目标牌?|主力|对子|需要的牌)(?:就|即|先)?停",
        r"|(?:若|如果|现在|这时)?(?:刷新|升级|升人口|搜牌)(?:会|就会|容易|可能)(?:错过|掉息|少吃|推迟|打破|耽误|影响|挤占)",
        r"|(?:拿到|到手|买到)(?:后|再)(?:复核|核对|重算|确认)|kda",
    )).unwrap()
});
static NO_SPEND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?:先不|暂不|不急着|别|不再|不要)(?:刷新|刷牌|刷|搜牌|搜|[dｄ]+|升级|升人口|买经验|花钱)",
    )
    .unwrap()
});
static SPEND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"刷|搜|[dｄ]|roll|重掷|梭哈|赌光|allin|花钱|花光|花掉|清仓|清空商店|卖|购|买|拿|入手|收下",
        r"|升级|升人口|升到|拉人口|抢人口|上人口|点经验|补经验|xp|levelup|破息|花到底|(?:赶紧|直接|现在|立刻|马上|先|再|去|连点)[fｆ]",
        r"|(?:拉|升|上|速|冲|跳|点|按|连按|攒到)(?:到|至|到第|到达)?[0-9０-９一二两三四五六七八九十满fｆ]",
        r"|[0-9０-９零一二两三四五六七八九十百]+(?:金币?|块|元|次|下|抽|费经验|利息)",
        r"|(?:花|余|剩|留|停|守|保|存|攒|耗|掉到|到)[了下在住够足至到出]*[0-9０-９零一二两三四五六七八九十百]+(?:$|停)",
    )).unwrap()
});

fn compact(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

impl Snapshot {
    pub(super) fn checked_reason(&self, action: &str, spent: u16, reason: &str) -> String {
        let wallet = self.funds();
        let gold = self.b.gold;
        let mut check = compact(reason);
        if action == "buy" {
            check = check.replace("买后核对", "").replace("买完核对", "");
        }
        if action == "hold" {
            if let Some(g) = gold {
                let floor = self.reserve(g);
                if floor > 0 && floor <= g {
                    check = check.replace(&format!("留{floor}金"), "");
                }
            }
            if let Some(carry) = Self::carry_id(self.target_comp()) {
                let name = self.name(carry);
                if !name.is_empty()
                    && !self.pending(carry)
                    && !self.exclusive(carry)
                    && gold
                        .zip(self.price(carry))
                        .is_some_and(|(g, p)| wallet.spend(g, p))
                {
                    check = check.replace(&format!("{}来再拿", compact(name)), "");
                }
            }
        }
        let contradicts = NO_SPEND.find_iter(&check).any(|m| {
            let phrase = m.as_str();
            (spent > 0 && phrase.contains("花钱"))
                || (action == "roll" && phrase.contains(['刷', '搜', 'd', 'ｄ']))
                || (action == "level" && (phrase.contains('升') || phrase.contains("买经验")))
        });
        let remaining = NO_SPEND.replace_all(&check, "");
        if !contradicts && !SPEND.is_match(&REFERENCE.replace_all(&remaining, "")) {
            return reason.to_owned();
        }

        // Never recompute a different plan here. In particular the model
        // may have chosen fewer rolls than the local maximum.
        let after = gold.and_then(|g| g.checked_sub(spent));
        let mut note = match (action, after) {
            ("buy", Some(left)) => {
                let budget = if wallet.protect > 0 {
                    format!("仍能守住投资的 {} 金", wallet.protect)
                } else if wallet.cap == 0 {
                    "本局不计利息".to_owned()
                } else if wallet.interest(left) == 0 {
                    "本轮没有利息".to_owned()
                } else {
                    format!("可吃 {} 金利息", wallet.interest(left))
                };
                format!("先保住本店这张牌。买后剩 {left} 金，{budget}。拿到后再核对星级和余额。")
            }
            ("roll", Some(left)) => format!(
                "这轮最多花 {spent} 金，给来牌留出预算。见到目标就停，没来牌也在 {left} 金停手。"
            ),
            ("level", Some(left)) => {
                format!("这次升级后还剩 {left} 金。等新等级和备战席读清，再核对能补谁。")
            }
            ("hold", Some(g)) if wallet.protect > 0 => format!(
                "当前 {g} 金，先保住投资的 {} 金。商店或经验变化后再算能动用多少。",
                wallet.protect
            ),
            ("hold", Some(g)) => {
                format!("留住当前的 {g} 金，先看自然来牌。商店或血量变化后再算能花多少。")
            }
            ("deploy", _) => "先核对上下场的弈子，等换人后的羁绊和星级确认再判断。".into(),
            ("augment", _) => "先确认强化选择，等已选图标读清再按新条件计算预算。".into(),
            ("pivot", _) => "先对照已有的弈子和装备。确认方向前，保留当前阵容。".into(),
            _ => "等金币和商店读清后，再核对本轮预算。".into(),
        };
        // Keep a complete, independent observation. Never splice a clause
        // out of a conditional or truncate a stop condition.
        if let Some((first, _)) = reason.split_once('。') {
            if !first.is_empty()
                && !SPEND.is_match(&compact(first))
                && !["如果", "要是", "若", "一旦"]
                    .iter()
                    .any(|word| first.contains(word))
                && first.chars().count() + note.chars().count() < 130
            {
                note = format!("{first}。{note}");
            }
        }
        note
    }
}
