//! 地上的东西走过去捡（2026-11-29，用户：「洛克不会自动捡神器 佐伊不会去捡召唤师技能」）。
//!
//! 洛克的法器、佐伊的碎片都只是附加包自己记下的一个点加一张画面，游戏的 AI 不知道地上有东西，从不往那边走，只在正好路过
//! 时捡到（11-29 的日志：洛克掉了 52 个法器只捡到 25 个；法器只躺 5 秒，要走到 9000 以内）。做法：
//!
//! - 被动把每个还躺着的点挂成英雄身上的一个 buff，名字里带坐标（[`spot_tag`]，和卡尔萨斯记倒下的地方一样；每份模拟各挂
//!   各的，不用全局变量），每 tick 按手上的点同步（[`sync_tags`]：死了引擎清掉的、捡了的、过期的都对得上）；
//! - 这个英雄的 AI 钩子读回来（[`spots_on`]），[`go_pick`] 说该不该去、去哪个，就下令走过去。

use mod_api_stable::*;

/// 走不走过去：`near` 以内不在放技能就去（绕两步）；`far` 以内要身边 `fight` 内没有敌方英雄、生命不低于 `low_hp`（0–1）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub near: f64,
    pub far: f64,
    pub fight: f64,
    pub low_hp: f64,
}

/// 挂在英雄身上的「这里有一个」：`prefix` 加坐标。
pub fn spot_tag(prefix: &str, at: (u64, u64)) -> String {
    format!("{prefix}{},{}", at.0, at.1)
}

/// 从 buff 名读回坐标（不是这个前缀就 None）。
pub fn parse_spot(prefix: &str, name: &str) -> Option<(u64, u64)> {
    let (x, y) = name.strip_prefix(prefix)?.split_once(',')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

/// 英雄 `id` 身上挂着的点。
pub fn spots_on(e: &StableEntity<'_, '_>, prefix: &str) -> Vec<(u64, u64)> {
    (0..e.buff_count()).filter_map(|i| e.buff_at(i)).filter_map(|b| parse_spot(prefix, b.name())).collect()
}

/// 让英雄 `id` 身上的点和 `want` 一样：少了的挂上（永久，没有数值），多了的去掉。`want` 和身上都没有时什么都不扫——
/// 调用的一方记着上一 tick 有没有（返回值：这一 tick 挂着几个）。
pub fn sync_tags(sim: &mut StableSim<'_>, id: usize, prefix: &str, want: &[(u64, u64)]) -> usize {
    let have = sim.get_entity(id).map_or_else(Vec::new, |e| spots_on(&e, prefix));
    for at in have.iter().filter(|h| !want.contains(h)) {
        sim.entity_remove_buff(id, &spot_tag(prefix, *at));
    }
    for at in want.iter().filter(|w| !have.contains(w)) {
        sim.add_buff(id, &BuffV1::named(&spot_tag(prefix, *at)));
    }
    want.len()
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// 该不该去捡、去哪个（最近的那个）。`me` 他站的地方，`hp` 生命比例（0–1），`spots` 地上的点，`foes` 看得见的敌方英雄，
/// `base` 游戏 AI 这一 tick 的命令。回城（`Return`）、放技能（`Skill` / `Skill2` / `Ult`）不插手；`near` 以内照样去（普攻、
/// 走路都让一让）；`far` 以内要 `fight` 内没有敌方英雄、生命不低于 `low_hp`。
pub fn go_pick(me: (f64, f64), hp: f64, spots: &[(u64, u64)], foes: &[(f64, f64)], base: Option<InputV1>, r: &Reach)
               -> Option<(u64, u64)> {
    if let Some(b) = base {
        if b.kind != InputKindV1::Move.code() && b.kind != InputKindV1::Attack.code() {
            return None;
        }
    }
    let (spot, d) = spots.iter().map(|s| (*s, dist(me, (s.0 as f64, s.1 as f64))))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    if d <= r.near {
        return Some(spot);
    }
    let calm = foes.iter().all(|f| dist(me, *f) > r.fight);
    (d <= r.far && calm && hp >= r.low_hp).then_some(spot)
}

/// 回城中（league_ult_press 的 `still_recalling`）：这一 tick 的命令是回城就开始，别的命令就结束，没有命令照旧。
pub fn still_recalling(was: bool, base: Option<InputV1>) -> bool {
    match base {
        Some(b) => b.kind == InputKindV1::Return.code(),
        None => was,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: Reach = Reach { near: 40_000.0, far: 150_000.0, fight: 50_000.0, low_hp: 0.25 };

    fn order(kind: InputKindV1) -> Option<InputV1> {
        Some(InputV1::action(kind, InputTargetV1::target(7)))
    }

    #[test]
    fn the_tag_carries_the_spot() {
        let t = spot_tag("league_locke_art:", (123, 456));
        assert_eq!(t, "league_locke_art:123,456");
        assert_eq!(parse_spot("league_locke_art:", &t), Some((123, 456)));
        assert_eq!(parse_spot("league_zoe_shard:", &t), None, "another hero's");
        assert_eq!(parse_spot("league_locke_art:", "league_locke_art:12"), None);
    }

    #[test]
    fn near_she_goes_even_mid_fight_far_only_when_calm() {
        let me = (0.0, 0.0);
        let near = [(30_000, 0)];
        let far = [(120_000, 0)];
        let foe = [(20_000.0, 0.0)];
        assert_eq!(go_pick(me, 0.9, &near, &foe, order(InputKindV1::Attack), &R), Some((30_000, 0)), "a short detour");
        assert_eq!(go_pick(me, 0.9, &far, &foe, order(InputKindV1::Attack), &R), None, "an enemy champion next to him");
        assert_eq!(go_pick(me, 0.9, &far, &[], None, &R), Some((120_000, 0)), "nobody around");
        assert_eq!(go_pick(me, 0.2, &far, &[], None, &R), None, "too low to walk off");
        assert_eq!(go_pick(me, 0.9, &[(200_000, 0)], &[], None, &R), None, "too far");
        assert_eq!(go_pick(me, 0.9, &[(120_000, 0), (35_000, 0)], &foe, None, &R), Some((35_000, 0)), "the nearest one");
        assert_eq!(go_pick(me, 0.9, &[], &[], None, &R), None);
    }

    #[test]
    fn recalls_and_casts_are_left_alone() {
        let near = [(10_000, 0)];
        for k in [InputKindV1::Return, InputKindV1::Skill, InputKindV1::Skill2, InputKindV1::Ult] {
            assert_eq!(go_pick((0.0, 0.0), 1.0, &near, &[], order(k), &R), None, "{k:?}");
        }
        assert_eq!(go_pick((0.0, 0.0), 1.0, &near, &[], Some(InputV1::move_to(5, 5)), &R), Some((10_000, 0)));
        assert!(still_recalling(false, Some(InputV1::return_home())));
        assert!(still_recalling(true, None), "no order: still going home");
        assert!(!still_recalling(true, Some(InputV1::move_to(1, 1))));
    }
}
