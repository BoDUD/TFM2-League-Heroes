//! 0.1.6（用户 2026-11-29：「洛克不会自动捡神器」）的端到端测试：走真实的导出入口，在共用的测试小世界
//! （league_shaco_backstab/src/summon_mock.rs，假宿主）里跑洛克的被动和捡法器的 AI 钩子：大招标记的人低于处决线 → 处决、
//! 法器掉在他倒下的地方 → 洛克身上挂上法器的标记 → 钩子在近处、远处安静、身边有敌人、残血、太远、回城、放技能时给不给走路的
//! 命令 → 走到 `pick_r` 以内捡起来（封印 +1、大招剩下的冷却少一半）、标记去掉；没人捡的到时间消失、标记也去掉；走不近的放弃。
//! 假宿主只检查附加包自己这一边：游戏的 AI 收到走路的命令会不会真的走过去，要在游戏里看日志（`GO PICK`、`PICKUP`）。

use std::mem::{size_of, zeroed};

use game_places::pickup::STUCK_T;
use league_locke::{ART_TAG, PICK_FAR, PICK_FIGHT, PICK_LOW_HP, PICK_NEAR};
use mod_api_stable::*;

#[path = "../../league_shaco_backstab/src/summon_mock.rs"]
mod mock;

use mock::{champion, MPlayer, World};

unsafe extern "C" fn host_log(_: u32, _: *const u8, _: usize) {}

/// 副本里被动的参数（`passive.params`，照原样交给 configure）。
fn params() -> String {
    let data = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/override/league_locke.data_champion"))
        .expect("the copy");
    let at = data.find("\"passive_ref\"").expect("the copy's passive");
    let from = at + data[at..].find("\"params\"").expect("its params");
    let open = from + data[from..].find('{').unwrap();
    let close = open + data[open..].find('}').unwrap();
    data[open..=close].to_string()
}

struct Locke {
    passive: PassiveRegV1,
    ai: PlayerAiRegV1,
}

impl Locke {
    unsafe fn update(&self, w: &mut World) {
        w.ctx(|ctx| ((*self.passive.vtable).on_update.unwrap())(self.passive.userdata, ctx, 0, 0, 0));
    }

    /// 被动跑一 tick，世界走一 tick。
    unsafe fn tick(&self, w: &mut World) {
        self.update(w);
        w.step();
    }

    /// 一份新的钩子（走了多久、放弃了哪些点都从头算）。
    unsafe fn fresh_ai(&self) -> PlayerAiRegV1 {
        PlayerAiRegV1 { userdata: ((*self.ai.vtable).clone.unwrap())(self.ai.userdata), vtable: self.ai.vtable }
    }
}

/// 洛克 #0（蓝方，大招冷却还剩 3000），盖伦 #1 在他东边 30000，阿狸 #2 在远处。
unsafe fn setup() -> (World, Locke) {
    let mut host: HostApiV1 = zeroed();
    host.size = size_of::<HostApiV1>();
    host.host_abi_level = ABI_LEVEL;
    host.log = Some(host_log);
    let ex = &*league_locke::tfm2_mod_entry_stable(&host);
    let passives = std::slice::from_raw_parts(ex.native_passives_ptr, ex.native_passives_len);
    assert_eq!(passives.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["league_locke:exorcist"]);
    let proto = &passives[0].passive;
    let passive = PassiveRegV1 { userdata: ((*proto.vtable).clone.unwrap())(proto.userdata), vtable: proto.vtable };
    let p = params();
    ((*proto.vtable).configure.expect("configure"))(passive.userdata, p.as_ptr(), p.len());
    let ais = std::slice::from_raw_parts(ex.player_ai_ptr, ex.player_ai_len);
    let ids: Vec<String> = ais.iter().map(|a| ((*a.vtable).id.unwrap())(a.userdata).as_str().to_string()).collect();
    assert_eq!(ids, ["league_locke:pickup"], "one AI hook: walking to the artifacts");
    let ai = ais[0];
    assert_eq!(((*ai.vtable).priority.unwrap())(ai.userdata), 110, "after league_ult_press (100)");

    let mut w = World { cd_on: true, ..World::default() };
    w.units = vec![champion("league_locke", 0, 400_000.0, 400_000.0), champion("league_garen", 1, 430_000.0, 400_000.0),
                   champion("league_ahri", 1, 900_000.0, 900_000.0)];
    w.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }, MPlayer { team: 1, champion: 1, ..Default::default() },
                     MPlayer { team: 1, champion: 2, ..Default::default() }];
    w.cds = vec![(0, [0, 0, 0, 3000])];
    let me = Locke { passive, ai };
    w.ctx(|ctx| ((*me.passive.vtable).on_spawn.unwrap())(me.passive.userdata, ctx, 0, 0));
    (w, me)
}

