//! 阿克尚连招逻辑（Codex P2-19 + PR #903 审查修复）：
//!
//! 1. **E 荡绳选清净弧线（`swing_plan_best`）**：在原有的 4 条候选荡绳弧线中，沿弧线采样 5 个点，
//!    尽量选择让主目标比周围小兵/其他敌方单位更近的一侧弧线，减少摆荡中途子弹飘到小兵身上漏掉三环爆发与护盾；
//! 2. **三环收尾优先（`AkshanCombo`）**：复用 `super::stack_name(id)`（`league_akshan_p_s:{caster}`）与
//!    `super::count_buff` 精确读取**本施法者**叠出的层数（绝不把其他施法者的层数计入）；当敌方英雄身上已有
//!    2 层且在普攻射程内时，优先补这一发普攻打出第三环额外伤害与护盾；危急时完整保留 E 脱离与 R 斩杀（`UltAi`）。

use game_places::terrain::Map;
use mod_api_stable::*;

use game_places::skill_scale::sk;
use super::{count_buff, dist, head, logged, stack_name, swing_at_on, wlog, HERO, HOOK_OFF, ID, ROPE_R, SWEEP, SWING_T};

pub const PRIORITY: i32 = 110;
pub const AA_RANGE: f64 = 55_000.0;
pub const TOWER_REACH: f64 = 75_000.0;

pub type Pt = (f64, f64);

/// 从目标的真实 buff 名称列表统计**指定施法者**挂上去的无所不用层数（匹配 `stack_name(caster)`）。
pub fn stacks_for_caster(caster: usize, enemy_buffs: &[&str]) -> usize {
    let want = stack_name(caster);
    enemy_buffs.iter().filter(|&&n| n == want).count()
}

/// 结合场上其他敌方单位（小兵/非目标单位）挑出最容易保持主目标为最近目标的荡绳弧线。
/// 无干扰单位时退化为 `swing_plan_on` 的完全一致行为。
pub fn swing_plan_best(map: Map, me: Pt, target: Pt, blockers: &[Pt]) -> (Pt, f64, f64) {
    let mid = map.center();
    let (dx, dy) = (target.0 - me.0, target.1 - me.1);
    let d = (dx * dx + dy * dy).sqrt();
    let base = if d < 1.0 { 0.0 } else { dy.atan2(dx) };
    let mut best: Option<(f64, Pt, f64, f64)> = None;
    let rope = sk(ROPE_R);
    for side in [1.0, -1.0] {
        let h = base + side * HOOK_OFF;
        let a = (me.0 + rope * h.cos(), me.1 + rope * h.sin());
        let a0 = (me.1 - a.1).atan2(me.0 - a.0);
        for dir in [1.0, -1.0] {
            let th = a0 + dir * SWEEP;
            let end = (a.0 + rope * th.cos(), a.1 + rope * th.sin());
            let below = if a.1 > me.1 { 100_000.0 } else { 0.0 };
            let mut blocked_steps = 0.0;
            if !blockers.is_empty() {
                for step in 1..=5 {
                    let age = SWING_T * step / 5;
                    let p = swing_at_on(map, a, a0, dir, age);
                    let dt = dist(p, target);
                    if blockers.iter().any(|&b| dist(p, b) + 2_000.0 < dt) {
                        blocked_steps += 1.0;
                    }
                }
            }
            let score = dist(end, target) + below + 18_000.0 * blocked_steps + 0.1 * dist(a, mid);
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, a, a0, dir));
            }
        }
    }
    let (_, a, a0, dir) = best.unwrap();
    (a, a0, dir)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foe {
    pub id: usize,
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub stacks: usize,
}

