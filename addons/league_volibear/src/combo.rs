//! 沃利贝尔连招逻辑（Codex P2-11）：预判交战点先 E 再 Q，让 Q 眩晕把敌人留在 1.5 秒落雷圈内且自身吃到护盾。
//!
//! - E（技能二，`Position`，射程 `100_000`）延迟 90 tick（1.5 秒）落雷，自身站圈内获盾；Q（技能一）冲刺并眩晕 60 tick（1 秒）。
//! - 先 Q 后 E 时，1 秒眩晕盖不住 1.5 秒落雷。
//! - 本钩子在 AI 准备按 Q 冲向敌方英雄且 E 就绪时：
//!   - 预判交战点（距离较近时直接压目标脚下，中距离压目标与沃利贝尔之间的提前交战点）先按 **E**，下一 tick AI 照常 Q 冲进圈内晕住目标并吃到护盾；
//!   - **紧急打断例外**：若目标残血即将逃脱（≤ 25% 血）或正在引导/施法动画中需要立刻打断，直接放行 Q。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{counted, dist, head, wlog, Pt, ID};

pub const PRIORITY: i32 = 110;
pub const E_RANGE: f64 = 100_000.0;
pub const Q_RANGE: f64 = 60_000.0;
pub const URGENT_KILL_HP: f64 = 0.25;
pub const CLOSE_ENGAGE: f64 = 32_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foe {
    pub id: usize,
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub casting: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub at: Pt,
    pub r: f64,
    pub e_ready: bool,
}

/// 计算 E 落雷的预判交战点：近身直接放目标脚下，中远距离向沃利贝尔方向略微收 25% 让双方交锋与自身护盾都落在圈内。
pub fn predict_e_spot(me: Pt, target: Pt) -> Pt {
    let d = dist(me, target);
    if d <= sk(CLOSE_ENGAGE) {
        target
    } else {
        (target.0 + (me.0 - target.0) * 0.25, target.1 + (me.1 - target.1) * 0.25)
    }
}

pub fn decide_precast_e(me: &Me, target: &Foe) -> Option<Pt> {
    if !me.e_ready || target.casting || target.hp <= URGENT_KILL_HP {
        return None;
    }
    if dist(me.at, target.at) > sk(E_RANGE) + me.r + target.r {
        return None;
    }
    Some(predict_e_spot(me.at, target.at))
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
pub struct VolibearCombo {
    recalling: bool,
}

impl StablePlayerAi for VolibearCombo {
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
        if InputKindV1::from_code(b.kind) != Some(InputKindV1::Skill) {
            return None;
        }
        let tid = (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target)).then_some(b.target.target_id)?;
        let player = ctx.player_id();
        let (spot, line) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            let id = e.id();
            if !e.is_alive()
                || (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| STOP.iter().any(|k| k.code() == c.kind)))
            {
                return None;
            }
            let u = sim.get_entity(tid)?;
            if !u.is_alive() || !u.is_champion() || u.team() == e.team() || !u.is_targetable() || !sim.is_visible(e.team(), tid) {
                return None;
            }
            let (x, y) = e.pos();
            let (ux, uy) = u.pos();
            let (uhp, umax) = u.hp();
            let casting = (0..u.cc_count()).any(|i| u.cc_at(i).is_some_and(|c| c.kind == CcKindV1::Animation.code()));
            let m = Me { at: (x as f64, y as f64), r: e.radius() as f64, e_ready: ready(&e, SkillSlotV1::Skill2) };
            let f = Foe {
                id: tid,
                at: (ux as f64, uy as f64),
                r: u.radius() as f64,
                hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                casting,
            };
            let s = decide_precast_e(&m, &f)?;
            (s, head(&sim, id))
        };
        let cands = [
            InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(spot.0.max(0.0) as u64, spot.1.max(0.0) as u64)),
            InputV1::action(InputKindV1::Skill2, InputTargetV1::target(tid)),
        ];
        let input = cands.into_iter().find(|inp| ctx.is_valid_input(inp))?;
        if let Some(k) = counted("combo") {
            wlog(format!("{line} VOLIBEAR COMBO #{k}: E before Q at ({:.0}, {:.0}) for #{tid}", spot.0, spot.1));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precasts_e_before_q_unless_urgent_interrupt_or_execute() {
        let m = Me { at: (100_000.0, 100_000.0), r: 3_000.0, e_ready: true };
        let mid = Foe { id: 1, at: (152_000.0, 100_000.0), r: 3_000.0, hp: 0.8, casting: false };
        let spot = decide_precast_e(&m, &mid).unwrap();
        // Leads slightly toward Volibear so both engage and shield overlap
        assert!((spot.0 - 139_000.0).abs() < 1.0);
        // Urgent interrupt (target casting) -> allow instant Q
        let casting = Foe { casting: true, ..mid };
        assert_eq!(decide_precast_e(&m, &casting), None);
        // Low HP escaping -> allow instant Q
        let low = Foe { hp: 0.2, ..mid };
        assert_eq!(decide_precast_e(&m, &low), None);
    }
}
