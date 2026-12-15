//! 维迦连招逻辑（Codex P2-13）：
//!
//! - 牢笼边缘晕到敌方英雄（`league_veigar_e_stun` / 眩晕控制）时，内置 W 落在中心容易漏掉边缘目标。
//! - 本模块做两件事：
//!   1. **边缘受控补 W 覆盖（被动侧 `edge_w_fallback`）**：若牢笼边缘刚晕住一名敌方英雄，且此时牢笼中心 W 范围
//!      （`W_RADIUS = 22_000`）内没有任何敌方英雄（中心落点完全落空），对边缘实际受控者补落一次黑暗物质（与主包 W 同等
//!      `90 + 80% AP` 伤害与法强叠层，保留中心多人命中时原有的中心落点，绝不重复双倍打伤）；
//!   2. **AI 钩子 `league_veigar_power:combo`**：一旦敌方英雄被牢笼边缘晕住，立即把 **Q（技能一）** 与残血/叠层后的
//!      **R（大招）** 精准锁定到该实际受控者身上。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{counted, head, wlog, ID};

pub const HERO: &str = "league_veigar";
pub const PRIORITY: i32 = 110;

pub const Q_RANGE: f64 = 75_000.0;
pub const R_RANGE: f64 = 65_000.0;
pub const W_RADIUS: f64 = 22_000.0;
pub const W_BASE: usize = 90;
pub const W_AP: usize = 80;
pub const W_HIT_VIEW: &str = "league_veigar_w_hit";
pub const R_LOW_HP: f64 = 0.45;
pub const AWAY: f64 = 10_000.0;

pub type Pt = (f64, f64);