/// 大招标记 `id`、把他打到处决线下：下一 tick 处决，再下一 tick 法器掉在他那里。
unsafe fn execute(w: &mut World, me: &Locke, id: usize) -> (u64, u64) {
    w.units[id].buffs.push((BuffV1::timed("league_locke_r_mark", 240), 240));
    w.units[id].hp = 100;
    let at = (w.units[id].x as u64, w.units[id].y as u64);
    for _ in 0..2 {
        me.tick(w);
    }
    assert!(w.units[id].died.is_some(), "#{id} not executed");
    at
}

fn tag(at: (u64, u64)) -> String {
    format!("{ART_TAG}{},{}", at.0, at.1)
}

fn walk(at: (u64, u64)) -> Option<InputV1> {
    Some(InputV1::move_to(at.0, at.1))
}

fn press(kind: InputKindV1, target: usize) -> Option<InputV1> {
    Some(InputV1::action(kind, InputTargetV1::target(target)))
}

/// The add-on resolves its log path once per process: one test at a time, each reading its own lines.
fn test_log() -> (std::sync::MutexGuard<'static, ()>, std::path::PathBuf) {
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let log = std::env::temp_dir().join(format!("league_locke_pickup_{}.log", std::process::id()));
    std::env::set_var("LEAGUE_LOCKE_LOG", &log);
    (guard, log)
}

#[test]
fn he_walks_to_the_artifact_and_picks_it_up() {
    let (_serial, log) = test_log();
    unsafe {
        let (mut w, me) = setup();
        let art = execute(&mut w, &me, 1);
        assert_eq!(art, (430_000, 400_000));
        assert!(w.has(0, &tag(art)), "the artifact's mark on him");
        let ai = me.fresh_ai();

        // 30000 away (inside PICK_NEAR): he goes, whatever the AI was doing but casting or going home
        assert!(30_000.0 < PICK_NEAR);
        assert_eq!(w.think(&ai, 0, None), walk(art), "standing");
        assert_eq!(w.think(&ai, 0, Some(InputV1::move_to(100, 100))), walk(art), "walking elsewhere");
        assert_eq!(w.think(&ai, 0, press(InputKindV1::Attack, 2)), walk(art), "attacking: a short detour");
        for k in [InputKindV1::Skill, InputKindV1::Skill2, InputKindV1::Ult] {
            assert_eq!(w.think(&ai, 0, press(k, 2)), None, "casting {k:?}: left alone");
        }
        assert_eq!(w.think(&ai, 0, Some(InputV1::return_home())), None, "recalling");
        assert_eq!(w.think(&ai, 0, None), None, "still recalling (no order)");
        assert_eq!(w.think(&ai, 0, Some(InputV1::move_to(100, 100))), walk(art), "the recall is over");

        // the engine walks him over: within pick_r (9000) the passive picks it up
        w.units[0].x = 425_000.0;
        me.tick(&mut w);
        assert!(!w.has(0, &tag(art)), "the mark stays after the pick-up");
        assert_eq!(w.cds[0].1[3], 1500, "the ult's remaining 3000 cut by half");
        assert_eq!(w.viewed("league_locke_r_seal"), 1);
        assert!(w.has(0, "league_locke_sl_1"), "one seal on the panel");
        assert_eq!(w.think(&ai, 0, None), None, "nothing on the ground: the AI's own orders");
    }
    let text = std::fs::read_to_string(&log).expect("log written");
    for what in ["SEALED, the artifact left there", "GO PICK: walking to the artifact at (430000, 400000) (1 on the ground) #1",
                 "PICKUP: 1 seals, the ult's cooldown 3000 -> 1500"] {
        assert!(text.contains(what), "missing {what:?} in the log:\n{text}");
    }
}

