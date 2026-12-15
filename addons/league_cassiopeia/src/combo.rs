//! 卡西奥佩娅连招逻辑（Codex P2-20）：优先用普攻槽（双生毒牙 E）持续追打仍处于中毒状态的敌方英雄。
//!
//! - 普攻槽承担双生毒牙（射程 `60_000`），目标带 `league_cassiopeia_poison` 时增伤 + 回血；
//! - **优先打中毒英雄**：同等安全射程内（`60_000` + 半径），若 AI 准备普攻一名未中毒目标（或小兵），但射程内有另一名
//!   仍中毒的敌方英雄 → 优先把双生毒牙改打中毒英雄（按血量比例最低挑）；中毒结束或离开射程后立即取消优先；
//! - **未中毒先 Q 挂毒**：射程内无人中毒且 AI 准备普攻满血未中毒英雄、Q（技能一）就绪 → 先 Q 挂毒再持续毒牙输出。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{counted, head, wlog, ID};

pub const PRIORITY: i32 = 110;
pub const POISON: &str = "league_cassiopeia_poison";
pub const AA_RANGE: f64 = 60_000.0;
pub const Q_RANGE: f64 = 80_000.0;

pub type Pt = (f64, f64);

pub fn dist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foe {
    pub id: usize,
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub poisoned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub at: Pt,
    pub r: f64,
    pub q_ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Call {
    FangPoisoned(usize, &'static str),
    CastQFirst(usize, Pt, &'static str),
}

pub fn decide(me: &Me, foes: &[Foe], want_attack: Option<usize>) -> Option<Call> {
    let tid = want_attack?;
    let current = foes.iter().find(|f| f.id == tid);
    // 当前目标已经中毒：保持继续毒牙连喷
    if current.is_some_and(|f| f.poisoned) {
        return None;
    }

    // 1. 射程内有另一名正在中毒的敌方英雄 -> 立刻切双生毒牙吃满增伤与回血
    if let Some(p) = foes
        .iter()
        .filter(|f| f.poisoned && dist(me.at, f.at) <= AA_RANGE + me.r + f.r)
        .min_by(|a, b| a.hp.total_cmp(&b.hp))
    {
        return Some(Call::FangPoisoned(p.id, "redirect Twin Fang onto poisoned enemy champion"));
    }

    // 2. 射程内无人中毒，且 Q 就绪、目标为非残血英雄 -> 先 Q 挂毒再毒牙
    if me.q_ready {
        if let Some(t) = current {
            if t.hp > 0.25 && dist(me.at, t.at) <= sk(Q_RANGE) + me.r + t.r {
                return Some(Call::CastQFirst(t.id, t.at, "poison with Q before unempowered Twin Fang"));
            }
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

fn ready(e: &StableEntity<'_, '_>, slot: SkillSlotV1) -> bool {
    e.cooldown(slot).is_some_and(|c| c.unlocked && (c.remaining == 0 || c.charges > 0))
}

#[derive(Clone, Default)]
pub struct CassiopeiaCombo {
    recalling: bool,
}

impl StablePlayerAi for CassiopeiaCombo {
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
        if self.recalling {
            return None;
        }
        let b = base?;
        if InputKindV1::from_code(b.kind) != Some(InputKindV1::Attack) {
            return None;
        }
        let tid = (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target)).then_some(b.target.target_id)?;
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
            let m = Me { at: (x as f64, y as f64), r: e.radius() as f64, q_ready: ready(&e, SkillSlotV1::Skill) };
            let mut foes = Vec::new();
            for i in 0..sim.entity_count() {
                let Some(u) = sim.entity_at(i) else { continue };
                if u.team() == team || !u.is_alive() || !u.is_champion() || !u.is_targetable() || !sim.is_visible(team, u.id()) {
                    continue;
                }
                let (ux, uy) = u.pos();
                let (uhp, umax) = u.hp();
                foes.push(Foe {
                    id: u.id(),
                    at: (ux as f64, uy as f64),
                    r: u.radius() as f64,
                    hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                    poisoned: u.any_buff(|bf| bf.name() == POISON),
                });
            }
            (decide(&m, &foes, Some(tid))?, head(&sim, id))
        };
        let (cands, why): (Vec<InputV1>, &'static str) = match call {
            Call::FangPoisoned(t, why) => (vec![InputV1::action(InputKindV1::Attack, InputTargetV1::target(t))], why),
            Call::CastQFirst(t, p, why) => (
                vec![
                    InputV1::action(InputKindV1::Skill, InputTargetV1::pos(p.0.max(0.0) as u64, p.1.max(0.0) as u64)),
                    InputV1::action(InputKindV1::Skill, InputTargetV1::target(t)),
                ],
                why,
            ),
        };
        let input = cands.into_iter().find(|inp| ctx.is_valid_input(inp))?;
        if let Some(k) = counted("combo") {
            wlog(format!("{line} CASSIOPEIA COMBO #{k}: {why}"));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prioritizes_poisoned_champion_over_closer_unpoisoned_foe() {
        let m = Me { at: (100_000.0, 100_000.0), r: 3_000.0, q_ready: true };
        let closer_clean = Foe { id: 1, at: (130_000.0, 100_000.0), r: 3_000.0, hp: 0.8, poisoned: false };
        let poisoned = Foe { id: 2, at: (155_000.0, 100_000.0), r: 3_000.0, hp: 0.8, poisoned: true };
        assert_eq!(decide(&m, &[closer_clean, poisoned], Some(1)), Some(Call::FangPoisoned(2, "redirect Twin Fang onto poisoned enemy champion")));
        // Poison expired -> falls back to Q first
        let expired = Foe { poisoned: false, ..poisoned };
        assert!(matches!(decide(&m, &[closer_clean, expired], Some(1)), Some(Call::CastQFirst(1, _, _))));
    }
}
