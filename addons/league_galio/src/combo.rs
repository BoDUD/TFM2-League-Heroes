//! 加里奥连招逻辑（Codex P2-10）：E 命中/R 落地后尽早起手 W 嘲讽，再接加速 Q。
//!
//! - 技能二（`skill2`）冷却仅 60 tick：无 `league_galio_e_cd` 时放 E 冲拳（击飞 45 tick = 0.75s），有 `e_cd` 且无
//!   `league_galio_w_cd` 且身边 `24_000` 内有敌方英雄时放 W 蓄力嘲讽（50 tick = 0.83s）。
//! - **E/R 命中立刻起手 W**：只要 `e_cd` 在（或刚落地）且 `!w_cd`、身边 `24_000` 内有敌方英雄（优先已被击飞者）、
//!   `skill2` 格子冷却好 → 立刻替 AI 按 `skill2` 开 W，把击飞结束到嘲讽之间的空档压到最小；
//! - **W / E 之后接加速 Q**：身上挂着 `league_galio_q_fast` 且 Q（技能一）就绪 → 优先朝被控/近身敌方英雄放加速 Q；
//! - **不空按双冷却技能二**：若 `e_cd` 与 `w_cd` 同时都在，AI 想按 `skill2` 会落入空分支白白走 60 tick 冷却，改为普攻。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{counted, dist, head, wlog, ID};

pub const PRIORITY: i32 = 110;
pub const E_CD: &str = "league_galio_e_cd";
pub const W_CD: &str = "league_galio_w_cd";
pub const Q_FAST: &str = "league_galio_q_fast";

pub const Q_RANGE: f64 = 55_000.0;
pub const W_NEAR: f64 = 24_000.0;
pub const AA_RANGE: f64 = 25_000.0;
pub const AWAY: f64 = 10_000.0;

