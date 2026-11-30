//! 推人、拉人的共用规则。
//!
//! **强制位移不吃韧性（2026-11-13 晚，量出来的）。** 当天下午按「引擎把每种控制的时长按目标的韧性缩短，强制位移也一样」
//! （`.claude/skills/tfm2-hero-mod/references/champion-data.md` 里读 0.5.1 game_core 的那句）把附加包的推、拉都按韧性放长了，
//! 合集还每 tick「补齐」没放长过的强制位移（#763）。装进游戏以后阿兹尔的日志（`league_azir.log` 的 `LANDED`，70 次带人）
//! 说明这是错的：没被打断的带人，实际走的路 / 计划的路 = 1 / (1 - 韧性)，一分不差——韧性 10 是 1.13，30 是 1.45，
//! 50 是 2.00，65 是 2.84，70 是 3.31：放长多少就多走多少，引擎（0.7.2，`apply_cc` 的 ForceMove）根本不按韧性缩短。
//! 所以放长和「补齐」都撤掉了：带韧性的人被推过头，数据里的击退、英雄自己的冲刺也被多推一截。剑魔 W、李青 W 防「被韧性
//! 截短」的补推在日志里一次也没触发过，是同一个事实。
//!
//! 这里留下的只是查状态的小工具：
//! - [`HELD`] / [`held`]：眩晕、定身、击飞、嘲讽、恐惧、魅惑。
//! - [`moving`]：还在强制位移。
//! - [`toughness`]：他身上所有效果的韧性加起来（只给日志用）。
//! - 冲刺（0.2.0）：[`is_dash_step`] 一 tick 走这么远算不算冲刺，[`DASHING`] 我们代码挪的冲刺挂的标记，[`dash_cut`]
//!   身上有没有打断冲刺的控制。
//!
//! 推人的附加包靠「到点就算到了」的（撞墙晕）先看他是不是真的到了（[`moving`] / 各包自己的落点）。

use mod_api_stable::*;

/// 按住一个单位的控制（硬控）。
pub const HELD: [CcKindV1; 6] =
    [CcKindV1::Bind, CcKindV1::Stun, CcKindV1::Airborne, CcKindV1::Taunt, CcKindV1::Fear, CcKindV1::Charm];

/// 他身上所有效果的韧性加起来（4+6 的装备、符文、技能的 buff）。只给日志用：强制位移不吃韧性。
pub fn toughness(u: &StableEntity<'_, '_>) -> usize {
    (0..u.buff_count()).filter_map(|i| u.buff_at(i)).map(|b| b.toughness).sum()
}

fn has_kind(u: &StableEntity<'_, '_>, kinds: &[CcKindV1]) -> bool {
    (0..u.cc_count()).any(|i| u.cc_at(i).is_some_and(|c| kinds.iter().any(|k| k.code() == c.kind)))
}

/// 被按住（[`HELD`]）。
pub fn held(u: &StableEntity<'_, '_>) -> bool {
    has_kind(u, &HELD)
}

/// 还在强制位移。
pub fn moving(u: &StableEntity<'_, '_>) -> bool {
    has_kind(u, &[CcKindV1::ForceMove])
}

/// `id` 还在强制位移（找不到他就不是）。
pub fn moving_id(sim: &StableSim<'_>, id: usize) -> bool {
    sim.get_entity(id).is_some_and(|u| moving(&u))
}

/// `id` 被按住（找不到他就不是）。
pub fn held_id(sim: &StableSim<'_>, id: usize) -> bool {
    sim.get_entity(id).is_some_and(|u| held(&u))
}

// ===================== 冲刺（2026-11-30） =====================
//
// 用户：「要让英雄主动去打断/阻挡彼此的技能会有多难？比如波比挡住卡莉丝塔的位移，或者辛德拉用 WE 连招打断向前突进的
// 雷克顿」→「先做一二层」：硬控打中正在冲刺的英雄，冲刺停下（英雄联盟的规矩，league_dash_cut）；我们代码一 tick 一 tick
// 挪的冲刺被控也停下，挪的时候挂 [`DASHING`]，挡冲刺的技能（波比的 W）认这个标记，不再只看一 tick 走多远。