/// 射程内有 2 层三环标记（差 1 下引爆额外伤害 + 护盾）且不在塔下送死的敌方英雄 -> 优先补这一枪。
pub fn proc_two_stack(me: Pt, my_r: f64, me_hp: f64, foes: &[Foe], towers: &[Pt], current_target: Option<usize>) -> Option<usize> {
    let pick = foes
        .iter()
        .filter(|f| f.stacks >= 2 && dist(me, f.at) <= AA_RANGE + my_r + f.r)
        .filter(|f| me_hp >= 0.35 || f.hp <= 0.25)
        .filter(|f| !towers.iter().any(|&t| dist(t, me) <= TOWER_REACH) || f.hp <= 0.25)
        .min_by(|a, b| a.hp.total_cmp(&b.hp))?;
    (current_target != Some(pick.id)).then_some(pick.id)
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

#[derive(Clone, Default)]
pub struct AkshanCombo {
    recalling: bool,
}

impl StablePlayerAi for AkshanCombo {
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
        if self.recalling {
            return None;
        }
        // 只在普攻切目标时纠偏，绝不打断 E 脱离或 UltAi 的 R 决策
        let b = base?;
        if InputKindV1::from_code(b.kind) != Some(InputKindV1::Attack) {
            return None;
        }
        let cur = (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target)).then_some(b.target.target_id);
        let player = ctx.player_id();
        let (tid, line, do_log) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            let id = e.id();
            if !e.is_alive()
                || (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| STOP.iter().any(|k| k.code() == c.kind)))
            {
                return None;
            }
            let (hp, max) = e.hp();
            let (x, y) = e.pos();
            let team = e.team();
            let me_at = (x as f64, y as f64);
            let me_hp = if max > 0 { hp as f64 / max as f64 } else { 1.0 };
            let my_stack = stack_name(id);
            let (mut foes, mut towers) = (Vec::new(), Vec::new());
            for i in 0..sim.entity_count() {
                let Some(u) = sim.entity_at(i) else { continue };
                if !u.is_alive() || u.team() == team {
                    continue;
                }
                let (ux, uy) = u.pos();
                let pt = (ux as f64, uy as f64);
                if u.is_tower() {
                    towers.push(pt);
                } else if u.is_champion() && u.is_targetable() && sim.is_visible(team, u.id()) {
                    let (uhp, umax) = u.hp();
                    let stacks = count_buff(&sim, u.id(), &my_stack);
                    foes.push(Foe {
                        id: u.id(),
                        at: pt,
                        r: u.radius() as f64,
                        hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                        stacks,
                    });
                }
            }
            let t = proc_two_stack(me_at, e.radius() as f64, me_hp, &foes, &towers, cur)?;
            (t, head(&sim, id), logged(&sim, "combo"))
        };
        let input = InputV1::action(InputKindV1::Attack, InputTargetV1::target(tid));
        if !ctx.is_valid_input(&input) {
            return None;
        }
        if let Some(k) = do_log {
            wlog(format!("{line} AKSHAN COMBO #{k}: finish 3-hit Dirty Fighting proc on #{tid}"));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::super::next_hit;
    use super::*;

    #[test]
    fn swing_prefers_clean_side_away_from_minion_blockers() {
        let me = (400_000.0, 400_000.0);
        let target = (450_000.0, 400_000.0);
        let blockers = [(415_000.0, 385_000.0), (425_000.0, 380_000.0)];
        let (a_clean, a0_clean, dir_clean) = swing_plan_best(Map::Native, me, target, &blockers);
        assert!(dist(swing_at_on(Map::Native, a_clean, a0_clean, dir_clean, SWING_T), target) < 60_000.0);
    }

    #[test]
    fn counts_real_caster_scoped_stack_names_and_ignores_other_casters() {
        let me_id = 11;
        let other_id = 22;
        // 模拟真实 hit() 连续两次写入 stack_name(caster)
        let mut f1_buffs = Vec::<String>::new();
        for _ in 0..2 {
            let had = f1_buffs.iter().filter(|n| *n == &stack_name(me_id)).count();
            let (_, keep) = next_hit(had);
            f1_buffs.retain(|n| n != &stack_name(me_id));
            for _ in 0..keep {
                f1_buffs.push(stack_name(me_id));
            }
        }
        // 另一名阿克尚给 #2 挂了 2 层，且给 #1 也混入 1 层不带 caster 后缀的干扰项
        let f2_buffs = [stack_name(other_id), stack_name(other_id)];
        let f1_refs: Vec<&str> = f1_buffs.iter().map(String::as_str).collect();
        let f2_refs: Vec<&str> = f2_buffs.iter().map(String::as_str).collect();

        let s1 = stacks_for_caster(me_id, &f1_refs);
        let s2 = stacks_for_caster(me_id, &f2_refs);
        assert_eq!((s1, s2), (2, 0), "only our caster's stacks count");

        let f1 = Foe { id: 1, at: (145_000.0, 100_000.0), r: 3_000.0, hp: 0.7, stacks: s1 };
        let f2 = Foe { id: 2, at: (130_000.0, 100_000.0), r: 3_000.0, hp: 0.4, stacks: s2 };
        // 基础 AI 转火 #2 -> 必须纠偏回 #1 补出第三枪
        assert_eq!(proc_two_stack((100_000.0, 100_000.0), 3_000.0, 0.8, &[f1, f2], &[], Some(2)), Some(1));
        assert_eq!(proc_two_stack((100_000.0, 100_000.0), 3_000.0, 0.8, &[f1, f2], &[], Some(1)), None);
    }
}
