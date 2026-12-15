//! 0.8.3（用户 2026-11-29：「佐伊不会去捡召唤师技能」）的端到端测试：走真实的导出入口，在共用的测试小世界
//! （league_shaco_backstab/src/summon_mock.rs，假宿主）里跑佐伊的被动和捡碎片的 AI 钩子：敌方英雄放大招 → 他站的地方掉一块碎片、
//! 佐伊身上挂上碎片的标记 → 钩子走过去（近的照样去，远的要身边没有敌方英雄）→ 走到 `s_r` 以内捡起：召唤师技能、飞弹、加速照旧，
//! 标记清掉；碎片到时间消失，标记也去掉。假宿主只检查附加包自己这一边：游戏的 AI 收到走路的命令会不会真的走过去，要在游戏里
//! 看日志（`GO PICK`、`PICK`）。

use std::mem::{size_of, zeroed};

use league_zoe::{PICK_FIGHT, PICK_NEAR, SHARD_TAG};
use mod_api_stable::*;

#[path = "../../league_shaco_backstab/src/summon_mock.rs"]
mod mock;

use mock::{champion, MPlayer, World};

unsafe extern "C" fn host_log(_: u32, _: *const u8, _: usize) {}

/// 副本里被动的参数（`passive.params`，照原样交给 configure）。
fn params() -> String {
    let data = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/override/league_zoe.data_champion"))
        .expect("the copy");
    let at = data.find("\"passive_ref\"").expect("the copy's passive");
    let from = at + data[at..].find("\"params\"").expect("its params");
    let open = from + data[from..].find('{').unwrap();
    let close = open + data[open..].find('}').unwrap();
    data[open..=close].to_string()
}

struct Zoe {
    passive: PassiveRegV1,
    ai: PlayerAiRegV1,
}

impl Zoe {
    unsafe fn tick(&self, w: &mut World) {
        w.ctx(|ctx| ((*self.passive.vtable).on_update.unwrap())(self.passive.userdata, ctx, 0, 0, 0));
        w.step();
    }
}

/// 佐伊 #0（蓝方），盖伦 #1 在她东边 60000，阿狸 #2 在远处；盖伦的大招冷却由 `cds` 定（0 = 好了）。
unsafe fn setup() -> (World, Zoe) {
    let mut host: HostApiV1 = zeroed();
    host.size = size_of::<HostApiV1>();
    host.host_abi_level = ABI_LEVEL;
    host.log = Some(host_log);
    let ex = &*league_zoe::tfm2_mod_entry_stable(&host);
    let passives = std::slice::from_raw_parts(ex.native_passives_ptr, ex.native_passives_len);
    assert_eq!(passives.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["league_zoe:sparkles"]);
    let proto = &passives[0].passive;
    let passive = PassiveRegV1 { userdata: ((*proto.vtable).clone.unwrap())(proto.userdata), vtable: proto.vtable };
    let p = params();
    ((*proto.vtable).configure.expect("configure"))(passive.userdata, p.as_ptr(), p.len());
    let ais = std::slice::from_raw_parts(ex.player_ai_ptr, ex.player_ai_len);
    let ids: Vec<String> = ais.iter().map(|a| ((*a.vtable).id.unwrap())(a.userdata).as_str().to_string()).collect();
    assert_eq!(ids, ["league_zoe:shard", "league_zoe:combo"], "shard pickup and sleep-star combo hooks");
    let ai = PlayerAiRegV1 { userdata: ((*ais[0].vtable).clone.unwrap())(ais[0].userdata), vtable: ais[0].vtable };
    assert_eq!(((*ai.vtable).priority.unwrap())(ai.userdata), 110, "after league_ult_press (100)");

    let mut w = World { cd_on: true, heal_on: true, shots_on: true, ..World::default() };
    w.units = vec![champion("league_zoe", 0, 400_000.0, 400_000.0), champion("league_garen", 1, 460_000.0, 400_000.0),
                   champion("league_ahri", 1, 900_000.0, 900_000.0)];
    w.units[1].hp = 3000;
    w.units[1].max = 3000;
    w.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }, MPlayer { team: 1, champion: 1, ..Default::default() },
                     MPlayer { team: 1, champion: 2, ..Default::default() }];
    w.cds = vec![(0, [0, 0, 0, 0]), (1, [0, 0, 0, 0]), (2, [0, 0, 0, 0])];
    let me = Zoe { passive, ai };
    w.ctx(|ctx| ((*me.passive.vtable).on_spawn.unwrap())(me.passive.userdata, ctx, 0, 0));
    (w, me)
}