/// 一 tick 走了这么远以上才可能是冲刺（后期走路一 tick 就有 1766-1995）。
pub const DASH_STEP: f64 = 2_200.0;
/// 还要超过他自己走路一 tick（移速，buff 算在内）的这么多倍才算冲刺（2026-11-08 波比的日志：2213-2599 的是跑得快的走路）。
pub const DASH_WALK: f64 = 1.3;
/// 一 tick 超过这么远是闪现、传送：打断不了。
pub const BLINK_MAX: f64 = 20_000.0;

/// 一 tick 走了 `step`、走路一 tick 是 `walk` 时算不算冲刺。大地图版（league_bigmap）的冲刺跟着快 1.3 倍，两道线一起乘，
/// 走路不乘（league_poppy 原来的判定，搬到这里大家一起用）。
pub fn is_dash_step(step: f64, walk: f64) -> bool {
    let f = mod_api_stable::rift_skill::factor();
    ((DASH_STEP * f).max(walk * DASH_WALK)..=BLINK_MAX * f).contains(&step)
}

/// 我们代码挪的冲刺挪的时候挂的标记（只有名字）：每挪一 tick 续上，停了 [`DASHING_T`] tick 后自己掉。
pub const DASHING: &str = "league_dashing";
pub const DASHING_T: usize = 3;

/// 给 `id` 挂上（续上）冲刺的标记。
pub fn mark_dashing(sim: &mut StableSim<'_>, id: usize) {
    let b = BuffV1::timed(DASHING, DASHING_T);
    if sim.entity_stack_buff(id, &b, 1, true) == 0 {
        sim.entity_remove_buff(id, DASHING);
        sim.add_buff(id, &b);
    }
}

/// 挂着冲刺的标记（我们代码在挪他）。
pub fn dashing_marked(u: &StableEntity<'_, '_>) -> bool {
    (0..u.buff_count()).filter_map(|i| u.buff_at(i)).any(|b| b.name() == DASHING)
}

/// 打断冲刺的控制。英雄联盟里眩晕、击飞、嘲讽、恐惧、魅惑会打断冲刺，定身不会（冲刺照走完）；被别人击退、拉扯
/// （`ForceMove`）不在这里：我们有的冲刺自己就是给自己挂一个强制位移（league_quinn），各包自己看。
pub const CUTS: [CcKindV1; 5] = [CcKindV1::Stun, CcKindV1::Airborne, CcKindV1::Taunt, CcKindV1::Fear, CcKindV1::Charm];

/// 身上有打断冲刺的控制（[`CUTS`]）：我们代码挪的冲刺看到就停。
pub fn dash_cut(u: &StableEntity<'_, '_>) -> bool {
    has_kind(u, &CUTS)
}

/// `id` 身上有打断冲刺的控制（找不到他就没有）。
pub fn dash_cut_id(sim: &StableSim<'_>, id: usize) -> bool {
    sim.get_entity(id).is_some_and(|u| dash_cut(&u))
}

/// 我们代码给英雄自己挂一个强制位移（`ForceMove`）让引擎推着走的冲刺（卡蜜尔的 E、库奇的 W、奇亚娜的 W……）：挂强制位移
/// 的同时挂这个标记，名字带那个强制位移的速度，冲多久挂多久。被推着走的人身上也是强制位移，只看控制分不出是他自己在冲还是
/// 被别人推：有这个标记才是自己在冲，league_dash_cut 才会在他被控时停下这一下（[`stop_force_dash`]）。
pub const FORCE_DASH: &str = "league_dashing_fm:";