#[test]
fn far_only_when_calm_and_healthy() {
    let (_serial, _log) = test_log();
    unsafe {
        let (mut w, me) = setup();
        let art = execute(&mut w, &me, 1);
        let ai = me.fresh_ai();
        // 120000 away, nobody near him, full health: he goes
        w.units[0].x = 310_000.0;
        assert!(120_000.0 > PICK_NEAR && 120_000.0 < PICK_FAR);
        assert_eq!(w.think(&ai, 0, None), walk(art));
        // an enemy champion within PICK_FIGHT of him: the fight comes first
        w.units[2].x = 310_000.0 + PICK_FIGHT - 5_000.0;
        w.units[2].y = 400_000.0;
        assert_eq!(w.think(&ai, 0, None), None, "an enemy next to him");
        w.units[2].x = 900_000.0;
        w.units[2].y = 900_000.0;
        // low health
        w.units[0].hp = 1000 * (PICK_LOW_HP - 5) / 100;
        assert_eq!(w.think(&ai, 0, None), None, "too low to walk off");
        w.units[0].hp = 1000;
        // too far
        w.units[0].x = 430_000.0 - PICK_FAR - 10_000.0;
        assert_eq!(w.think(&ai, 0, None), None, "too far");
        // dead: nothing
        w.units[0].x = 310_000.0;
        w.units[0].hp = 0;
        assert_eq!(w.think(&ai, 0, None), None, "dead");
    }
}

#[test]
fn an_artifact_left_lying_goes_and_its_mark_with_it() {
    let (_serial, _log) = test_log();
    unsafe {
        let (mut w, me) = setup();
        let art = execute(&mut w, &me, 2);
        assert!(w.has(0, &tag(art)));
        // nobody picks it up: r_drop (300) ticks later it is gone, the mark too
        for _ in 0..300 {
            me.tick(&mut w);
        }
        assert!(!w.has(0, &tag(art)), "the mark outlived the artifact");
        assert!(w.units[0].buffs.iter().all(|b| !b.0.name().starts_with(ART_TAG)));
        assert_eq!(w.viewed("league_locke_r_seal"), 0, "never picked up");
        // two at once: both marks, one taken up leaves the other
        let a = execute(&mut w, &me, 1);
        w.units[2].died = None;
        w.units[2].hp = 1000;
        w.units[2].x = 380_000.0;
        w.units[2].y = 400_000.0;
        let b = execute(&mut w, &me, 2);
        assert!(w.has(0, &tag(a)) && w.has(0, &tag(b)));
        let ai = me.fresh_ai();
        assert_eq!(w.think(&ai, 0, None), walk(b), "the nearer one first (20000 against 30000)");
        w.units[0].x = 385_000.0;
        me.tick(&mut w);
        assert!(w.has(0, &tag(a)) && !w.has(0, &tag(b)));
        assert_eq!(w.think(&ai, 0, None), walk(a), "then the other");
    }
}

#[test]
fn one_he_does_not_get_closer_to_is_given_up() {
    let (_serial, log) = test_log();
    unsafe {
        let (mut w, me) = setup();
        let art = execute(&mut w, &me, 1);
        let ai = me.fresh_ai();
        // the engine never walks him (a wall, somebody in the way): STUCK_T ticks later he lets it be
        let mut walked = 0;
        for _ in 0..STUCK_T + 5 {
            if w.think(&ai, 0, None) == walk(art) {
                walked += 1;
            }
            me.tick(&mut w);
        }
        assert_eq!(walked, STUCK_T, "walked for STUCK_T ticks, then gave up");
        assert_eq!(w.think(&ai, 0, None), None, "given up for good");
        assert!(w.has(0, &tag(art)), "it still lies there");
    }
    let text = std::fs::read_to_string(&log).expect("log written");
    assert!(text.contains("GO PICK given up: the artifact at (430000, 400000) stays 30000 away"), "{text}");
}