/// 盖伦放大招（冷却从 0 跳到 3000）：碎片掉在他站的地方。
unsafe fn garen_ults(w: &mut World, me: &Zoe) -> (u64, u64) {
    me.tick(w);
    w.cds[1].1[3] = 3000;
    me.tick(w);
    (w.units[1].x as u64, w.units[1].y as u64)
}

fn tag(at: (u64, u64)) -> String {
    format!("{SHARD_TAG}{},{}", at.0, at.1)
}

fn walk(at: (u64, u64)) -> Option<InputV1> {
    Some(InputV1::move_to(at.0, at.1))
}

fn test_log() -> (std::sync::MutexGuard<'static, ()>, std::path::PathBuf) {
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let log = std::env::temp_dir().join(format!("league_zoe_shard_{}.log", std::process::id()));
    std::env::set_var("LEAGUE_ZOE_LOG", &log);
    (guard, log)
}

#[test]
fn she_walks_to_the_shard_and_picks_it_up() {
    let (_serial, log) = test_log();
    unsafe {
        let (mut w, me) = setup();
        let shard = garen_ults(&mut w, &me);
        assert_eq!(shard, (460_000, 400_000));
        assert!(w.has(0, &tag(shard)), "the shard's mark on her");
        assert!(w.viewed("league_zoe_w_shard") >= 1, "the shard's picture");

        // 60000 away with Garen standing on it (inside PICK_FIGHT of her): the fight comes first
        assert!(60_000.0 > PICK_NEAR && 60_000.0 > PICK_FIGHT);
        w.units[1].x = 445_000.0;
        assert!(45_000.0 < PICK_FIGHT);
        assert_eq!(w.think(&me.ai, 0, None), None, "Garen 45000 from her, by the shard");
        // Garen walks off: she goes
        w.units[1].x = 600_000.0;
        assert_eq!(w.think(&me.ai, 0, None), walk(shard));
        // within PICK_NEAR she goes even with him back next to her
        w.units[0].x = 435_000.0;
        w.units[1].x = 470_000.0;
        assert_eq!(w.think(&me.ai, 0, Some(InputV1::action(InputKindV1::Attack, InputTargetV1::target(1)))), walk(shard),
                   "25000 away: a short detour from the attack");
        assert_eq!(w.think(&me.ai, 0, Some(InputV1::action(InputKindV1::Skill, InputTargetV1::target(1)))), None,
                   "her Paddle Star is left alone");

        // the engine walks her over: within s_r (18000) she picks it up - the summoner spell, missiles and speed as before
        w.units[0].x = 450_000.0;
        let before = w.damage.len();
        me.tick(&mut w);
        assert!(!w.has(0, &tag(shard)), "the mark stays after the pick-up");
        assert!(w.has(0, "league_zoe_w_haste"), "Spell Thief's burst of speed");
        assert_eq!(w.think(&me.ai, 0, None), None, "nothing on the ground");
        for _ in 0..120 {
            me.tick(&mut w);
        }
        let missiles = w.damage[before..].iter().filter(|d| d.1 == 0 && d.2 == 1 && d.4 == DamageTypeV1::Ap.code()).count();
        assert!(missiles >= 1, "no missile reached Garen: {:?}", &w.damage[before..]);
    }
    let text = std::fs::read_to_string(&log).expect("log written");
    for what in ["SHARD #1: #1 cast his ult at (460000, 400000)", "GO PICK: walking to the shard at (460000, 400000) (1 on the ground) #1",
                 "PICK #1: shard at (460000, 400000) -> 3 missiles", "SUMMON #1:", "MISSILE hit #1"] {
        assert!(text.contains(what), "missing {what:?} in the log:\n{text}");
    }
}

#[test]
fn a_shard_left_lying_goes_and_its_mark_with_it() {
    let (_serial, _log) = test_log();
    unsafe {
        let (mut w, me) = setup();
        let shard = garen_ults(&mut w, &me);
        assert!(w.has(0, &tag(shard)));
        // s_t (1200) ticks later it is gone, the mark too
        for _ in 0..1200 {
            me.tick(&mut w);
        }
        assert!(!w.has(0, &tag(shard)), "the mark outlived the shard");
        assert!(w.units[0].buffs.iter().all(|b| !b.0.name().starts_with(SHARD_TAG)));
        assert_eq!(w.think(&me.ai, 0, None), None);
    }
}
