//! 0.2.3（用户 2026-11-29：「千珏的印记是永远只会锁定一个人吗 现在？ 好奇怪 而且很难叠出来」「还有开大时老是不站在圈内」）的
//! 端到端测试：走真实的导出入口，在共用的测试小世界（league_shaco_backstab/src/summon_mock.rs，假宿主）里跑千珏的被动和两个
//! AI 钩子：
//! - 狼灵：2:53 起挑野怪（0 层、4 层、8 层各一种局面）；她打中过、6 秒内它倒下 → 一层印记；6 秒外倒下 → 落空；180 秒没倒 →
//!   作罢；打掉或作罢后 45 秒再挑；
//! - 羊灵：挑离她最近的英雄；作罢的那个下一轮不挑；生效后她参与击杀 → 一层印记；
//! - 法阵：R 放出、20 tick 后落在她脚下，240 tick 里走路、追击、Q 被留在圈里，之后不再管。
//!
//! 假宿主只检查附加包自己这一边：游戏的 AI 收到命令会不会照着走、野怪会不会真被她清掉，要在游戏里看日志（`WOLF …`、`R STAY`）。

use std::mem::{size_of, zeroed};

use league_kindred::hunt::{ARM_T, HUNTED, MARK, PICK_EVERY, WOLF_FIRST, WOLF_HIT_T, WOLF_REST, WOLF_T};
use league_kindred::{KEEP_R, R_AT, R_RADIUS, R_T};
use mod_api_stable::*;

#[path = "../../league_shaco_backstab/src/summon_mock.rs"]
mod mock;

use mock::{champion, unit, MPlayer, MUnit, World};

unsafe extern "C" fn host_log(_: u32, _: *const u8, _: usize) {}

/// 副本里被动的参数（`passive.params`，照原样交给 configure）。
fn params() -> String {
    let data = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/override/league_kindred.data_champion"))
        .expect("the copy");
    let at = data.find("\"passive_ref\"").expect("the copy's passive");
    let from = at + data[at..].find("\"params\"").expect("its params");
    let open = from + data[from..].find('{').unwrap();
    let close = open + data[open..].find('}').unwrap();
    data[open..=close].to_string()
}

struct Kindred {
    passive: PassiveRegV1,
    ult: PlayerAiRegV1,
    circle: PlayerAiRegV1,
}

impl Kindred {
    unsafe fn tick(&self, w: &mut World) {
        w.ctx(|ctx| ((*self.passive.vtable).on_update.unwrap())(self.passive.userdata, ctx, 0, 0, 0));
        w.step();
    }

    unsafe fn ticks(&self, w: &mut World, n: usize) {
        for _ in 0..n {
            self.tick(w);
        }
    }

    /// 她的普攻打中 `target`。
    unsafe fn hit(&self, w: &mut World, target: usize) {
        let mut dmg = 100usize;
        w.ctx(|ctx| ((*self.passive.vtable).on_attack.unwrap())(self.passive.userdata, ctx, 0, 0, target, &mut dmg));
    }
}

unsafe fn exports() -> Kindred {
    let mut host: HostApiV1 = zeroed();
    host.size = size_of::<HostApiV1>();
    host.host_abi_level = ABI_LEVEL;
    host.log = Some(host_log);
    let ex = &*league_kindred::tfm2_mod_entry_stable(&host);
    let passives = std::slice::from_raw_parts(ex.native_passives_ptr, ex.native_passives_len);
    assert_eq!(passives.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["league_kindred:hunt"]);
    let proto = &passives[0].passive;
    let passive = PassiveRegV1 { userdata: ((*proto.vtable).clone.unwrap())(proto.userdata), vtable: proto.vtable };
    let p = params();
    ((*proto.vtable).configure.expect("configure"))(passive.userdata, p.as_ptr(), p.len());
    let ais = std::slice::from_raw_parts(ex.player_ai_ptr, ex.player_ai_len);
    let id = |a: &PlayerAiRegV1| ((*a.vtable).id.unwrap())(a.userdata).as_str().to_string();
    assert_eq!(ais.iter().map(id).collect::<Vec<_>>(), ["league_kindred:ult", "league_kindred:circle"]);
    let fresh = |a: &PlayerAiRegV1| PlayerAiRegV1 { userdata: ((*a.vtable).clone.unwrap())(a.userdata), vtable: a.vtable };
    let (ult, circle) = (fresh(&ais[0]), fresh(&ais[1]));
    assert_eq!(((*ult.vtable).priority.unwrap())(ult.userdata), 100);
    assert_eq!(((*circle.vtable).priority.unwrap())(circle.userdata), 105, "after league_ult_press (100)");
    Kindred { passive, ult, circle }
}