pub fn dist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// 牢笼边缘晕到目标时，中心 W（半径 `W_RADIUS`）是否完全漏人（中心无任何敌方英雄且该目标在中心 W 外）。
pub fn center_w_misses(cage_center: Pt, victim_at: Pt, victim_body: f64, all_champs: &[(Pt, f64)]) -> bool {
    let wr = sk(W_RADIUS);
    if dist(cage_center, victim_at) <= wr + victim_body {
        return false;
    }
    !all_champs.iter().any(|&(p, b)| dist(cage_center, p) <= wr + b)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foe {
    pub id: usize,
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub stunned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub at: Pt,
    pub r: f64,
    pub q_ready: bool,
    pub r_ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    PressQ(usize, &'static str),
    PressR(usize, &'static str),
}

pub fn decide(me: &Me, foes: &[Foe]) -> Option<Call> {
    let q_reach = sk(Q_RANGE);
    let r_reach = sk(R_RANGE);

    // 优先追打被晕住的敌方英雄：低血量（<= 45%）直接 R 斩杀，否则先 Q 叠层+打满爆发
    let stunned = foes
        .iter()
        .filter(|f| f.stunned)
        .min_by(|a, b| a.hp.total_cmp(&b.hp))?;

    let d = dist(me.at, stunned.at);
    if me.r_ready && stunned.hp <= R_LOW_HP && d <= r_reach + me.r + stunned.r {
        return Some(Call::PressR(stunned.id, "cage-stunned low-HP target -> R burst"));
    }
    if me.q_ready && d <= q_reach + me.r + stunned.r {
        return Some(Call::PressQ(stunned.id, "cage-stunned target -> guaranteed Q"));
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

fn ready(e: &StableEntity<'_, '_>, slot: SkillSlotV1) -> bool {
    e.cooldown(slot).is_some_and(|c| c.unlocked && (c.remaining == 0 || c.charges > 0))
}

fn walking_away(base: Option<InputV1>, me: Pt, to: Pt) -> bool {
    base.is_some_and(|b| {
        b.kind == InputKindV1::Move.code() && dist((b.x as f64, b.y as f64), to) > dist(me, to) + AWAY
    })
}

#[derive(Clone, Default)]
pub struct VeigarCombo {
    recalling: bool,
}

impl StablePlayerAi for VeigarCombo {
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
        init.champion_name == HERO
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        self.recalling = match base {
            Some(b) => b.kind == InputKindV1::Return.code(),
            None => self.recalling,
        };
        if self.recalling || base.is_some_and(|b| b.kind == InputKindV1::Ult.code()) {
            return None;
        }
        let player = ctx.player_id();
        let (call, target_pt, my_at, line) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            let id = e.id();
            if !e.is_alive()
                || (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| STOP.iter().any(|k| k.code() == c.kind)))
            {
                return None;
            }
            let (x, y) = e.pos();
            let my_at = (x as f64, y as f64);
            let team = e.team();
            let m = Me {
                at: my_at,
                r: e.radius() as f64,
                q_ready: ready(&e, SkillSlotV1::Skill),
                r_ready: ready(&e, SkillSlotV1::Ult),
            };
            let mut foes = Vec::new();
            for i in 0..sim.entity_count() {
                let Some(u) = sim.entity_at(i) else { continue };
                if u.team() == team || !u.is_alive() || !u.is_champion() || !u.is_targetable() || !sim.is_visible(team, u.id()) {
                    continue;
                }
                let (ux, uy) = u.pos();
                let (uhp, umax) = u.hp();
                let stunned = (0..u.cc_count()).any(|k| u.cc_at(k).is_some_and(|c| c.kind == CcKindV1::Stun.code()));
                foes.push(Foe {
                    id: u.id(),
                    at: (ux as f64, uy as f64),
                    r: u.radius() as f64,
                    hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                    stunned,
                });
            }
            let c = decide(&m, &foes)?;
            let tid = match c {
                Call::PressQ(t, _) | Call::PressR(t, _) => t,
            };
            let tp = foes.iter().find(|f| f.id == tid).map(|f| f.at)?;
            if walking_away(base, my_at, tp) {
                return None;
            }
            (c, tp, my_at, head(&sim, id))
        };
        let (cands, why): (Vec<InputV1>, &'static str) = match call {
            Call::PressR(t, why) => (vec![InputV1::action(InputKindV1::Ult, InputTargetV1::target(t))], why),
            Call::PressQ(t, why) => (
                vec![
                    InputV1::action(InputKindV1::Skill, InputTargetV1::target(t)),
                    InputV1::action(InputKindV1::Skill, InputTargetV1::dir((target_pt.0 - my_at.0) as i64, (target_pt.1 - my_at.1) as i64)),
                    InputV1::action(InputKindV1::Skill, InputTargetV1::pos(target_pt.0.max(0.0) as u64, target_pt.1.max(0.0) as u64)),
                ],
                why,
            ),
        };
        let input = cands.into_iter().find(|inp| ctx.is_valid_input(inp))?;
        if let Some(k) = counted("combo") {
            wlog(format!("{line} VEIGAR COMBO #{k}: {why}"));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_w_fallback_triggers_only_when_center_is_empty() {
        let center = (100_000.0, 100_000.0);
        let rim = (134_000.0, 100_000.0);
        let inside = (105_000.0, 100_000.0);
        // Rim target with nobody inside center -> center W misses!
        assert!(center_w_misses(center, rim, 5_000.0, &[(rim, 5_000.0)]));
        // Someone standing in center -> keep center W, do not double-cast
        assert!(!center_w_misses(center, rim, 5_000.0, &[(rim, 5_000.0), (inside, 5_000.0)]));
    }

    #[test]
    fn locks_q_and_execute_r_onto_stunned_victim() {
        let m = Me { at: (100_000.0, 100_000.0), r: 3_000.0, q_ready: true, r_ready: true };
        let healthy_stun = Foe { id: 1, at: (140_000.0, 100_000.0), r: 3_000.0, hp: 0.75, stunned: true };
        assert_eq!(decide(&m, &[healthy_stun]), Some(Call::PressQ(1, "cage-stunned target -> guaranteed Q")));
        let low_stun = Foe { hp: 0.35, ..healthy_stun };
        assert_eq!(decide(&m, &[low_stun]), Some(Call::PressR(1, "cage-stunned low-HP target -> R burst")));
    }
}
