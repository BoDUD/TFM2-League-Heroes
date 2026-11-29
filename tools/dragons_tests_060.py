"""英雄联盟大小龙 0.6.0 第五步：模拟比赛（mock）加三个接口（击退、普攻间隔、等级），tests.rs 加峡谷照英雄联盟、小龙打法、云端脱战
的整局测试。一次性脚本，每处替换核对次数。
    python -I -X utf8 tools/dragons_tests_060.py
"""
import pathlib
import sys

SRC = pathlib.Path(__file__).resolve().parents[1] / "addons" / "league_dragons" / "src"


def edit(rel, pairs):
    path = SRC / rel
    text = path.read_text(encoding="utf-8")
    for old, new, n in pairs:
        found = text.count(old)
        if found != n:
            sys.exit(f"{rel}: {old[:80]!r} found {found}, want {n}")
        text = text.replace(old, new)
    path.write_text(text, encoding="utf-8")
    print(f"{rel}: {len(pairs)} 处")


edit("mock.rs", [
    ('''    pub hits: Vec<Hit>,
    pub heals: Vec<(usize, usize)>,
    pub shields: Vec<(usize, usize, usize)>,
}''', '''    pub hits: Vec<Hit>,
    pub heals: Vec<(usize, usize)>,
    pub shields: Vec<(usize, usize, usize)>,
    /// Knock-backs through the engine: (caster, target, speed, ticks). Nothing moves.
    pub pushes: Vec<(usize, usize, usize, usize)>,
    /// Every unit's ticks between auto-attacks (0: the host predates the slot).
    pub attack_interval: usize,
}''', 1),
    ('''unsafe extern "C" fn radius(_s: *const c_void, _h: EntityHandleV1) -> usize {
    8_000
}''', '''unsafe extern "C" fn radius(_s: *const c_void, _h: EntityHandleV1) -> usize {
    8_000
}
unsafe extern "C" fn knockback(s: *mut c_void, caster: usize, h: EntityHandleV1, speed: usize, ticks: usize) -> bool {
    let Some(target) = h.id() else { return false };
    w(s).pushes.push((caster, target, speed, ticks));
    true
}
unsafe extern "C" fn attack_interval(s: *const c_void, _h: EntityHandleV1) -> usize {
    w(s).attack_interval
}
unsafe extern "C" fn level(_s: *const c_void, _h: EntityHandleV1) -> usize {
    1
}''', 1),
    ('''    vt.entity_radius = Some(radius);
''', '''    vt.entity_radius = Some(radius);
    vt.entity_knockback = Some(knockback);
    vt.entity_attack_interval = Some(attack_interval);
    vt.entity_level = Some(level);
''', 1),
])