/// 千珏 #0（蓝方，打野）在 (200000, 200000)，敌方英雄 #1 在远处；野怪：营地 A（#2 1600 和它旁边的小怪 #3 400）、营地 B
/// （#4 900）、营地 C（#5 1200）、小龙 #6（5000）、虚空潮虫 #7（狼灵不数它：日志里是 5 只野怪）。
fn jungle_world() -> World {
    let mut w = World { kills_on: true, lanes: vec![1, 2], ..World::default() };
    let beast = |name: &str, kind, x: f64, y: f64, hp| unit(name, kind, 2, x, y, hp);
    w.units = vec![champion("league_kindred", 0, 200_000.0, 200_000.0), champion("league_ahri", 1, 800_000.0, 800_000.0),
                   beast("jungle_red", EntityKindV1::Jungle, 300_000.0, 300_000.0, 1600),
                   beast("jungle_red_small", EntityKindV1::Jungle, 310_000.0, 300_000.0, 400),
                   beast("jungle_wolf", EntityKindV1::Jungle, 600_000.0, 200_000.0, 900),
                   beast("jungle_krug", EntityKindV1::Jungle, 200_000.0, 600_000.0, 1200),
                   beast("serpen", EntityKindV1::Serpen, 500_000.0, 500_000.0, 5000),
                   beast("rift_voidgrub_L", EntityKindV1::Epic, 520_000.0, 520_000.0, 3000)];
    w.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }, MPlayer { team: 1, champion: 1, ..Default::default() }];
    w
}

/// 狼灵正在狩猎的野怪（头顶挂着她这一边的完整印记；羊灵狩猎生效的英雄头顶也是这个，不算）。
fn prey(w: &World) -> Vec<usize> {
    (0..w.units.len()).filter(|&k| w.units[k].kind != EntityKindV1::Champion && w.has(k, HUNTED[0])).collect()
}

fn marks(w: &World) -> usize {
    w.units[0].buffs.iter().filter(|b| b.0.name() == MARK).count()
}

fn kill(u: &mut MUnit, tick: usize) {
    u.hp = 0;
    u.died = Some(tick);
}

fn test_log() -> (std::sync::MutexGuard<'static, ()>, std::path::PathBuf) {
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let log = std::env::temp_dir().join(format!("league_kindred_hunts_{}.log", std::process::id()));
    std::env::set_var("LEAGUE_KINDRED_LOG", &log);
    (guard, log)
}

/// 到 2:53 狼灵才挑，挑的是一个营地里最大的那只；她打过、6 秒内它倒下：一层印记，45 秒后再挑，倒下的那只不在里面。
#[test]
fn wolf_marks_a_camp_at_2_53_and_her_takedown_gives_a_mark() {
    let (_serial, log) = test_log();
    unsafe {
        let k = exports();
        let mut w = jungle_world();
        w.tick = WOLF_FIRST - 2;
        k.ticks(&mut w, 2);
        assert!(prey(&w).is_empty(), "nothing before 2:53");
        k.tick(&mut w);
        let p = prey(&w);
        assert_eq!(p.len(), 1, "one monster marked at 2:53");
        assert!([2, 4, 5].contains(&p[0]), "the biggest of a camp, no drake, no small one: #{}", p[0]);
        // her hit, then it falls 5 s later (an ally's last hit is fine)
        k.hit(&mut w, p[0]);
        k.ticks(&mut w, WOLF_HIT_T - 60);
        let fell = w.tick;
        kill(&mut w.units[p[0]], fell);
        k.tick(&mut w);
        assert_eq!(marks(&w), 1, "a mark for the wolf's prey");
        assert!(w.has(0, "league_kindred_p_has") && w.has(0, "league_kindred_p_stack"));
        assert_eq!(w.heard("league_kindred_p"), 1);
        assert!(prey(&w).is_empty());
        // 45 s of rest, then the next one - never the fallen one
        k.ticks(&mut w, WOLF_REST - 2);
        assert!(prey(&w).is_empty(), "the wolf rests 45 s");
        k.ticks(&mut w, 2);
        let next = prey(&w);
        assert_eq!(next.len(), 1, "the next hunt after the rest");
        assert_ne!(next[0], p[0]);
        assert!([2, 4, 5].contains(&next[0]), "one mark: still the camps' biggest, #{}", next[0]);
    }
    let text = std::fs::read_to_string(&log).expect("log written");
    for what in ["WOLF PICK", "(0 marks, 3 in the pool of 5 monsters)", "WOLF DONE on", "a mark (1 wolf hunts this match)"] {
        assert!(text.contains(what), "missing {what:?} in the log:\n{text}");
    }
}