/// 挂上强制位移冲刺的标记：`speed` 是挂的那个强制位移的速度，`ticks` 是它的 tick 数。
pub fn mark_force_dash(sim: &mut StableSim<'_>, id: usize, speed: u64, ticks: usize) {
    let name = format!("{FORCE_DASH}{speed}");
    sim.entity_remove_buff(id, &name);
    sim.add_buff(id, &BuffV1::timed(&name, ticks + 1));
}

/// 他身上强制位移冲刺的标记里的速度（没有：None）。
pub fn force_dash_speed(u: &StableEntity<'_, '_>) -> Option<u64> {
    (0..u.buff_count()).filter_map(|i| u.buff_at(i)).find_map(|b| b.name().strip_prefix(FORCE_DASH).and_then(|v| v.parse().ok()))
}

/// 停下 `id` 自己那一下强制位移冲刺（速度 `speed`）。游戏只能一次清掉身上全部的控制：清完把别的（眩晕、别人的击退、
/// 嘲讽的目标、恐惧魅惑的方向……）按剩下的 tick 原样补回去；他自己的强制位移和施法动作不补，标记拿掉。补回去的控制
/// 游戏会不会再按韧性缩短没量过：最多短一截，不会变长。返回补回去几个。
pub fn stop_force_dash(sim: &mut StableSim<'_>, id: usize, speed: u64) -> usize {
    let Some(u) = sim.get_entity(id) else { return 0 };
    let keep: Vec<CcV1> = (0..u.cc_count())
        .filter_map(|i| u.cc_at(i))
        .filter(|c| c.tick > 0)
        .filter(|c| c.kind != CcKindV1::Animation.code())
        .filter(|c| !(c.kind == CcKindV1::ForceMove.code() && c.speed == speed))
        .collect();
    sim.entity_clear_cc(id);
    for c in &keep {
        sim.apply_cc(id, c);
    }
    sim.entity_remove_buff(id, &format!("{FORCE_DASH}{speed}"));
    keep.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_is_the_hard_crowd_control() {
        let has = |k: CcKindV1| HELD.iter().any(|h| h.code() == k.code());
        for k in [CcKindV1::Bind, CcKindV1::Stun, CcKindV1::Airborne, CcKindV1::Taunt, CcKindV1::Fear, CcKindV1::Charm] {
            assert!(has(k));
        }
        for k in [CcKindV1::ForceMove, CcKindV1::BlockSkill, CcKindV1::BlockMoveSkill, CcKindV1::Animation] {
            assert!(!has(k));
        }
    }

    #[test]
    fn dashes_not_walks_nor_blinks() {
        // 小地图：2200 以上、又超过走路 1.3 倍才是冲刺；超过 20000 是闪现
        assert!(!is_dash_step(1_000.0, 1_000.0));
        assert!(!is_dash_step(2_000.0, 1_000.0), "Kalista's hop is 2000 a tick: only her marker tells");
        assert!(is_dash_step(2_500.0, 1_000.0));
        assert!(!is_dash_step(2_599.0, 2_000.0), "a fast walker");
        assert!(is_dash_step(2_700.0, 2_000.0));
        assert!(!is_dash_step(60_000.0, 1_000.0), "a blink");
        assert!(is_dash_step(20_000.0, 1_000.0));
    }

    #[test]
    fn what_cuts_a_dash() {
        let has = |k: CcKindV1| CUTS.iter().any(|h| h.code() == k.code());
        for k in [CcKindV1::Stun, CcKindV1::Airborne, CcKindV1::Taunt, CcKindV1::Fear, CcKindV1::Charm] {
            assert!(has(k), "{k:?}");
        }
        // 定身不打断冲刺（英雄联盟）；强制位移各包自己看；施法动作不是控制
        for k in [CcKindV1::Bind, CcKindV1::ForceMove, CcKindV1::BlockSkill, CcKindV1::BlockMoveSkill, CcKindV1::Animation] {
            assert!(!has(k), "{k:?}");
        }
    }
}