TESTS = r'''

// ===================== 0.6.0：召唤师峡谷照英雄联盟、小龙的打法 =====================

/// 一局在 Rin 的召唤师峡谷上：塔和水晶放到原版地图外面。
fn on_the_rift(w: &mut World) {
    for u in 0..4 {
        w.units[u].at = (1_100_000 + 20_000 * u as u64, 1_100_000);
    }
}

/// 第一条元素亚龙是 `e` 的种子。
fn seed_first(e: Element, from: u64) -> u64 {
    (from..).find(|s| rules::order(*s)[0] == e).expect("a seed")
}

/// Rin 的召唤师峡谷上（用户 11-29：「按推荐都做」）：每层是英雄联盟的数，远古龙之力 150 秒、点燃三下每下 25（20:00 以前）、
/// 低于 20% 后 0.5 秒才斩，纳什男爵之手 180 秒、+12 攻击力 +20 法强（20:00 以前拿下），小兵受到的伤害 -50%。
#[test]
fn the_rift_runs_on_the_leagues_numbers() {
    log_to_temp();
    let seed = seed_for(Element::Infernal, 9_000);
    let o = rules::order(seed);
    let mut w = World::new(seed, SimOriginKindV1::ServerPresim, CAST);
    on_the_rift(&mut w);
    start(&mut w);
    tick(&mut w);
    assert!(state(&w, |s| s.rift()), "the towers stand past the game's own map");
    // blue's jungle takes four drakes: o[0], o[1], then the rift's twice - the soul
    for _ in 0..4 {
        let s = spawn_serpen(&mut w);
        w.secure(s, 1);
        tick(&mut w);
    }
    for (e, n) in [(o[0], 1), (o[1], 1), (o[2], 2)] {
        let b = w.has(0, &rules::drake_name(e)).expect("the stack");
        assert!(rules::same_stats(&b, &rules::drake_buff(&rules::LEAGUE, e, n)), "{e:?} x{n}: {}", rules::stats_text(&b));
    }
    let inf = w.has(0, &rules::drake_name(Element::Infernal)).expect("infernal");
    assert_eq!(inf.attack_mult, 6, "3% a stack on the Rift");
    assert!(events(&w).contains(&Ev::Soul { team: 0, element: Element::Infernal }));

    // ---- the Elder Dragon: red's jungle takes it - 150 s
    let s = spawn_serpen(&mut w);
    w.secure(s, 6);
    tick(&mut w);
    let taken = w.tick - 1;
    assert_eq!(record(&w, 0).elder.map(|h| h.until), Some(taken + 150 * 60));
    // blue's mid at 80%: three ticks of 25 true damage, 0.25 s, 1.25 s and 2.25 s after the hit
    place(&mut w, 6, (20_000, 100_000));
    place(&mut w, 2, (30_000, 120_000));
    tick(&mut w);
    w.hit(6, 2, 200);
    tick(&mut w);
    let mid = ent(&w, 2);
    let hit_at = w.tick - 1;
    advance(&mut w, 140);
    let burns: Vec<_> = w.hits_on(mid).into_iter().filter(|h| h.4 == AttackTypeV1::Dot.code()).collect();
    assert_eq!(burns.len(), 3, "{burns:?}");
    assert!(burns.iter().all(|h| h.2 == 25 && h.3 == DamageTypeV1::Fixed.code()), "{burns:?}");
    let _ = hit_at;
    assert!(w.units[mid].alive);
    // blue's top at 15%: executed half a second later, not at once
    place(&mut w, 0, (25_000, 100_000));
    tick(&mut w);
    w.champ_mut(0).hp = 150;
    w.hit(6, 0, 10);
    tick(&mut w);
    let top = ent(&w, 0);
    let skill = |w: &World| w.hits_on(top).into_iter().filter(|h| h.4 == AttackTypeV1::Skill.code()).count();
    assert_eq!(skill(&w), 0, "not at once on the Rift");
    assert!(w.units[top].alive);
    advance(&mut w, 31);
    assert_eq!(skill(&w), 1, "half a second later: executed");
    assert!(!w.units[top].alive);
    assert!(events(&w).contains(&Ev::Execute { team: 1, lane: 1, victim_lane: 0 }));

    // ---- Baron Nashor before 20:00: +12 attack damage, +20 ability power, 180 s
    let e = spawn_epic(&mut w);
    w.secure(e, 3);
    tick(&mut w);
    let baron_at = w.tick - 1;
    let b = w.has(3, rules::BARON).expect("Hand of Baron");
    assert_eq!((b.attack, b.magic_power, b.attack_mult, b.magic_power_mult), (12, 20, 0, 0));
    assert_eq!(record(&w, 0).baron.map(|h| h.until), Some(baron_at + 180 * 60));
    let at3 = w.champ(3).at;
    let near = w.spawn(Unit::new(EntityKindV1::Minion, 0, (at3.0 + 50_000, at3.1), "melee_minion", 400));
    let t = (w.tick / rules::BOOST_EVERY + 1) * rules::BOOST_EVERY + 1;
    run_to(&mut w, t);
    let boost = w.units[near].buffs.iter().find(|b| b.name() == rules::MINION_BOOST).copied().expect("boosted");
    assert_eq!(boost.damaged_reduce, 50, "50% before 20:00");
}

/// 小龙的打法（两张地图都有）：开打时起飞推开身边的人，龙息照它追着的人的生命换，海克斯科技亚龙第 4 下连锁闪电减速，
/// 远古积怨按身边的人和屠龙者层数减伤；炼金科技亚龙越残血攻速越快。
#[test]
fn the_drakes_fight_like_the_leagues() {
    log_to_temp();
    let seed = seed_first(Element::Hextech, 3_000);
    let mut w = World::new(seed, SimOriginKindV1::ServerPresim, CAST);
    w.attack_interval = 60;
    start(&mut w);
    tick(&mut w);
    let s = spawn_serpen(&mut w);
    assert!(w.names(s).contains(&rules::marker(Element::Hextech)));
    let (x, y) = mock::SERPEN_AT;
    // blue's top 20000 from it, blue's jungle and mid 30000 from the top
    place(&mut w, 0, (x + 20_000, y));
    place(&mut w, 1, (x + 50_000, y));
    place(&mut w, 2, (x + 20_000, y + 30_000));
    advance(&mut w, rules::FIGHT_EVERY * 2);
    assert!(w.pushes.is_empty(), "at full health: no fight yet");
    // the fight starts: everyone within 55000 is pushed, the nearest the furthest
    w.units[s].hp = 4_000;
    advance(&mut w, rules::FIGHT_EVERY + 1);
    let pushed: Vec<(usize, usize)> = w.pushes.iter().filter(|p| p.0 == s).map(|p| (p.1, p.2 * p.3)).collect();
    assert_eq!(pushed.len(), 3, "{pushed:?}");
    let by = |p: usize| pushed.iter().find(|q| q.0 == ent(&w, p)).map(|q| q.1).expect("pushed");
    assert!(by(0) > by(2) && by(2) > by(1), "{pushed:?}");
    assert!(w.pushes.iter().all(|p| p.3 == rules::FLIGHT_T));
    // Dragon Breath: the nearest (blue's top) at full health -> 5% of his max health, 30% armor penetration
    let breath = |w: &World| w.units[s].buffs.iter().find(|b| b.name() == rules::BREATH).copied();
    let b = breath(&w).expect("Dragon Breath");
    assert_eq!((b.base_attack_enemy_max_hp_damage, b.defence_penetration), (5, 30));
    w.champ_mut(0).hp = 500;
    advance(&mut w, rules::FIGHT_EVERY);
    assert_eq!(breath(&w).map(|b| b.base_attack_enemy_max_hp_damage), Some(3), "5% of his current health");
    // the 4th attack (one every 60 ticks): lightning on the two nearest him, a 40% slow fading over 2 s on all three
    let chained = |w: &World| w.hits.iter().filter(|h| h.0 == s).count();
    assert_eq!(chained(&w), 0);
    advance(&mut w, 4 * 60);
    assert_eq!(chained(&w), 2, "{:?}", w.hits);
    for p in [1, 2] {
        let h = w.hits_on(ent(&w, p)).into_iter().find(|h| h.0 == s).expect("chained");
        assert_eq!((h.2, h.3), (100, DamageTypeV1::Ad.code()), "its attack damage");
    }
    for p in [0, 1, 2] {
        let slow: i32 = w.champ(p).buffs.iter().filter(|b| b.name().starts_with(rules::HEXDRAKE_SLOW_NAME))
            .map(|b| b.move_speed_mult).sum();
        assert_eq!(slow, -40, "player {p}");
    }
    assert!(w.champ(3).buffs.iter().all(|b| !b.name().starts_with(rules::HEXDRAKE_SLOW_NAME)), "far away");
    state(&w, |st| assert_eq!((st.flights, st.chains), (1, 1)));
    // no grudge while blue has no drake
    assert!(w.units[s].buffs.iter().all(|b| b.name() != rules::GRUDGE));
    // blue takes it: the next drake takes 15% less from blue, and by heads when red joins (3 blue, 1 red: 45 / 4)
    w.secure(s, 1);
    tick(&mut w);
    let s2 = spawn_serpen(&mut w);
    advance(&mut w, rules::FIGHT_EVERY + 1);
    let grudge = |w: &World| w.units[s2].buffs.iter().find(|b| b.name() == rules::GRUDGE).map(|b| b.damaged_reduce);
    assert_eq!(grudge(&w), Some(15));
    place(&mut w, 5, (x + 10_000, y + 10_000));
    advance(&mut w, rules::FIGHT_EVERY);
    assert_eq!(grudge(&w), Some(11));
    assert_eq!(w.units[s2].buffs.iter().filter(|b| b.name() == rules::GRUDGE).count(), 1, "replaced, not stacked");

    // the Chemtech Drake at half health: +100% attack speed
    let seed = seed_first(Element::Chemtech, 3_000);
    let mut w = World::new(seed, SimOriginKindV1::ServerPresim, CAST);
    w.attack_interval = 60;
    start(&mut w);
    tick(&mut w);
    let c = spawn_serpen(&mut w);
    place(&mut w, 0, (x + 20_000, y));
    w.units[c].hp = 2_500;
    advance(&mut w, rules::FIGHT_EVERY + 1);
    let a = w.units[c].buffs.iter().find(|b| b.name() == rules::CHEMDRAKE_AS).map(|b| b.attack_speed_mult);
    assert_eq!(a, Some(100));
    let b = w.units[c].buffs.iter().find(|b| b.name() == rules::BREATH).map(|b| b.base_attack_enemy_max_hp_damage);
    assert_eq!(b, Some(4), "the Chemtech Drake's breath is 4%");
}

/// 峡谷上的云端亚龙照英雄联盟只在脱战时加移速：5 秒没打人、没挨打挂上，挨打就拿掉。
#[test]
fn the_rifts_cloud_drake_is_out_of_combat_speed() {
    log_to_temp();
    let seed = seed_first(Element::Cloud, 5_000);
    let mut w = World::new(seed, SimOriginKindV1::ServerPresim, CAST);
    on_the_rift(&mut w);
    start(&mut w);
    tick(&mut w);
    let s = spawn_serpen(&mut w);
    w.secure(s, 1);
    tick(&mut w);
    let stack = w.has(0, &rules::drake_name(Element::Cloud)).expect("the stack");
    assert_eq!(stack.move_speed_mult, 0, "the speed is not on the stack on the Rift");
    advance(&mut w, rules::CALM_T + 2 * rules::CALM_CHECK);
    for p in 0..5 {
        assert_eq!(w.has(p, rules::CLOUD_CALM).map(|b| b.move_speed_mult), Some(5), "player {p}");
    }
    assert!(w.has(5, rules::CLOUD_CALM).is_none(), "red has no Cloud Drake");
    // blue's top is hit: in combat, the speed is gone; the others keep it
    w.hit(5, 0, 50);
    advance(&mut w, rules::CALM_CHECK + 1);
    assert!(w.has(0, rules::CLOUD_CALM).is_none());
    assert!(w.has(1, rules::CLOUD_CALM).is_some());
    // five quiet seconds later it is back
    advance(&mut w, rules::CALM_T + rules::CALM_CHECK);
    assert_eq!(w.has(0, rules::CLOUD_CALM).map(|b| b.move_speed_mult), Some(5));
}
'''

path = SRC / "tests.rs"
text = path.read_text(encoding="utf-8")
assert "the_rift_runs_on_the_leagues_numbers" not in text
path.write_text(text.rstrip("\n") + "\n" + TESTS, encoding="utf-8")
print("tests.rs: 3 个测试")