/// 她 6 秒前打的、之后才倒下：落空；180 秒没倒：作罢。两种都歇 45 秒再挑。
#[test]
fn wolf_loses_a_late_takedown_and_lets_a_long_one_go() {
    let (_serial, log) = test_log();
    unsafe {
        let k = exports();
        let mut w = jungle_world();
        w.tick = WOLF_FIRST;
        k.tick(&mut w);
        let p = prey(&w)[0];
        k.hit(&mut w, p);
        k.ticks(&mut w, WOLF_HIT_T + 10);
        let t = w.tick;
        kill(&mut w.units[p], t);
        k.tick(&mut w);
        assert_eq!(marks(&w), 0, "her hit was more than 6 s before it fell");
        assert!(prey(&w).is_empty());
        k.ticks(&mut w, WOLF_REST);
        let q = prey(&w);
        assert_eq!(q.len(), 1);
        // nobody kills this one: 180 s later the hunt lapses, its mark comes off, 45 s later another
        k.ticks(&mut w, WOLF_T - 1);
        assert_eq!(prey(&w), q, "still hunted just before 180 s");
        k.tick(&mut w);
        assert!(prey(&w).is_empty(), "lapsed at 180 s");
        k.ticks(&mut w, WOLF_REST);
        assert_eq!(prey(&w).len(), 1);
        assert_eq!(marks(&w), 0);
    }
    let text = std::fs::read_to_string(&log).expect("log written");
    for what in ["WOLF LOST on", "it fell without her hit in the last 6 s", "WOLF LAPSED on", "(alive after 180 s)"] {
        assert!(text.contains(what), "missing {what:?} in the log:\n{text}");
    }
}

