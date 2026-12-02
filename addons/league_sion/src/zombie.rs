//! 亡灵不回城。优先追打附近的敌方英雄，其次追打最近可见的敌方单位（忽略中立野怪）。
//! 普攻因距离或冷却无效时先走近。没有可见目标时朝敌方水晶推进，被控时拦下回城并等待控制结束。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{counted, head, sn, wlog, ID};

/// 在连招钩子之后运行，让亡灵的行动优先。
pub const ZOMBIE_PRIORITY: i32 = 130;
/// 这么远内有敌方英雄就先扑英雄（大地图版按 `sk` 缩放）。
pub const CHAMP_REACH: u64 = 90_000;
/// 回城被打断时，若目标过近则沿方向外推到至少这么远，确保越过引擎移动取消阈值。
pub const CANCEL_RECALL_STEP: u64 = 3_000;

type Pt = (u64, u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Foe {
    id: usize,
    at: Pt,
    champion: bool,
}

fn is_neutral(kind: Option<EntityKindV1>) -> bool {
    matches!(kind, Some(EntityKindV1::Jungle | EntityKindV1::Epic | EntityKindV1::Serpen))
}

fn closest_foe(me: Pt, foes: impl Iterator<Item = Foe>) -> Option<Foe> {
    let reach_sq = sk(CHAMP_REACH).saturating_pow(2);
    foes.min_by_key(|f| {
        let distance = me.0.abs_diff(f.at.0).saturating_pow(2)
            .saturating_add(me.1.abs_diff(f.at.1).saturating_pow(2));
        (!f.champion || distance > reach_sq, distance, f.id)
    })
}

fn push_beyond_cancel(me: Pt, goal: Pt) -> Option<Pt> {
    let dx = goal.0 as f64 - me.0 as f64;
    let dy = goal.1 as f64 - me.1 as f64;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist == 0.0 || dist >= CANCEL_RECALL_STEP as f64 {
        return None;
    }
    let scale = CANCEL_RECALL_STEP as f64 / dist;
    let x = (me.0 as f64 + dx * scale).round();
    let y = (me.1 as f64 + dy * scale).round();
    if x < 0.0 || y < 0.0 {
        return None;
    }
    Some((x as u64, y as u64))
}

fn replacement(
    me: Pt,
    foe: Option<Foe>,
    nexus: Option<Pt>,
    recalling: bool,
    stopped: bool,
    mut valid: impl FnMut(&InputV1) -> bool,
) -> Option<InputV1> {
    if !stopped {
        if let Some(f) = foe {
            let attack = InputV1::action(InputKindV1::Attack, InputTargetV1::target(f.id));
            if valid(&attack) {
                return Some(attack);
            }
        }
        for goal in [foe.map(|f| f.at), nexus].into_iter().flatten() {
            if goal == me {
                continue;
            }
            if recalling {
                if let Some((nx, ny)) = push_beyond_cancel(me, goal) {
                    let step = InputV1::move_to(nx, ny);
                    if valid(&step) {
                        return Some(step);
                    }
                }
            }
            let movement = InputV1::move_to(goal.0, goal.1);
            if valid(&movement) {
                return Some(movement);
            }
        }
    }
    // Returning None would leave the original recall in place.
    recalling.then(|| InputV1::move_to(me.0, me.1))
}

/// 放不出普攻的控制、被强制位移时不动。
const STOP: [CcKindV1; 7] = [
    CcKindV1::Airborne, CcKindV1::Stun, CcKindV1::Taunt, CcKindV1::Fear,
    CcKindV1::Charm, CcKindV1::Animation, CcKindV1::ForceMove,
];

#[derive(Clone, Default)]
pub struct Zombie;

impl StablePlayerAi for Zombie {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:zombie")
    }

    fn priority(&self) -> i32 {
        ZOMBIE_PRIORITY
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name == ID
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        let player = ctx.player_id();
        let want = base.and_then(|b| InputKindV1::from_code(b.kind));
        if want == Some(InputKindV1::Attack) {
            return None;
        }
        let recalling = want == Some(InputKindV1::Return);
        let (me, at, stopped, foe, nexus) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion().filter(|e| e.is_alive())?;
            let zombie = sn("p_zombie");
            let fall = sn("p_fall");
            if !(0..e.buff_count()).filter_map(|i| e.buff_at(i)).any(|b| {
                let n = b.name();
                n == zombie || n == fall
            }) {
                return None;
            }
            let stopped = (0..e.cc_count()).filter_map(|i| e.cc_at(i))
                .any(|c| CcKindV1::from_code(c.kind).is_some_and(|kind| STOP.contains(&kind)));
            let (at, team) = (e.pos(), e.team());
            let mut nexus = None;
            let foe = if stopped {
                None
            } else {
                closest_foe(at, (0..sim.entity_count()).filter_map(|i| {
                    let u = sim.entity_at(i)?;
                    if u.team() == team || !u.is_alive() || is_neutral(u.kind()) {
                        return None;
                    }
                    if u.kind() == Some(EntityKindV1::Nexus) {
                        nexus = Some(u.pos());
                    }
                    (u.is_targetable() && sim.is_visible(team, u.id()))
                        .then(|| Foe { id: u.id(), at: u.pos(), champion: u.is_champion() })
                }))
            };
            (e.id(), at, stopped, foe, nexus)
        };
        let input = replacement(at, foe, nexus, recalling, stopped, |input| ctx.is_valid_input(input))?;
        if recalling {
            if let Some(n) = counted("zombie") {
                if let Some(sim) = ctx.sim() {
                    let action = match InputKindV1::from_code(input.kind) {
                        Some(InputKindV1::Attack) => format!("attack #{}", input.target.target_id),
                        _ if (input.x, input.y) == at => "wait".to_string(),
                        _ => format!("advance to ({}, {})", input.x, input.y),
                    };
                    wlog(format!("{} ZOMBIE #{n}: recall replaced with {action}", head(&sim, me)));
                }
            }
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: Pt = (100_000, 100_000);
    const NEXUS: Pt = (400_000, 100_000);
    const CHAMPION: Foe = Foe { id: 2, at: (160_000, 100_000), champion: true };
    const MINION: Foe = Foe { id: 1, at: (120_000, 100_000), champion: false };

    #[test]
    fn the_zombie_prefers_a_nearby_champion() {
        assert_eq!(closest_foe(ME, [MINION, CHAMPION].into_iter()), Some(CHAMPION));
        let distant = Foe { at: (300_000, 100_000), ..CHAMPION };
        assert_eq!(closest_foe(ME, [MINION, distant].into_iter()), Some(MINION));
    }

    #[test]
    fn an_out_of_range_attack_becomes_a_chase() {
        let chase = InputV1::move_to(CHAMPION.at.0, CHAMPION.at.1);
        let attack = InputV1::action(InputKindV1::Attack, InputTargetV1::target(CHAMPION.id));
        let mut available = [chase];
        assert_eq!(replacement(ME, Some(CHAMPION), Some(NEXUS), true, false, |order| available.contains(order)), Some(chase));
        available[0] = attack;
        assert_eq!(replacement(ME, Some(CHAMPION), Some(NEXUS), true, false, |order| available.contains(order)), Some(attack));
    }

    #[test]
    fn no_visible_target_still_allows_advancing() {
        let advance = InputV1::move_to(NEXUS.0, NEXUS.1);
        let valid = |order: &InputV1| *order == advance;
        assert_eq!(replacement(ME, None, Some(NEXUS), true, false, valid), Some(advance));
        assert_eq!(replacement(ME, Some(CHAMPION), Some(NEXUS), true, false, valid), Some(advance));
        assert_eq!(replacement(ME, None, Some(NEXUS), false, false, valid), Some(advance));
    }

    #[test]
    fn a_recall_is_replaced_even_when_combat_inputs_are_blocked() {
        let hold = InputV1::move_to(ME.0, ME.1);
        assert_eq!(replacement(ME, Some(CHAMPION), Some(NEXUS), true, false, |_| false), Some(hold));
        assert_eq!(replacement(ME, Some(CHAMPION), Some(NEXUS), true, true, |_| true), Some(hold));
        assert_eq!(replacement(ME, Some(CHAMPION), Some(NEXUS), false, true, |_| true), None);
    }

    #[test]
    fn close_range_recall_cancel_steps_past_threshold() {
        let close = Foe { id: 3, at: (ME.0 + 1_000, ME.1), champion: true };
        let nudged = InputV1::move_to(ME.0 + CANCEL_RECALL_STEP, ME.1);
        let exact = InputV1::move_to(close.at.0, close.at.1);
        // When recalling with attack on cooldown and target very close, step past cancel threshold
        assert_eq!(replacement(ME, Some(close), Some(NEXUS), true, false, |o| *o == nudged || *o == exact), Some(nudged));
        // When not recalling, move straight to the close target
        assert_eq!(replacement(ME, Some(close), Some(NEXUS), false, false, |o| *o == nudged || *o == exact), Some(exact));
    }

    #[test]
    fn neutral_monsters_are_ignored() {
        assert!(is_neutral(Some(EntityKindV1::Jungle)));
        assert!(is_neutral(Some(EntityKindV1::Epic)));
        assert!(is_neutral(Some(EntityKindV1::Serpen)));
        assert!(!is_neutral(Some(EntityKindV1::Champion)));
        assert!(!is_neutral(Some(EntityKindV1::Minion)));
        assert!(!is_neutral(Some(EntityKindV1::Tower)));
        assert!(!is_neutral(None));
    }
}