pub type Pt = (f64, f64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foe {
    pub id: usize,
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub in_cc: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub at: Pt,
    pub r: f64,
    pub q_ready: bool,
    pub s2_ready: bool,
    pub e_cd: bool,
    pub w_cd: bool,
    pub q_fast: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Skill2,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Call {
    PressW(usize, &'static str),
    PressFastQ(usize, Pt, &'static str),
    VetoEmptyS2(usize, &'static str),
}

pub fn decide(me: &Me, foes: &[Foe], want: Want) -> Option<Call> {
    let w_reach = sk(W_NEAR);
    let q_reach = sk(Q_RANGE);

    // 1. E 刚打完（e_cd 在）且 W 没进冷却（!w_cd）且有敌方英雄在 W 范围内 -> 立刻起手 W 接控
    if me.s2_ready && me.e_cd && !me.w_cd {
        if let Some(t) = foes
            .iter()
            .filter(|f| dist(me.at, f.at) <= w_reach + me.r + f.r)
            .min_by(|a, b| (!a.in_cc).cmp(&(!b.in_cc)).then(a.hp.total_cmp(&b.hp)))
        {
            if !matches!(want, Want::Skill2) {
                return Some(Call::PressW(t.id, "E/R hit -> immediate W taunt start"));
            }
            return None;
        }
    }

    // 2. 加速 Q 窗口（q_fast）打开且 Q 就绪 -> 立刻朝受控/最近目标砸加速 Q
    if me.q_ready && me.q_fast {
        if let Some(t) = foes
            .iter()
            .filter(|f| dist(me.at, f.at) <= q_reach + me.r + f.r)
            .min_by(|a, b| (!a.in_cc).cmp(&(!b.in_cc)).then(a.hp.total_cmp(&b.hp)))
        {
            return Some(Call::PressFastQ(t.id, t.at, "q_fast ready -> cast accelerated Q on CC'd target"));
        }
    }

    // 3. E 和 W 都在内部冷却时，AI 按 skill2 会进空分支 -> 改为普攻
    if matches!(want, Want::Skill2) && me.e_cd && me.w_cd {
        if let Some(t) = foes
            .iter()
            .filter(|f| dist(me.at, f.at) <= AA_RANGE + me.r + f.r)
            .min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at)))
        {
            return Some(Call::VetoEmptyS2(t.id, "both E and W on internal CD -> AA instead of empty skill2"));
        }
    }

    None
}

const STOP: [CcKindV1; 9] = [
    CcKindV1::Airborne,
    CcKindV1::Stun,
    CcKindV1::Bind,
    CcKindV1::Taunt,
    CcKindV1::Fear,
    CcKindV1::Charm,
    CcKindV1::BlockSkill,
    CcKindV1::Animation,
    CcKindV1::ForceMove,
];

const HARD_CC: [CcKindV1; 6] = [
    CcKindV1::Airborne,
    CcKindV1::Stun,
    CcKindV1::Bind,
    CcKindV1::Taunt,
    CcKindV1::Fear,
    CcKindV1::Charm,
];

fn ready(e: &StableEntity<'_, '_>, slot: SkillSlotV1) -> bool {
    e.cooldown(slot).is_some_and(|c| c.unlocked && (c.remaining == 0 || c.charges > 0))
}

fn walking_away(base: Option<InputV1>, me: Pt, to: Pt) -> bool {
    base.is_some_and(|b| {
        b.kind == InputKindV1::Move.code() && dist((b.x as f64, b.y as f64), to) > dist(me, to) + AWAY
    })
}

#[derive(Clone, Default)]
pub struct GalioCombo {
    recalling: bool,
}

impl StablePlayerAi for GalioCombo {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:combo")
    }

    fn priority(&self) -> i32 {
        PRIORITY
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name == ID
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        self.recalling = match base {
            Some(b) => b.kind == InputKindV1::Return.code(),
            None => self.recalling,
        };
        if self.recalling || base.is_some_and(|b| b.kind == InputKindV1::Ult.code()) {
            return None;
        }
        let want = if base.is_some_and(|b| b.kind == InputKindV1::Skill2.code()) {
            Want::Skill2
        } else {
            Want::Other
        };
        let player = ctx.player_id();
        let (call, line) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            let id = e.id();
            if !e.is_alive()
                || (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| STOP.iter().any(|k| k.code() == c.kind)))
            {
                return None;
            }
            let (x, y) = e.pos();
            let team = e.team();
            let m = Me {
                at: (x as f64, y as f64),
                r: e.radius() as f64,
                q_ready: ready(&e, SkillSlotV1::Skill),
                s2_ready: ready(&e, SkillSlotV1::Skill2),
                e_cd: e.any_buff(|b| b.name() == E_CD),
                w_cd: e.any_buff(|b| b.name() == W_CD),
                q_fast: e.any_buff(|b| b.name() == Q_FAST),
            };
            let mut foes = Vec::new();
            for i in 0..sim.entity_count() {
                let Some(u) = sim.entity_at(i) else { continue };
                if u.team() == team || !u.is_alive() || !u.is_champion() || !u.is_targetable() || !sim.is_visible(team, u.id()) {
                    continue;
                }
                let (ux, uy) = u.pos();
                let (uhp, umax) = u.hp();
                let in_cc = (0..u.cc_count()).any(|k| u.cc_at(k).is_some_and(|c| HARD_CC.iter().any(|h| h.code() == c.kind)));
                foes.push(Foe {
                    id: u.id(),
                    at: (ux as f64, uy as f64),
                    r: u.radius() as f64,
                    hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                    in_cc,
                });
            }
            let c = decide(&m, &foes, want)?;
            let tp = match c {
                Call::PressW(t, _) | Call::VetoEmptyS2(t, _) => foes.iter().find(|f| f.id == t).map(|f| f.at),
                Call::PressFastQ(_, p, _) => Some(p),
            };
            if let Some(p) = tp {
                if !matches!(c, Call::VetoEmptyS2(..)) && walking_away(base, m.at, p) {
                    return None;
                }
            }
            (c, head(&sim, id))
        };
        let (cands, why): (Vec<InputV1>, &'static str) = match call {
            Call::PressW(t, why) => (vec![InputV1::action(InputKindV1::Skill2, InputTargetV1::target(t))], why),
            Call::VetoEmptyS2(t, why) => (vec![InputV1::action(InputKindV1::Attack, InputTargetV1::target(t))], why),
            Call::PressFastQ(t, p, why) => (
                vec![
                    InputV1::action(InputKindV1::Skill, InputTargetV1::pos(p.0.max(0.0) as u64, p.1.max(0.0) as u64)),
                    InputV1::action(InputKindV1::Skill, InputTargetV1::target(t)),
                ],
                why,
            ),
        };
        let input = cands.into_iter().find(|inp| ctx.is_valid_input(inp))?;
        if let Some(k) = counted("combo") {
            wlog(format!("{line} GALIO COMBO #{k}: {why}"));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_w_immediately_after_e_and_follows_with_fast_q() {
        let m = Me { at: (100_000.0, 100_000.0), r: 3_000.0, q_ready: true, s2_ready: true, e_cd: true, w_cd: false, q_fast: false };
        let f = Foe { id: 1, at: (118_000.0, 100_000.0), r: 3_000.0, hp: 0.7, in_cc: true };
        assert_eq!(decide(&m, &[f], Want::Other), Some(Call::PressW(1, "E/R hit -> immediate W taunt start")));

        let m2 = Me { w_cd: true, q_fast: true, ..m };
        assert!(matches!(decide(&m2, &[f], Want::Other), Some(Call::PressFastQ(1, _, _))));

        let m3 = Me { w_cd: true, q_ready: false, q_fast: false, ..m };
        assert!(matches!(decide(&m3, &[f], Want::Skill2), Some(Call::VetoEmptyS2(1, _))));
    }
}