/// 4 层起只挑最大生命排在上半的营地；8 层起只挑小龙、大龙一类，虚空潮虫不算。
#[test]
fn wolf_hunts_bigger_ones_as_her_marks_grow() {
    let (_serial, log) = test_log();
    unsafe {
        for (n, pool, line) in [(4usize, vec![2usize, 5], "(4 marks, 2 in the pool of 5 monsters)"),
                                (8, vec![6], "(8 marks, 1 in the pool of 5 monsters)")] {
            let k = exports();
            let mut w = jungle_world();
            for _ in 0..n {
                w.units[0].buffs.push((BuffV1::named(MARK), usize::MAX));
            }
            w.tick = WOLF_FIRST - 1;
            k.ticks(&mut w, 2);
            let p = prey(&w);
            assert_eq!(p.len(), 1, "{n} marks");
            assert!(pool.contains(&p[0]), "{n} marks: #{} not in {pool:?}", p[0]);
            assert_eq!(marks(&w), n, "the marks she had stay");
            // the next exports() starts a new log (the add-on rotates it at registration)
            let text = std::fs::read_to_string(&log).expect("log written");
            assert!(text.contains(line), "missing {line:?} in the log:
{text}");
        }
        // 8 marks and no epic up: nothing, it looks again a second later
        let k = exports();
        let mut w = jungle_world();
        for _ in 0..8 {
            w.units[0].buffs.push((BuffV1::named(MARK), usize::MAX));
        }
        let t = w.tick;
        kill(&mut w.units[6], t);
        w.tick = WOLF_FIRST;
        k.ticks(&mut w, 30);
        assert!(prey(&w).is_empty(), "the voidgrub is not the wolf's");
    }
}

/// 羊灵挑离她最近的；75 秒没拿下作罢，下一轮不连着挑他；生效后她参与击杀：一层印记。
#[test]
fn lamb_names_the_nearest_and_not_the_lapsed_one_again() {
    let (_serial, log) = test_log();
    unsafe {
        let k = exports();
        let mut w = World { kills_on: true, lanes: vec![1, 0, 2, 3], ..World::default() };
        // Kindred #0; Ahri #1 30000 off, Zed #2 90000 off, Jinx #3 (the lowest max health) 200000 off
        w.units = vec![champion("league_kindred", 0, 200_000.0, 200_000.0), champion("league_ahri", 1, 230_000.0, 200_000.0),
                       champion("league_zed", 1, 290_000.0, 200_000.0), champion("league_jinx", 1, 400_000.0, 200_000.0)];
        w.units[3].max = 800;
        w.units[3].hp = 800;
        w.players = (0..4).map(|c| MPlayer { team: (c > 0) as usize, champion: c, ..Default::default() }).collect();
        k.tick(&mut w);
        assert!(w.has(1, "league_kindred_hunt_wait_b"), "the nearest one named (not the squishiest, Jinx)");
        assert!(!w.has(3, "league_kindred_hunt_wait_b"));
        k.ticks(&mut w, ARM_T + 2);
        assert!(w.has(1, HUNTED[0]), "armed after 8 s");
        // not taken down in 75 s: lapsed, and the next round skips Ahri though she is still the nearest
        k.ticks(&mut w, PICK_EVERY - ARM_T - 2);
        assert!(!w.has(1, HUNTED[0]), "Ahri's hunt lapsed");
        assert!(w.has(2, "league_kindred_hunt_wait_b"), "Zed, the next nearest");
        // Zed armed, then killed by her: a mark
        k.ticks(&mut w, ARM_T + 2);
        assert!(w.has(2, HUNTED[0]));
        let t = w.tick;
        kill(&mut w.units[2], t);
        w.kills.push(KillLogV1 { tick: t, killer_team: 0, killer_position: 1, killed_position: 2, assist_count: 0,
                                 assist_positions: [0; 4] });
        k.ticks(&mut w, 2);
        assert_eq!(marks(&w), 1, "her takedown on the hunted one");
    }
    let text = std::fs::read_to_string(&log).expect("log written");
    for what in ["HUNT PICK league_ahri#1", "30000 from her", "HUNT LAPSED on league_ahri#1", "HUNT PICK league_zed#2",
                 "HUNT DONE on"] {
        assert!(text.contains(what), "missing {what:?} in the log:\n{text}");
    }
}

/// R 放出 20 tick 后法阵落在她脚下，240 tick 里她被留在圈里；圈没了就不再管。
#[test]
fn she_stays_in_her_circle_while_it_stands() {
    let (_serial, log) = test_log();
    unsafe {
        let k = exports();
        let mut w = World { player_cd_on: true, ..World::default() };
        // Kindred #0 at (300000, 300000), Ahri #1 40000 east (in her reach), Zed #2 far east
        w.units = vec![champion("league_kindred", 0, 300_000.0, 300_000.0), champion("league_ahri", 1, 340_000.0, 300_000.0),
                       champion("league_zed", 1, 500_000.0, 300_000.0)];
        w.players = (0..3).map(|c| MPlayer { team: (c > 0) as usize, champion: c, ..Default::default() }).collect();
        w.cds = vec![(0, [0, 0, 0, 0])];
        let far_walk = Some(InputV1::move_to(600_000, 300_000));
        let edge = Some(InputV1::move_to((300_000.0 + KEEP_R) as u64, 300_000));
        let chase = |t: usize| Some(InputV1::action(InputKindV1::Attack, InputTargetV1::target(t)));
        let q = |t: usize| Some(InputV1::action(InputKindV1::Skill, InputTargetV1::target(t)));
        assert_eq!(w.think(&k.circle, 0, far_walk), None, "no circle: the AI's own walk");
        // R goes out: its cooldown starts
        w.cds[0].1[3] = 7200;
        w.step();
        assert_eq!(w.think(&k.circle, 0, far_walk), None, "the cast seen");
        for _ in 0..R_AT {
            w.step();
            assert_eq!(w.think(&k.circle, 0, None), None, "before the circle comes down");
        }
        w.step();
        // the circle is down at her feet: a walk away stops at its edge, a chase she cannot shoot from it becomes
        // an attack on Ahri in her reach, Q from the middle is fine
        assert_eq!(w.think(&k.circle, 0, far_walk), edge, "walk stopped at the edge");
        assert_eq!(w.think(&k.circle, 0, chase(2)), chase(1), "Zed out of reach from the circle: shoot Ahri");
        assert_eq!(w.think(&k.circle, 0, chase(1)), None, "Ahri is in reach: the AI's attack stands");
        assert_eq!(w.think(&k.circle, 0, q(1)), None, "Q from the middle stays inside");
        // near the edge Q would leap her out: an attack instead
        w.units[0].x = 330_000.0;
        assert_eq!(w.think(&k.circle, 0, q(1)), chase(1));
        // knocked out of it: back in
        w.units[0].x = 300_000.0 + R_RADIUS + 10_000.0;
        assert_eq!(w.think(&k.circle, 0, None), edge, "back into the circle");
        // E and a recall are hers
        assert_eq!(w.think(&k.circle, 0, Some(InputV1::action(InputKindV1::Skill2, InputTargetV1::target(1)))), None);
        assert_eq!(w.think(&k.circle, 0, Some(InputV1::return_home())), None);
        // R_T ticks after it came down it is gone: the AI walks where it likes
        w.units[0].x = 300_000.0;
        for _ in 0..R_T - 1 {
            w.step();
        }
        assert_eq!(w.think(&k.circle, 0, far_walk), edge, "the last tick of the circle");
        w.step();
        assert_eq!(w.think(&k.circle, 0, far_walk), None, "the circle is gone");
        // the ult hook is untouched by it: nobody about to die, the AI's own R is held
        w.cds[0].1[3] = 0;
        w.units[0].level = 9;
        let _ = w.think(&k.ult, 0, None);
    }
    let text = std::fs::read_to_string(&log).expect("log written");
    assert!(text.contains("R STAY: kept in her circle - Move((340000, 300000))"), "{text}");
    assert!(text.contains("R STAY: kept in her circle - Attack(1)"), "{text}");
}
