"""league_dash_cut：认他自己挂的强制位移冲刺（push_rules::FORCE_DASH），被控还在冲时只停那一下（stop_force_dash）。
    python -I -X utf8 tools/dash_cut_fm.py
"""
import pathlib
import sys

p = pathlib.Path(__file__).resolve().parents[1] / "addons" / "league_dash_cut" / "src" / "lib.rs"
t = p.read_text(encoding="utf-8")
BS = "\\"


def rep(old, new):
    global t
    c = t.count(old)
    if c != 1:
        sys.exit(f"{old[:70]!r}: {c}")
    t = t.replace(old, new)


rep("""    /// 挂着 [`push_rules::DASHING`]：我们代码在挪他。
    pub marked: bool,
}""", """    /// 挂着 [`push_rules::DASHING`]：我们代码在挪他。
    pub marked: bool,
    /// 挂着 [`push_rules::FORCE_DASH`]：他自己挂的强制位移冲刺，那个强制位移的速度。
    pub fm_speed: Option<u64>,
}""")
rep("""/// 他在不在冲刺（他自己的冲刺：不是被别人推、不是我们代码在挪、控制免疫的不算）。
pub fn dashing(look: &Look) -> bool {
    look.step.is_some_and(|s| push_rules::is_dash_step(s, look.walk))
        && look.cc & bit(CcKindV1::ForceMove) == 0
        && !look.marked
        && !look.immune
}""", """/// 他在不在冲刺（他自己的冲刺）：被强制位移的只有挂着 [`push_rules::FORCE_DASH`] 才是自己在冲（别的是被人推着走）；
/// 挂着 [`push_rules::DASHING`] 的是我们代码在挪，各包自己看控制停；控制免疫的不算。
pub fn dashing(look: &Look) -> bool {
    look.step.is_some_and(|s| push_rules::is_dash_step(s, look.walk))
        && (look.cc & bit(CcKindV1::ForceMove) == 0 || look.fm_speed.is_some())
        && !look.marked
        && !look.immune
}""")
rep("""        let look = Look { step, walk: e.stat().move_speed as f64, cc: cc_bits(&e), immune: immune(&e),
                          marked: push_rules::dashing_marked(&e) };""",
    """        let look = Look { step, walk: e.stat().move_speed as f64, cc: cc_bits(&e), immune: immune(&e),
                          marked: push_rules::dashing_marked(&e), fm_speed: push_rules::force_dash_speed(&e) };""")
rep("""        if act != Act::Nothing {
            acts.push((id, act, step.unwrap_or(0.0)));
        }""", """        if act != Act::Nothing {
            acts.push((id, act, step.unwrap_or(0.0), look.fm_speed));
        }""")
rep("""    let mut acts: Vec<(usize, Act, f64)> = Vec::new();""", """    let mut acts: Vec<(usize, Act, f64, Option<u64>)> = Vec::new();""")
rep("""    for (id, act, step) in acts {
        match act {
            Act::Watch(m) => watched_now.push((id, m)),
            Act::Cut(m) => {
                sim.apply_cc(id, &CcV1::of_kind(CcKindV1::Airborne, UP));""", """    for (id, act, step, fm_speed) in acts {
        match act {
            Act::Watch(m) => watched_now.push((id, m)),
            Act::Cut(m) => {
                // 他自己挂的强制位移冲刺：只停那一下（别的控制原样补回去）；引擎的冲刺：击飞 1 tick
                let how = match fm_speed {
                    Some(speed) => format!("his own forced move (speed {speed}) taken off, {} other crowd control kept",
                                           push_rules::stop_force_dash(sim, id, speed)),
                    None => {
                        sim.apply_cc(id, &CcV1::of_kind(CcKindV1::Airborne, UP));
                        format!("a {UP}-tick knock-up stops it")
                    }
                };""")
rep("""                    wlog(format!("{} CUT #{id} {}: {step:.0} in a tick under {} - the game kept the dash going, a {UP}-tick """ + BS + """
                                  knock-up stops it #{k}", head(sim), who(sim, id), kinds_text(m)));""",
    """                    wlog(format!("{} CUT #{id} {}: {step:.0} in a tick under {} - the game kept the dash going, {how} #{k}",
                                 head(sim), who(sim, id), kinds_text(m)));""")
rep("""        Look { step: Some(3_000.0), walk: 1_000.0, cc: mask(cc), immune: false, marked: false }""",
    """        Look { step: Some(3_000.0), walk: 1_000.0, cc: mask(cc), immune: false, marked: false, fm_speed: None }""")
rep("""    #[test]
    fn a_dash_just_cut_is_not_cut_again() {""", """    #[test]
    fn our_own_forced_dashes_are_cut_others_pushes_are_not() {
        let stun = bit(CcKindV1::Stun);
        // 卡蜜尔 E 这种：他自己挂的强制位移 + 标记，被眩晕还在冲：停
        let own = Look { fm_speed: Some(3_200), ..dash(&[CcKindV1::Stun, CcKindV1::ForceMove]) };
        assert_eq!(decide(&own, None, None, 100), Act::Watch(stun));
        assert_eq!(decide(&own, Some(stun), None, 101), Act::Cut(stun));
        // 辛德拉 E 这种：被别人推（强制位移，没标记）、还被眩晕：不碰
        let pushed = dash(&[CcKindV1::Stun, CcKindV1::ForceMove]);
        assert_eq!(decide(&pushed, None, None, 100), Act::Nothing);
    }

    #[test]
    fn a_dash_just_cut_is_not_cut_again() {""")
# 文件头的说明：强制位移冲刺
rep("""//! 不管的：被别人击退、拉扯的（`ForceMove`，不是他自己在冲）；挂着 [`push_rules::DASHING`] 的（我们代码一 tick 一 tick""",
    """//! 我们代码给英雄自己挂强制位移的冲刺（卡蜜尔 E、库奇 W……）挂着 [`push_rules::FORCE_DASH`]：被控后引擎还推着他走，
//! 只停他自己那一下（[`push_rules::stop_force_dash`]，别的控制原样补回去）。
//!
//! 不管的：被别人击退、拉扯的（`ForceMove`，不是他自己在冲）；挂着 [`push_rules::DASHING`] 的（我们代码一 tick 一 tick""")
p.write_text(t, encoding="utf-8")
print("dash_cut: forced dashes")
