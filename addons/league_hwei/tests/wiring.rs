//! Wiring test: league_hwei exports its passive, 5 native effects, and combo AI cleanly via tfm2_mod_entry_stable.
use std::collections::HashMap;
use std::mem::{size_of, zeroed};

use mod_api_stable::*;

#[path = "../../league_shaco_backstab/src/summon_mock.rs"]
mod mock;

use mock::{champion, MPlayer, World};

unsafe extern "C" fn host_log(_: u32, _: *const u8, _: usize) {}

#[test]
fn hwei_exports_passive_effects_and_combo_ai_end_to_end() {
    let log = std::env::temp_dir().join(format!("league_hwei_wiring_{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log);
    std::env::set_var("LEAGUE_HWEI_LOG", &log);
    unsafe {
        let mut host: HostApiV1 = zeroed();
        host.size = size_of::<HostApiV1>();
        host.host_abi_level = ABI_LEVEL;
        host.log = Some(host_log);
        let ex = &*league_hwei::tfm2_mod_entry_stable(&host);

        let passives = std::slice::from_raw_parts(ex.native_passives_ptr, ex.native_passives_len);
        assert_eq!(passives.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["league_hwei:visionary"]);

        let regs = std::slice::from_raw_parts(ex.native_effects_ptr, ex.native_effects_len);
        let fx: HashMap<&str, &NativeEffectRegV1> = regs.iter().map(|e| (e.name.as_str(), e)).collect();
        let mut names: Vec<&str> = fx.keys().copied().collect();
        names.sort();
        assert_eq!(
            names,
            [
                "league_hwei:combo_mark",
                "league_hwei:pulse",
                "league_hwei:qq_hp",
                "league_hwei:r_attach",
                "league_hwei:sign",
            ]
        );

        let ais = std::slice::from_raw_parts(ex.player_ai_ptr, ex.player_ai_len);
        assert_eq!(ais.len(), 1);
        assert_eq!(((*ais[0].vtable).id.unwrap())(ais[0].userdata).as_str(), "league_hwei:combo");

        // End-to-end HweiAi combo check: fires real Skill slot when ready & visible, skips on CD or invisible
        let proto = &passives[0].passive;
        let passive = PassiveRegV1 { userdata: ((*proto.vtable).clone.unwrap())(proto.userdata), vtable: proto.vtable };
        let mut w = World::default();
        w.cd_on = true;
        let hw_u = champion("league_hwei", 0, 100_000.0, 100_000.0);
        let foe = champion("league_jhin", 1, 150_000.0, 100_000.0);
        w.units = vec![hw_u, foe];
        w.players = vec![
            MPlayer { team: 0, champion: 0, ..Default::default() },
            MPlayer { team: 1, champion: 1, ..Default::default() },
        ];
        w.cds = vec![(0, [0, 0, 0, 0])];

        w.ctx(|ctx| ((*passive.vtable).on_spawn.unwrap())(passive.userdata, ctx, 0, 0));
        let mark_fx = fx["league_hwei:combo_mark"].effect;
        let tgt = InputTargetV1::target(1);
        w.ctx(|ctx| ((*mark_fx.vtable).apply.unwrap())(mark_fx.userdata, ctx, 0, 0, &tgt));

        let pick = w.think(&ais[0], 0, None);
        assert!(pick.is_some_and(|i| i.kind == InputKindV1::Skill.code() && i.target.target_id == 1));

        w.cds = vec![(0, [0, 300, 0, 0])];
        assert!(w.think(&ais[0], 0, None).is_none(), "must not fire when real Q slot is on cooldown");

        w.cds = vec![(0, [0, 0, 0, 0])];
        w.units[1].invisible = 500;
        assert!(w.think(&ais[0], 0, None).is_none(), "must not fire on invisible target");
    }
}
