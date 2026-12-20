//! Wiring test: league_hwei exports its passive, 6 native effects, and combo AI cleanly via tfm2_mod_entry_stable.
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
                "league_hwei:q_pick",
                "league_hwei:qq_hp",
                "league_hwei:r_attach",
                "league_hwei:sign",
            ]
        );

        let ais = std::slice::from_raw_parts(ex.player_ai_ptr, ex.player_ai_len);
        assert_eq!(ais.len(), 1);
        assert_eq!(((*ais[0].vtable).id.unwrap())(ais[0].userdata).as_str(), "league_hwei:combo");
        assert!(!ex.match_hook.vtable.is_null(), "Relay match hook must be exported for dead-caster recovery");

        // End-to-end HweiAi combo + QPickFx check with TWO enemies:
        // A (#1) marked by R (not CC'd), B (#2) stunned by ally -> AI emits Skill(Target(1))
        // and QPickFx selects direct QQ (league_hwei_q_dq) on A rather than QW on B!
        let proto = &passives[0].passive;
        let passive = PassiveRegV1 { userdata: ((*proto.vtable).clone.unwrap())(proto.userdata), vtable: proto.vtable };
        let mut w = World::default();
        w.cd_on = true;
        let hw_u = champion("league_hwei", 0, 100_000.0, 100_000.0);
        let foe_a = champion("league_jhin", 1, 150_000.0, 100_000.0);
        let mut foe_b = champion("league_lux", 1, 130_000.0, 100_000.0);
        foe_b.ccs.push((CcV1::stun(60), 60));
        w.units = vec![hw_u, foe_a, foe_b];
        w.players = vec![
            MPlayer { team: 0, champion: 0, ..Default::default() },
            MPlayer { team: 1, champion: 1, ..Default::default() },
            MPlayer { team: 1, champion: 2, ..Default::default() },
        ];
        w.cds = vec![(0, [0, 0, 0, 0])];

        w.ctx(|ctx| ((*passive.vtable).on_spawn.unwrap())(passive.userdata, ctx, 0, 0));
        let mark_fx = fx["league_hwei:combo_mark"].effect;
        let q_pick_fx = fx["league_hwei:q_pick"].effect;
        let tgt = InputTargetV1::target(1);
        w.ctx(|ctx| ((*mark_fx.vtable).apply.unwrap())(mark_fx.userdata, ctx, 0, 0, &tgt));

        let pick = w.think(&ais[0], 0, None).expect("AI must issue combo Q on A");
        assert_eq!(pick.kind, InputKindV1::Skill.code());
        assert_eq!(pick.target.target_id, 1);

        // Execute QPickFx with the AI's chosen target -> routes directly to QQ on A (no RandomTarget re-pick to B!)
        w.ctx(|ctx| ((*q_pick_fx.vtable).apply.unwrap())(q_pick_fx.userdata, ctx, 0, 0, &pick.target));
        assert!(w.has(0, "league_hwei_q_dq"), "un-CC'd A must fire direct QQ on A");
        assert!(!w.has(0, "league_hwei_q_dw"), "must not switch to QW for stunned B");

        // Verify override data_champion actually resolves q_dw -> QW bolt and q_dq -> QQ projectile directly without RandomTarget
        let override_json = include_str!("../override/league_hwei.data_champion");
        assert!(override_json.contains("\"effect_ref\": \"league_hwei:q_pick\""));
        let dw_idx = override_json.find("\"buff_name\": \"league_hwei_q_dw\"").expect("q_dw switch");
        let dq_idx = override_json[dw_idx..].find("\"buff_name\": \"league_hwei_q_dq\"").expect("q_dq switch") + dw_idx;
        let picks_idx = override_json[dq_idx..].find("\"name\": \"league_hwei_q_go\"").expect("picks fallback") + dq_idx;
        assert!(!override_json[dw_idx..dq_idx].contains("\"casting_target\": \"Enemy"), "direct QW must hit action target directly");
        assert!(override_json[dw_idx..dq_idx].contains("league_hwei_q_w_hit"), "direct QW resolves Severing Bolt");
        assert!(!override_json[dq_idx..picks_idx].contains("\"casting_target\": \"Enemy"), "direct QQ must hit action target directly");
        assert!(override_json[dq_idx..picks_idx].contains("league_hwei_q_q_ball"), "direct QQ fires Devastating Fire");

        // Re-mark A and verify CD & invisibility guards still work
        w.ctx(|ctx| ((*mark_fx.vtable).apply.unwrap())(mark_fx.userdata, ctx, 0, 0, &tgt));
        w.cds = vec![(0, [0, 300, 0, 0])];
        assert!(w.think(&ais[0], 0, None).is_none(), "must not fire when real Q slot is on cooldown");

        w.cds = vec![(0, [0, 0, 0, 0])];
        w.units[1].invisible = 500;
        assert!(w.think(&ais[0], 0, None).is_none(), "must not fire on invisible target");
    }
}
