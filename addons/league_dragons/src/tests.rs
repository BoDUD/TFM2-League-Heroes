//! The hook on small simulations of one's own (`mock.rs`): whole matches, twin presims run side by side, the souls, the
//! Elder Dragon's burn and execute, Baron Nashor, the Workshop mod, a lost state rebuilt from the nexus, the screen's feed.

use std::sync::Mutex;

use super::mock::{self, Unit, World};
use super::rules::{self, Element, Ev, Record};
use super::*;

/// Tests that touch the screen's feed (one per process) take this lock.
pub(crate) static GLOBALS: Mutex<()> = Mutex::new(());

const CAST: [&str; 10] = [
    "league_garen", "league_leesin", "league_ahri", "league_jinx", "league_thresh",
    "league_darius", "league_viego", "league_syndra", "league_caitlyn", "league_lux",
];

fn log_to_temp() {
    std::env::set_var("LEAGUE_DRAGONS_LOG", std::env::temp_dir().join("league_dragons_test.log"));
}

fn tick(w: &mut World) {
    mock::with_sim(w, |sim| Dragons.on_match_tick(sim, 0));
    w.tick += 1;
}

fn start(w: &mut World) {
    mock::with_sim(w, |sim| Dragons.on_match_start(sim));
}

fn run_to(w: &mut World, t: usize) {
    while w.tick < t {
        tick(w);
    }
}

fn advance(w: &mut World, ticks: usize) {
    let t = w.tick + ticks;
    run_to(w, t);
}

fn number(w: &World) -> u64 {
    w.units[0].buffs.iter().find_map(|b| parse_tag(b.name())).expect("a tag on the nexus")
}

fn state<R>(w: &World, f: impl FnOnce(&mut Sim) -> R) -> R {
    let mut book = BOOK.lock().unwrap_or_else(|e| e.into_inner());
    f(book.sims.get_mut(&number(w)).expect("its state"))
}

fn record(w: &World, unit: usize) -> Record {
    w.units[unit].buffs.iter().find_map(|b| Record::parse(b.name())).expect("a state record")
}

fn events(w: &World) -> Vec<Ev> {
    let mut v: Vec<(u8, usize, Ev)> = w.units[0].buffs.iter().filter_map(|b| rules::parse_event(b.name())).collect();
    v.sort_by_key(|e| e.0);
    v.into_iter().map(|e| e.2).collect()
}

/// A seed whose rift (the soul's element) is `e`.
fn seed_for(e: Element, from: u64) -> u64 {
    (from..).find(|s| rules::order(*s)[2] == e).expect("a seed")
}

/// The camp spawns, the hook's scan (every SCAN ticks) marks it.
fn spawn_serpen(w: &mut World) -> usize {
    let s = w.spawn_serpen();
    let t = w.tick + SCAN + 1;
    run_to(w, t);
    s
}

fn spawn_epic(w: &mut World) -> usize {
    let e = w.spawn_epic();
    let t = w.tick + SCAN + 1;
    run_to(w, t);
    e
}

/// Player `p`'s champion moved to `at`.
fn place(w: &mut World, p: usize, at: (u64, u64)) {
    w.champ_mut(p).at = at;
}

fn ent(w: &World, p: usize) -> usize {
    w.players[p].champ
}

/// The whole hook over a match on a presim: League's order, the stacks and the neutralized native buff, the soul at the
/// first team's fourth drake, the Elder Dragon after it with its burn and execute, Baron Nashor with its minions, the
/// state record and the events on the nexuses.
#[test]
fn a_whole_match_on_a_mock() {
    log_to_temp();
    let seed = seed_for(Element::Infernal, 7_000);
    let o = rules::order(seed);
    let mut w = World::new(seed, SimOriginKindV1::ServerPresim, CAST);
    start(&mut w);
    tick(&mut w);
    // numbered on both nexuses; the record there from the start, the first drake's element next
    assert!(w.units[1].buffs.iter().any(|b| parse_tag(b.name()) == Some(number(&w))));
    let r = record(&w, 0);
    assert_eq!((r.order, r.cur, r.seq), ([o[0].code(), o[1].code(), o[2].code()], o[0].code(), 0));
    assert_eq!(record(&w, 1), r, "the same record on both nexuses");

    // ---- drake 1: blue
    let s1 = spawn_serpen(&mut w);
    assert!(w.names(s1).contains(&rules::marker(o[0])), "{:?}", w.names(s1));
    assert!(record(&w, 0).serpen_alive);
    w.secure(s1, 1);
    tick(&mut w);
    for p in 0..5 {
        let n = w.has(p, rules::NAT).expect("the neutralizer");
        assert_eq!((n.attack_mult, n.magic_power_mult, n.defence_mult, n.magic_resistance_mult, n.move_speed_mult),
                   (-4, -4, -4, -4, -1), "player {p}");
        assert!(rules::same_stats(&w.has(p, &rules::drake_name(o[0])).unwrap(), &rules::drake_buff(&rules::SHORT, o[0], 1)));
    }
    for p in 5..10 {
        assert!(w.has(p, rules::NAT).is_none() && w.has(p, &rules::drake_name(o[0])).is_none(), "red has nothing");
    }
    let r = record(&w, 0);
    assert_eq!(r.stacks[0][o[0].slot().unwrap()], 1);
    assert_eq!((r.cur, r.serpen_alive), (o[1].code(), false), "the second drake's element next");

    // ---- drake 2: red; the rift's element after it
    let s2 = spawn_serpen(&mut w);
    assert!(w.names(s2).contains(&rules::marker(o[1])));
    w.secure(s2, 6);
    tick(&mut w);
    assert_eq!(w.has(6, rules::NAT).map(|n| n.attack_mult), Some(-4));
    assert!(w.has(8, &rules::drake_name(o[1])).is_some());
    assert_eq!(record(&w, 0).cur, o[2].code());

    // ---- drakes 3-5: blue - its fourth claims the rift's soul (Infernal)
    for k in 0..3 {
        let s = spawn_serpen(&mut w);
        assert!(w.names(s).contains(&rules::marker(o[2])), "drake {} is the rift's", k + 3);
        w.secure(s, 1);
        tick(&mut w);
    }
    let r = record(&w, 0);
    assert_eq!(r.soul, Some((0, Element::Infernal.code())));
    assert_eq!(r.stacks[0].iter().sum::<u8>(), 4);
    assert_eq!(r.cur, Element::Elder.code(), "the Elder Dragon from now on");
    for p in 0..5 {
        assert!(w.has(p, &rules::soul_name(Element::Infernal)).is_some());
        // four native buffs on each, all four neutralized
        assert_eq!(w.count(p, rules::NATIVE), 4);
        assert_eq!(w.has(p, rules::NAT).map(|n| n.attack_mult), Some(-16));
        assert_eq!(w.count(p, rules::NAT), 1, "one neutralizer, replaced as the stacks grow");
    }
    let ev = events(&w);
    assert!(ev.contains(&Ev::Soul { team: 0, element: Element::Infernal }));
    assert_eq!(ev.iter().filter(|e| matches!(e, Ev::Drake { .. })).count(), 5);

    // ---- the Elder Dragon: red takes it
    let s6 = spawn_serpen(&mut w);
    assert!(w.names(s6).contains(&rules::marker(Element::Elder)));
    assert!(events(&w).contains(&Ev::ElderSpawn));
    w.secure(s6, 6);
    tick(&mut w);
    let taken = w.tick - 1;
    for p in 5..10 {
        assert!(w.has(p, rules::ELDER).is_some(), "player {p} holds the Aspect of the Dragon");
    }
    let r = record(&w, 0);
    assert_eq!(r.elder, Some(rules::HoldRec { team: 1, lanes: 0b11111, until: taken + rules::ELDER_T }));
    assert_eq!(r.stacks[1].iter().sum::<u8>(), 1, "the Elder gives no drake stack");
    assert!(events(&w).contains(&Ev::ElderKilled { team: 1, lanes: 0b11111 }));

    // a holder (red jungle, player 6) beside blue's top (player 0) at 15%: his hit executes, the kill his
    place(&mut w, 6, (20_000, 100_000));
    tick(&mut w);
    w.champ_mut(0).hp = 150;
    w.hit(6, 0, 10);
    tick(&mut w);
    let blue_top = ent(&w, 0);
    let hits = w.hits_on(blue_top);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0], (ent(&w, 6), blue_top, rules::execute_damage(140, 0, 1000), DamageTypeV1::Fixed.code(),
                         AttackTypeV1::Skill.code()));
    assert!(!w.units[blue_top].alive);
    assert!(w.units[blue_top].buffs.iter().any(|b| b.name() == rules::EXECUTED));
    assert!(events(&w).contains(&Ev::Execute { team: 1, lane: 1, victim_lane: 0 }));

    // blue's mid (player 2) at 80%: burnt, three ticks of true damage over 1.5 s, no execute
    place(&mut w, 2, (30_000, 120_000));
    tick(&mut w);
    w.hit(6, 2, 200);
    tick(&mut w);
    let mid = ent(&w, 2);
    assert!(w.units[mid].buffs.iter().any(|b| b.name() == rules::BURN));
    let t = w.tick + rules::BURN_T + 5;
    run_to(&mut w, t);
    let burns: Vec<_> = w.hits_on(mid).into_iter().filter(|h| h.4 == AttackTypeV1::Dot.code()).collect();
    assert_eq!(burns.len(), 3, "{burns:?}");
    assert!(burns.iter().all(|h| h.2 == rules::burn_total(100) / 3 && h.3 == DamageTypeV1::Fixed.code()));
    assert!(w.units[mid].alive, "80% is no execute");

    // a holder dies: his Aspect ends, his next life has none
    // (the champions are looked at every KEEP_EVERY ticks)
    w.die(7);
    advance(&mut w, KEEP_EVERY);
    assert_eq!(record(&w, 0).elder.map(|h| h.lanes), Some(0b11011), "lane 2 is gone");
    w.respawn(7);
    advance(&mut w, KEEP_EVERY);
    assert!(w.has(7, rules::ELDER).is_none());
    assert!(w.has(7, &rules::drake_name(o[1])).is_some(), "his drake stack is back on his next life");
    // the game gives its drake buff for the Elder Dragon too: two on red (drake 2, the Elder), both still cancelled
    assert_eq!(w.count(7, rules::NATIVE), 2);
    assert_eq!(w.has(7, rules::NAT).map(|n| n.attack_mult), Some(-8), "the native buffs the game kept are cancelled");
    // the Aspect runs out
    run_to(&mut w, taken + rules::ELDER_T + 2);
    assert!(w.has(5, rules::ELDER).is_none() && w.has(9, rules::ELDER).is_none());
    assert_eq!(record(&w, 0).elder, None);

    // ---- Baron Nashor: blue's bottom (player 3) secures it
    let e = spawn_epic(&mut w);
    assert!(record(&w, 0).epic_alive);
    w.secure(e, 3);
    tick(&mut w);
    let baron_at = w.tick - 1;
    assert!(events(&w).contains(&Ev::BaronKilled { team: 0, lanes: 0b11110 }), "blue's top was executed: not a holder");
    let b = w.has(3, rules::BARON).expect("Hand of Baron");
    assert_eq!((b.attack_mult, b.magic_power_mult), (20, 20));
    assert!(w.has(0, rules::BARON).is_none(), "dead when it fell");
    // minions: blue's beside him and far from every holder, red's beside him
    let at3 = w.champ(3).at;
    let near = w.spawn(Unit::new(EntityKindV1::Minion, 0, (at3.0 + 50_000, at3.1), "melee_minion", 400));
    let far = w.spawn(Unit::new(EntityKindV1::Minion, 0, (at3.0 + 900_000, at3.1 + 900_000), "melee_minion", 400));
    let foe = w.spawn(Unit::new(EntityKindV1::Minion, 1, (at3.0 + 40_000, at3.1), "melee_minion", 400));
    let t = (w.tick / rules::BOOST_EVERY + 1) * rules::BOOST_EVERY + 1;
    run_to(&mut w, t);
    let boost = w.units[near].buffs.iter().find(|b| b.name() == rules::MINION_BOOST).copied().expect("boosted");
    assert_eq!((boost.damaged_reduce, boost.attack_mult), (40, 30));
    assert!(w.names(far).is_empty() && w.names(foe).is_empty());
    assert_eq!(w.units[near].buffs.iter().filter(|b| b.name() == rules::MINION_BOOST).count(), 1, "refreshed, not stacked");
    // it runs out after 120 s
    run_to(&mut w, baron_at + rules::BARON_T + 2);
    assert!((1..5).all(|p| w.has(p, rules::BARON).is_none()));
    assert_eq!(record(&w, 0).baron, None);

    // ---- the end
    w.end = true;
    tick(&mut w);
    state(&w, |s| {
        assert!(s.ended);
        assert_eq!((s.executes, s.drakes, s.soul), (1, 5, Some((0, Element::Infernal))));
        assert_eq!(s.stats, StatsWay::Path, "the statistics read by path");
        assert_eq!(s.deal_way, DealWay::Stats);
        assert!(s.boosts >= 2);
    });
}

/// Baron Nashor: the Hand of Baron ends for a holder who dies (his next life has none, the minions only he stood by are
/// no longer kept up) and for everyone after 120 s (no more minion boosts).
#[test]
fn the_hand_of_baron_ends_on_death_and_on_time() {
    log_to_temp();
    let mut w = World::new(81, SimOriginKindV1::ServerPresim, CAST);
    start(&mut w);
    tick(&mut w);
    let e = spawn_epic(&mut w);
    w.secure(e, 2);
    tick(&mut w);
    let taken = w.tick - 1;
    assert!((0..5).all(|p| w.has(p, rules::BARON).is_some()) && (5..10).all(|p| w.has(p, rules::BARON).is_none()));
    assert_eq!(record(&w, 0).baron, Some(rules::HoldRec { team: 0, lanes: 0b11111, until: taken + rules::BARON_T }));
    // a minion only blue's support (player 4, at 400000) stands by: 120000 from him, 156000 from player 3
    let at4 = w.champ(4).at;
    let m = w.spawn(Unit::new(EntityKindV1::Minion, 0, (at4.0, at4.1 + 120_000), "range_minion", 250));
    let next = |w: &World| (w.tick / rules::BOOST_EVERY + 1) * rules::BOOST_EVERY + 1;
    let t = next(&w);
    run_to(&mut w, t);
    assert!(w.names(m).contains(&rules::MINION_BOOST.to_string()));
    // he dies: his hand is gone, the record drops lane 4; the minion's boost runs out (the mock keeps buffs: take it off)
    // and nobody renews it
    w.die(4);
    advance(&mut w, KEEP_EVERY);
    assert_eq!(record(&w, 0).baron.map(|h| h.lanes), Some(0b01111));
    w.units[m].buffs.clear();
    let t = next(&w);
    run_to(&mut w, t);
    assert!(w.names(m).is_empty(), "no holder near it");
    w.respawn(4);
    advance(&mut w, KEEP_EVERY);
    assert!(w.has(4, rules::BARON).is_none(), "not on his next life");
    assert!(w.has(3, rules::BARON).is_some());
    // 120 s: over for everyone, the minions beside them no longer renewed
    let near0 = w.spawn(Unit::new(EntityKindV1::Minion, 0, (10_000, 100_000), "melee_minion", 400));
    run_to(&mut w, taken + rules::BARON_T + 2);
    assert!((0..5).all(|p| w.has(p, rules::BARON).is_none()));
    assert_eq!(record(&w, 0).baron, None);
    w.units[near0].buffs.clear();
    advance(&mut w, 2 * rules::BOOST_EVERY);
    assert!(w.names(near0).is_empty());
    state(&w, |s| assert!(s.baron.iter().all(|h| h.is_none())));
}

/// Two presims of one set (the same seed, origin and entity ids) run interleaved: each has its own number, its own
/// stacks and its own record - and the same element order.
#[test]
fn twin_presims_keep_their_own_drakes() {
    log_to_temp();
    let seed = 91_337;
    let base = World::new(seed, SimOriginKindV1::ServerPresim, CAST);
    let (mut a, mut b) = (base.clone(), base.clone());
    start(&mut a);
    start(&mut b);
    tick(&mut a);
    tick(&mut b);
    assert_ne!(number(&a), number(&b));
    let (sa, sb) = (a.spawn_serpen(), b.spawn_serpen());
    assert_eq!(sa, sb, "the same entity id in both");
    for _ in 0..=SCAN {
        tick(&mut a);
        tick(&mut b);
    }
    let first = rules::marker(rules::order(seed)[0]);
    assert!(a.names(sa).contains(&first) && b.names(sb).contains(&first), "the same element in both");
    // blue takes it in a only
    a.secure(sa, 1);
    tick(&mut a);
    tick(&mut b);
    tick(&mut a);
    assert_eq!(record(&a, 0).stacks[0].iter().sum::<u8>(), 1);
    assert_eq!(record(&b, 0).stacks[0].iter().sum::<u8>(), 0);
    assert!(a.has(0, rules::NAT).is_some() && b.has(0, rules::NAT).is_none());
    // red takes it in b: a is untouched
    b.secure(sb, 7);
    for _ in 0..3 {
        tick(&mut b);
        tick(&mut a);
    }
    assert_eq!(record(&b, 0).stacks[1].iter().sum::<u8>(), 1);
    assert_eq!(record(&a, 0).stacks[1].iter().sum::<u8>(), 0);
    assert!(b.has(9, &rules::drake_name(rules::order(seed)[0])).is_some());
    assert!(a.has(9, &rules::drake_name(rules::order(seed)[0])).is_none());
}

/// The Workshop mod's records on the nexus: nothing applied, one CONFLICT, the record and the event say so.
#[test]
fn the_workshop_mod_makes_it_stand_aside() {
    log_to_temp();
    let mut w = World::new(5_150, SimOriginKindV1::ServerPresim, CAST);
    start(&mut w);
    tick(&mut w);
    // its records come a few ticks in (and the native drake buff it would strip anyway)
    w.units[0].buffs.push(BuffV1::named("sed_timer1:3840:8ca0:3840:4650:f"));
    w.units[0].buffs.push(BuffV1::named("sed_env_sites:8"));
    run_to(&mut w, 40);
    assert!(record(&w, 0).conflict);
    assert_eq!(events(&w), vec![Ev::Conflict]);
    let s = w.spawn_serpen();
    run_to(&mut w, 60);
    assert!(w.names(s).iter().all(|n| !n.starts_with("league_dragons_")), "no marker");
    w.secure(s, 1);
    run_to(&mut w, 200);
    for p in 0..10 {
        assert!(w.champ(p).buffs.iter().all(|b| !b.name().starts_with("league_dragons_")), "player {p}");
    }
    assert_eq!(record(&w, 0).stacks, [[0; 6]; 2]);
    assert_eq!(events(&w), vec![Ev::Conflict], "said once");
    state(&w, |s| assert!(s.conflict));
}

/// Gives team 0 `soul` straight in its state (as if it had its four drakes) and puts red's 5, 6, 7 next to blue's top.
fn soul_match(seed: u64, soul: Element) -> World {
    soul_world(seed, soul, SimOriginKindV1::ServerPresim)
}

fn soul_world(seed: u64, soul: Element, kind: SimOriginKindV1) -> World {
    log_to_temp();
    let mut w = World::new(seed, kind, CAST);
    start(&mut w);
    tick(&mut w);
    state(&w, |s| {
        s.soul = Some((0, soul));
        s.ver[0] += 1;
    });
    place(&mut w, 5, (20_000, 100_000));
    place(&mut w, 6, (30_000, 110_000));
    place(&mut w, 7, (40_000, 90_000));
    place(&mut w, 8, (75_000, 100_000));
    tick(&mut w);
    w
}

#[test]
fn the_infernal_soul_blasts_every_three_seconds() {
    let mut w = soul_match(31, Element::Infernal);
    assert!(w.has(0, &rules::soul_name(Element::Infernal)).is_some());
    w.hit(0, 5, 30);
    tick(&mut w);
    let amount = rules::infernal_soul_damage(100, 50);
    let blasted: Vec<usize> = w.hits.iter().filter(|h| h.2 == amount && h.3 == DamageTypeV1::Ap.code()).map(|h| h.1).collect();
    // 5 (the one hit), 6 (14142 from him) and 7 (22360); 8 (55000) is out of the blast
    assert_eq!(blasted, vec![ent(&w, 5), ent(&w, 6), ent(&w, 7)]);
    // a second hit a second later: still cooling down; 3 s later: again
    advance(&mut w, 60);
    w.hit(0, 5, 30);
    tick(&mut w);
    assert_eq!(w.hits.iter().filter(|h| h.2 == amount).count(), 3);
    advance(&mut w, rules::INFERNAL_SOUL_CD);
    w.hit(0, 5, 30);
    tick(&mut w);
    assert_eq!(w.hits.iter().filter(|h| h.2 == amount).count(), 6);
    // its own blast is no hit of his (the tick it settles): no blast chains from it
    advance(&mut w, rules::INFERNAL_SOUL_CD + 30);
    assert_eq!(w.hits.iter().filter(|h| h.2 == amount).count(), 6);
}

#[test]
fn the_mountain_soul_shields_after_five_quiet_seconds() {
    let mut w = soul_match(32, Element::Mountain);
    let want = rules::mountain_soul_shield(100, 50, 1000);
    run_to(&mut w, rules::MOUNTAIN_SOUL_IDLE + 10);
    let top = ent(&w, 0);
    assert_eq!(w.units[top].shield, want);
    assert_eq!(w.shields.iter().filter(|s| s.0 == top).count(), 1);
    // hit through part of it: no top-up for 5 s, then back up to the full amount (not stacked past it)
    w.hit(5, 0, 120);
    tick(&mut w);
    advance(&mut w, rules::MOUNTAIN_SOUL_IDLE - 20);
    assert_eq!(w.units[top].shield, want - 120);
    advance(&mut w, 60);
    assert_eq!(w.units[top].shield, want);
    // red has no soul
    assert_eq!(w.units[ent(&w, 5)].shield, 0);
}

#[test]
fn the_ocean_soul_heals_over_four_seconds() {
    let mut w = soul_match(33, Element::Ocean);
    w.hit(0, 5, 30);
    tick(&mut w);
    advance(&mut w, 300);
    let per = rules::ocean_soul_heal(100, 50, 1000) / 8;
    let top = ent(&w, 0);
    let heals: Vec<usize> = w.heals.iter().filter(|h| h.0 == top).map(|h| h.1).collect();
    assert_eq!(heals, vec![per; 8]);
}

#[test]
fn the_cloud_soul_hastes_after_the_ultimate() {
    let mut w = soul_match(34, Element::Cloud);
    assert_eq!(w.has(2, &rules::soul_name(Element::Cloud)).map(|b| b.move_speed_mult), Some(15));
    w.players[2].cds[3] = 3000;
    tick(&mut w);
    let haste = w.has(2, rules::CLOUD_HASTE).expect("the haste");
    assert_eq!((haste.move_speed_mult, haste.duration_tick), (50, 360));
    // counting down is no cast
    w.players[2].cds[3] = 2900;
    tick(&mut w);
    assert_eq!(w.count(2, rules::CLOUD_HASTE), 1);
}

#[test]
fn the_hextech_soul_chains_to_three() {
    let mut w = soul_match(35, Element::Hextech);
    w.hit(0, 5, 30);
    tick(&mut w);
    let amount = rules::hextech_soul_damage(100, 50);
    let chained: Vec<usize> = w.hits.iter().filter(|h| h.2 == amount).map(|h| h.1).collect();
    // 5, then the two nearest within 40000 of 5: 6 (14142), 7 (22360); 8 (55000) is out
    assert_eq!(chained, vec![ent(&w, 5), ent(&w, 6), ent(&w, 7)]);
    for p in [5, 6, 7] {
        assert_eq!(w.has(p, rules::HEX_SLOW).map(|b| b.move_speed_mult), Some(-90));
    }
    assert!(w.has(8, rules::HEX_SLOW).is_none());
}

#[test]
fn the_chemtech_soul_holds_on_below_half() {
    let mut w = soul_match(36, Element::Chemtech);
    w.champ_mut(1).hp = 400;
    tick(&mut w);
    let b = w.has(1, rules::CHEM_LOW).expect("below half");
    assert_eq!((b.toughness, b.damaged_reduce, b.attack_mult, b.magic_power_mult), (15, 12, 12, 12));
    w.champ_mut(1).hp = 600;
    tick(&mut w);
    assert!(w.has(1, rules::CHEM_LOW).is_none());
}

/// Puts the Aspect of the Dragon on red straight in its state (taken at tick `w.tick`).
fn elder_match(seed: u64) -> World {
    elder_world(seed, SimOriginKindV1::ServerPresim)
}

fn elder_world(seed: u64, kind: SimOriginKindV1) -> World {
    log_to_temp();
    let mut w = World::new(seed, kind, CAST);
    start(&mut w);
    tick(&mut w);
    mock::with_sim(&mut w, |sim| {
        let now = sim.tick();
        let mut book = BOOK.lock().unwrap();
        let no = *book.by_origin.values().flatten().find(|no| {
            book.sims.get(no).is_some_and(|s| s.origin.4 == seed && s.anchors.contains(&0))
        }).unwrap();
        let s = book.sims.get_mut(&no).unwrap();
        s.start_hold(sim, now, true, 1);
    });
    place(&mut w, 6, (20_000, 100_000));
    tick(&mut w);
    w
}

#[test]
fn the_execute_waits_for_below_a_fifth() {
    let mut w = elder_match(41);
    assert!(w.has(6, rules::ELDER).is_some());
    // 211 hit for 1: 21% - burnt, not executed
    w.champ_mut(0).hp = 211;
    w.hit(6, 0, 1);
    tick(&mut w);
    let top = ent(&w, 0);
    assert!(w.units[top].alive && w.units[top].buffs.iter().any(|b| b.name() == rules::BURN));
    // exactly 20% is not below it either
    w.champ_mut(0).hp = 200;
    tick(&mut w);
    assert!(w.units[top].alive);
    // the burn's next tick takes it under: executed while burning
    advance(&mut w, rules::BURN_EVERY + 2);
    assert!(!w.units[top].alive);
    let exec: Vec<_> = w.hits_on(top).into_iter().filter(|h| h.4 == AttackTypeV1::Skill.code()).collect();
    assert_eq!(exec.len(), 1);
    assert_eq!(exec[0].0, ent(&w, 6), "the kill is the holder's");
    state(&w, |s| assert_eq!(s.executes, 1));
}

#[test]
fn a_hit_of_someone_else_is_no_holders_hit() {
    let mut w = elder_match(42);
    // blue's top hurt by somebody else (red's top, no holder... he is: the whole red team holds it) - take a blue victim
    // hurt by a minion: the holder beside him dealt nothing this tick
    w.champ_mut(0).hp -= 50;
    tick(&mut w);
    let top = ent(&w, 0);
    assert!(w.units[top].buffs.iter().all(|b| b.name() != rules::BURN), "no burn without his hit");
    // and one far from every holder is never his
    place(&mut w, 6, (900_000, 900_000));
    tick(&mut w);
    w.hit(6, 0, 50);
    tick(&mut w);
    assert!(w.units[top].buffs.iter().all(|b| b.name() != rules::BURN));
}

/// No statistics slot: the capture comes from the native buff the game hung, the holders' hits from their cooldowns.
#[test]
fn without_statistics_it_reads_the_native_buff_and_the_cooldowns() {
    log_to_temp();
    let mut w = World::new(51, SimOriginKindV1::ServerPresim, CAST);
    w.no_stats = true;
    start(&mut w);
    tick(&mut w);
    let s = spawn_serpen(&mut w);
    w.secure(s, 8);
    tick(&mut w);
    assert_eq!(record(&w, 0).stacks[1].iter().sum::<u8>(), 1, "red, by its native buffs");
    state(&w, |s| assert_eq!(s.stats, StatsWay::Missing));
    // the Aspect on red; player 6 next to blue's top attacks (his attack cooldown goes up) and blue's top is hurt
    mock::with_sim(&mut w, |sim| {
        let now = sim.tick();
        let mut book = BOOK.lock().unwrap();
        let no = *book.by_origin.values().flatten().find(|no| {
            book.sims.get(no).is_some_and(|s| s.origin.4 == 51 && s.anchors.contains(&0))
        }).unwrap();
        book.sims.get_mut(&no).unwrap().start_hold(sim, now, true, 1);
    });
    place(&mut w, 6, (20_000, 100_000));
    tick(&mut w);
    tick(&mut w);
    w.players[6].cds[0] = 60;
    w.champ_mut(0).hp -= 80;
    tick(&mut w);
    let top = ent(&w, 0);
    assert!(w.units[top].buffs.iter().any(|b| b.name() == rules::BURN));
    state(&w, |s| assert_eq!(s.deal_way, DealWay::Cooldowns));
}

/// Nobody can be told (no statistics, no native buff, the same number of champions near): no reward.
#[test]
fn a_kill_nobody_can_be_told_gives_nothing() {
    log_to_temp();
    let mut w = World::new(52, SimOriginKindV1::ServerPresim, CAST);
    w.no_stats = true;
    start(&mut w);
    tick(&mut w);
    let s = spawn_serpen(&mut w);
    w.units[s].alive = false;
    advance(&mut w, PENDING_T + 5);
    assert_eq!(record(&w, 0).stacks, [[0; 6]; 2]);
    state(&w, |s| assert!(s.pending.is_empty(), "given up"));
}

/// Its state lost (the book evicted it): rebuilt from the record on the nexus - the stacks and the soul stay.
#[test]
fn a_lost_state_comes_back_from_the_nexus_record() {
    log_to_temp();
    let mut w = World::new(61, SimOriginKindV1::ServerPresim, CAST);
    start(&mut w);
    tick(&mut w);
    for _ in 0..2 {
        let s = spawn_serpen(&mut w);
        w.secure(s, 1);
        tick(&mut w);
    }
    let before = record(&w, 0);
    let no = number(&w);
    BOOK.lock().unwrap().sims.remove(&no);
    tick(&mut w);
    assert_eq!(number(&w), no, "the same number");
    state(&w, |s| {
        assert!(s.late && s.rebuilt);
        assert_eq!(s.stacks, before.stacks);
        assert_eq!(s.drakes, 2);
    });
    // a third drake goes on top of them
    let s = spawn_serpen(&mut w);
    w.secure(s, 2);
    tick(&mut w);
    assert_eq!(record(&w, 0).stacks[0].iter().sum::<u8>(), 3);
}

/// The match on screen: its events and records go to the feed once - the screen's second run adds nothing, a presim of
/// the same match nothing at all.
#[test]
fn the_screen_feed_gets_each_event_once() {
    let _g = GLOBALS.lock().unwrap_or_else(|e| e.into_inner());
    log_to_temp();
    feed::clear();
    let seed = 71;
    let o = rules::order(seed);
    let script = |w: &mut World| {
        start(w);
        tick(w);
        let s = spawn_serpen(w);
        w.secure(s, 4);
        tick(w);
        let e = spawn_epic(w);
        w.secure(e, 9);
        tick(w);
    };
    let base = World::new(seed, SimOriginKindV1::ClientMatchView, CAST);
    let mut a = base.clone();
    script(&mut a);
    let first = feed::events(77, 2);
    let whats: Vec<feed::What> = first.iter().map(|e| e.what.clone()).collect();
    assert_eq!(whats, vec![
        feed::What::DrakeSpawn { element: o[0] },
        feed::What::Drake { team: 0, element: o[0], total: 1 },
        feed::What::BaronKilled { team: 1, holders: CAST[5..].iter().map(|s| s.to_string()).collect() },
    ]);
    let r = feed::record_at(77, 2, a.tick).expect("a record");
    assert_eq!(r.baron.map(|h| h.team), Some(1));
    assert_eq!(feed::record_at(77, 2, 0).map(|r| r.stacks), Some([[0; 6]; 2]));
    // the screen's second run
    let mut b = base.clone();
    script(&mut b);
    assert_ne!(number(&a), number(&b));
    assert_eq!(feed::events(77, 2), first);
    // a presim of it
    let mut p = World::new(seed, SimOriginKindV1::ServerPresim, CAST);
    script(&mut p);
    assert_eq!(feed::events(77, 2), first);
    feed::clear();
}

/// The effects of the match on screen (0.4.0): every trigger of a soul, the soul taken, the Elder's flame and its
/// execute leave one where it happened - once, whatever the screen runs again; a presim leaves none.
#[test]
fn the_screens_match_gets_its_effects_where_they_happen() {
    use fx::Kind;
    let _g = GLOBALS.lock().unwrap_or_else(|e| e.into_inner());
    let view = SimOriginKindV1::ClientMatchView;
    // every effect of the match so far: (kind, where, to whom)
    let all = |w: &World| -> Vec<(Kind, (u64, u64), Vec<(u64, u64)>)> {
        let mut v: Vec<_> = feed::fx_live(77, 2, w.tick, w.tick + 1).into_iter().map(|f| (f.kind, f.at, f.to)).collect();
        v.sort();
        v
    };
    let at = |w: &World, p: usize| w.champ(p).at;

    // ---- Infernal: the blast on the champion hit
    feed::clear();
    let mut w = soul_world(131, Element::Infernal, view);
    w.hit(0, 5, 30);
    tick(&mut w);
    assert_eq!(all(&w), vec![(Kind::InfernalBlast, at(&w, 5), vec![])]);
    let blast = feed::fx_live(77, 2, w.tick, 600)[0].clone();
    assert_eq!(blast.tick, w.tick - 1, "at the tick it went off");
    // still cooling down a second later: nothing new
    advance(&mut w, 60);
    w.hit(0, 5, 30);
    tick(&mut w);
    assert_eq!(feed::fx_count(77, 2), 1);
    // the screen's second run of the same set: the same effect, kept once
    let mut again = soul_world(131, Element::Infernal, view);
    again.hit(0, 5, 30);
    tick(&mut again);
    assert_eq!(feed::fx_count(77, 2), 1);
    // a presim of it: nothing
    let mut pre = soul_world(131, Element::Infernal, SimOriginKindV1::ServerPresim);
    advance(&mut pre, rules::INFERNAL_SOUL_CD + 80);
    pre.hit(0, 5, 30);
    tick(&mut pre);
    assert_eq!(feed::fx_count(77, 2), 1);

    // ---- Hextech: a bolt from the one who hit to the three it chains through, in that order
    feed::clear();
    let mut w = soul_world(132, Element::Hextech, view);
    w.hit(0, 5, 30);
    tick(&mut w);
    assert_eq!(all(&w), vec![(Kind::HexBolt, at(&w, 0), vec![at(&w, 5), at(&w, 6), at(&w, 7)])]);

    // ---- Ocean: the water on the one who heals
    feed::clear();
    let mut w = soul_world(133, Element::Ocean, view);
    w.hit(0, 5, 30);
    tick(&mut w);
    assert_eq!(all(&w), vec![(Kind::OceanHeal, at(&w, 0), vec![])]);

    // ---- Mountain: the shell on each of the five as their shields go up
    feed::clear();
    let mut w = soul_world(134, Element::Mountain, view);
    run_to(&mut w, rules::MOUNTAIN_SOUL_IDLE + 10);
    let mut want: Vec<_> = (0..5).map(|p| (Kind::MountainShield, at(&w, p), vec![])).collect();
    want.sort();
    assert_eq!(all(&w), want);

    // ---- Cloud: the gust on the one who cast his ultimate
    feed::clear();
    let mut w = soul_world(135, Element::Cloud, view);
    w.players[2].cds[3] = 3000;
    tick(&mut w);
    assert_eq!(all(&w), vec![(Kind::CloudGust, at(&w, 2), vec![])]);

    // ---- Chemtech: the flare when he drops below half, not again while he stays there
    feed::clear();
    let mut w = soul_world(136, Element::Chemtech, view);
    w.champ_mut(1).hp = 400;
    tick(&mut w);
    advance(&mut w, 30);
    assert_eq!(all(&w), vec![(Kind::ChemRage, at(&w, 1), vec![])]);

    // ---- the soul taken: the element round each living champion of the team (blue's top is dead)
    feed::clear();
    let seed = seed_for(Element::Ocean, 9_000);
    let mut w = World::new(seed, view, CAST);
    start(&mut w);
    tick(&mut w);
    for k in 0..4 {
        let s = spawn_serpen(&mut w);
        if k == 3 {
            w.die(0);
        }
        w.secure(s, 1);
        tick(&mut w);
    }
    assert_eq!(record(&w, 0).soul, Some((0, Element::Ocean.code())));
    let mut want: Vec<_> = (1..5).map(|p| (Kind::Soul(Element::Ocean), at(&w, p), vec![])).collect();
    want.sort();
    assert_eq!(all(&w), want);

    // ---- the Elder: its flame catches once on a champion (hit again while burning: not again), the execute's shaft
    feed::clear();
    let mut w = elder_world(141, view);
    w.hit(6, 2, 50);
    tick(&mut w);
    assert_eq!(all(&w), vec![]);
    place(&mut w, 2, (30_000, 120_000));
    tick(&mut w);
    w.hit(6, 2, 50);
    tick(&mut w);
    assert_eq!(all(&w), vec![(Kind::ElderBurn, at(&w, 2), vec![])]);
    advance(&mut w, 10);
    w.hit(6, 2, 50);
    tick(&mut w);
    assert_eq!(feed::fx_count(77, 2), 1, "already burning");
    w.champ_mut(0).hp = 150;
    w.hit(6, 0, 10);
    tick(&mut w);
    let got = all(&w);
    assert!(got.contains(&(Kind::Execute, at(&w, 0), vec![])), "{got:?}");
    assert_eq!(got.iter().filter(|f| f.0 == Kind::Execute).count(), 1);
    feed::clear();
}

// ===================== the elemental rift's terrain (0.5.0) =====================

/// The game's own 5v5 map in the mock: the nexuses where the game has them, the champions parked in their bases (clear
/// of every piece of terrain), two drakes at the dragon pit taken, one a team - the rift has turned `element`. `live`:
/// run on until its terrain is in effect.
fn rift_world(element: Element, kind: SimOriginKindV1, live: bool) -> World {
    log_to_temp();
    let seed = seed_for(element, 20_000);
    let mut w = World::new(seed, kind, CAST);
    w.units[0].at = rift::NEXUS[0];
    w.units[1].at = rift::NEXUS[1];
    for p in 0..10 {
        let k = (p % 5) as u64;
        place(&mut w, p, if p < 5 { (60_000 + 10_000 * k, 900_000) } else { (900_000, 60_000 + 10_000 * k) });
    }
    start(&mut w);
    tick(&mut w);
    for by in [1, 6] {
        let s = w.spawn(Unit::new(EntityKindV1::Serpen, 2, rift::SERPEN, "serpen_jungle", 5000));
        let t = w.tick + SCAN + 1;
        run_to(&mut w, t);
        w.secure(s, by);
        tick(&mut w);
    }
    if live {
        advance(&mut w, rift::RISE_T + rift::SCAN);
    }
    w
}

fn turned(w: &World) -> usize {
    state(w, |s| s.terrain.rift.expect("the rift has turned").1)
}

fn hidden(w: &World, p: usize) -> bool {
    w.champ(p).unseen_until > w.tick
}

/// The second drake turns the rift on the game's own 5v5 map: the event on the nexus and in the screen's feed, its
/// terrain live after it has risen; one drake is not enough; another map has no terrain.
#[test]
fn the_rift_turns_with_the_second_drake_on_the_games_own_map() {
    let _g = GLOBALS.lock().unwrap_or_else(|e| e.into_inner());
    let view = SimOriginKindV1::ClientMatchView;
    for e in rules::DRAKES {
        feed::clear();
        let mut w = rift_world(e, view, false);
        let since = turned(&w);
        state(&w, |s| {
            assert_eq!(s.terrain.rift, Some((e, since)));
            assert_eq!(s.terrain.live(since + rift::RISE_T - 1), None, "{e:?} is still rising");
            assert_eq!(s.terrain.live(since + rift::RISE_T), Some(e));
            assert_eq!(s.pit, Some(rift::SERPEN));
        });
        assert_eq!(since, w.tick - 1, "at the second drake's capture");
        assert!(events(&w).contains(&Ev::Rift { element: e }), "{:?}", events(&w));
        let whats: Vec<feed::What> = feed::events(77, 2).into_iter().map(|x| x.what).collect();
        assert_eq!(whats.iter().filter(|x| **x == feed::What::Rift { element: e }).count(), 1, "{whats:?}");
        // the third drake changes nothing more
        let s = w.spawn(Unit::new(EntityKindV1::Serpen, 2, rift::SERPEN, "serpen_jungle", 5000));
        let t = w.tick + SCAN + 1;
        run_to(&mut w, t);
        w.secure(s, 1);
        tick(&mut w);
        assert_eq!(turned(&w), since);
        assert_eq!(events(&w).iter().filter(|x| matches!(x, Ev::Rift { .. })).count(), 1);
    }
    // the mock's own little map (its nexuses at (0, 0), its serpent elsewhere): the rift's element as ever, no terrain
    feed::clear();
    let mut w = World::new(seed_for(Element::Cloud, 20_000), view, CAST);
    start(&mut w);
    tick(&mut w);
    for by in [1, 6] {
        let s = spawn_serpen(&mut w);
        w.secure(s, by);
        tick(&mut w);
    }
    state(&w, |s| assert!(s.terrain.rift.is_none() && s.drakes == 2));
    assert!(!events(&w).iter().any(|x| matches!(x, Ev::Rift { .. })));
    assert_eq!(record(&w, 0).cur, Element::Cloud.code(), "the third drake is the rift's all the same");
    // a presim of the 5v5 map: the same terrain, nothing for the screen
    feed::clear();
    let p = rift_world(Element::Ocean, SimOriginKindV1::ServerPresim, true);
    state(&p, |s| assert_eq!(s.terrain.rift.map(|r| r.0), Some(Element::Ocean)));
    assert!(feed::events(77, 2).is_empty() && feed::fx_count(77, 2) == 0);
    feed::clear();
}

/// Cloud: a champion in a current runs 20% faster (one buff, kept up while he is in it); outside it nothing; nothing
/// before the terrain has risen.
#[test]
fn the_cloud_rifts_currents_speed_champions_up() {
    let mut w = rift_world(Element::Cloud, SimOriginKindV1::ServerPresim, false);
    place(&mut w, 0, (488_000, 488_000));
    advance(&mut w, rift::SCAN);
    assert!(w.has(0, rift::WIND).is_none(), "the currents are not blowing yet");
    advance(&mut w, rift::RISE_T);
    // blue's top in the river's current, red's mid in the current of blue's upper jungle, blue's jungler on the top lane
    place(&mut w, 7, (240_000, 600_000));
    place(&mut w, 1, (48_000, 500_000));
    advance(&mut w, rift::SCAN);
    assert_eq!(w.has(0, rift::WIND).map(|b| (b.move_speed_mult, b.duration_tick)), Some((rift::WIND_MS, rift::WIND_T)));
    assert!(w.has(7, rift::WIND).is_some(), "the wind is everybody's");
    assert!(w.has(1, rift::WIND).is_none() && w.has(5, rift::WIND).is_none());
    advance(&mut w, 10 * rift::SCAN);
    assert_eq!(w.count(0, rift::WIND), 1, "kept up, not stacked");
    state(&w, |s| assert!(s.terrain.winds >= 20));
    // the dead get nothing
    w.die(7);
    w.champ_mut(7).buffs.clear();
    advance(&mut w, 2 * rift::SCAN);
    assert!(w.has(7, rift::WIND).is_none());
}

/// Hextech: a champion out of combat who walks onto a gate toward its twin comes out of the twin; then 20 s without;
/// one just hit, one who just attacked, one walking across the gate stay where they are.
#[test]
fn a_hex_gate_takes_a_champion_walking_toward_its_twin() {
    let _g = GLOBALS.lock().unwrap_or_else(|e| e.into_inner());
    feed::clear();
    let mut w = rift_world(Element::Hextech, SimOriginKindV1::ClientMatchView, true);
    let (gate, twin) = rift::GATES[0];
    let walk = |w: &mut World, p: usize, from: (u64, u64), to: (u64, u64)| {
        place(w, p, from);
        advance(w, rift::SCAN);
        place(w, p, to);
        advance(w, rift::SCAN);
    };
    // blue's top walks east over the gate in blue's upper jungle: he comes out by the dragon pit
    walk(&mut w, 0, (gate.0 - 9_000, gate.1 - 3_000), (gate.0 - 2_000, gate.1 - 1_000));
    assert_eq!(w.champ(0).at, twin);
    let fxs = feed::fx_where(77, 2, w.tick, |f| f.kind == fx::Kind::Gate);
    assert_eq!(fxs.iter().map(|f| (f.at, f.to.clone())).collect::<Vec<_>>(), vec![(gate, vec![twin])]);
    // 20 s before a gate takes him again: walking back over the twin toward the first gate
    walk(&mut w, 0, (twin.0 + 9_000, twin.1 + 4_000), (twin.0 + 1_000, twin.1));
    assert_eq!(w.champ(0).at, (twin.0 + 1_000, twin.1));
    advance(&mut w, rift::GATE_CD);
    walk(&mut w, 0, (twin.0 + 9_000, twin.1 + 4_000), (twin.0 + 1_000, twin.1));
    assert_eq!(w.champ(0).at, gate, "back through, the other way");
    // red's are taken as well (the gates are everybody's)
    walk(&mut w, 8, (gate.0 - 9_000, gate.1 - 3_000), (gate.0 - 2_000, gate.1 - 1_000));
    assert_eq!(w.champ(8).at, twin);
    // just hit: not out of combat
    place(&mut w, 1, (gate.0 - 9_000, gate.1 - 3_000));
    advance(&mut w, rift::SCAN);
    w.champ_mut(1).hp -= 40;
    place(&mut w, 1, (gate.0 - 2_000, gate.1 - 1_000));
    advance(&mut w, rift::SCAN);
    assert_eq!(w.champ(1).at, (gate.0 - 2_000, gate.1 - 1_000));
    // just attacked (his attack's cooldown went up)
    place(&mut w, 2, (gate.0 - 9_000, gate.1 - 3_000));
    advance(&mut w, rift::SCAN);
    w.players[2].cds[0] = 50;
    place(&mut w, 2, (gate.0 - 2_000, gate.1 - 1_000));
    advance(&mut w, rift::SCAN);
    assert_eq!(w.champ(2).at, (gate.0 - 2_000, gate.1 - 1_000));
    // 3 s later he is out of combat again: walking on east over the gate takes him
    w.players[2].cds[0] = 0;
    advance(&mut w, rift::GATE_CALM);
    walk(&mut w, 2, (gate.0 - 9_000, gate.1 - 3_000), (gate.0 - 2_000, gate.1 - 1_000));
    assert_eq!(w.champ(2).at, twin);
    // walking down the jungle's corridor across the gate: not toward the twin
    walk(&mut w, 3, (gate.0, gate.1 - 9_000), (gate.0, gate.1 - 1_000));
    assert_eq!(w.champ(3).at, (gate.0, gate.1 - 1_000));
    // standing on it: nothing
    advance(&mut w, 4 * rift::SCAN);
    assert_eq!(w.champ(3).at, (gate.0, gate.1 - 1_000));
    state(&w, |s| assert_eq!(s.terrain.jumps, 4));
    assert_eq!(feed::fx_where(77, 2, w.tick, |f| f.kind == fx::Kind::Gate).len(), 4);
    feed::clear();
}

/// Ocean: a champion alone in a patch of the new brush is hidden from the other team (not one with an enemy in the same
/// patch, not one who just attacked, not one whose own stealth hides him already); a hurt champion eats a ripe
/// honeyfruit, which grows again 45 s later.
#[test]
fn the_ocean_rifts_brush_hides_and_its_fruit_heals() {
    let _g = GLOBALS.lock().unwrap_or_else(|e| e.into_inner());
    feed::clear();
    let mut w = rift_world(Element::Ocean, SimOriginKindV1::ClientMatchView, true);
    let patch = rift::OCEAN_BRUSH[2];
    assert!(!hidden(&w, 0));
    place(&mut w, 0, patch);
    advance(&mut w, rift::SCAN);
    assert!(hidden(&w, 0), "alone in the brush");
    advance(&mut w, 20 * rift::SCAN);
    assert!(hidden(&w, 0), "for as long as he stays");
    state(&w, |s| assert_eq!(s.terrain.hides, 1, "counted once a stay"));
    // an enemy walks into the same patch: both in sight of each other again
    place(&mut w, 6, (patch.0 + 12_000, patch.1 - 6_000));
    advance(&mut w, rift::HIDE_T + rift::SCAN);
    assert!(!hidden(&w, 0) && !hidden(&w, 6));
    // the enemy in another patch instead: each hidden in his own
    place(&mut w, 6, rift::OCEAN_BRUSH[3]);
    advance(&mut w, rift::SCAN);
    assert!(hidden(&w, 0) && hidden(&w, 6));
    // he attacks out of the brush: in sight for a second, then hidden again
    w.players[0].cds[0] = 45;
    advance(&mut w, rift::HIDE_T + rift::SCAN);
    assert!(!hidden(&w, 0), "attacking gives him away");
    w.players[0].cds[0] = 0;
    advance(&mut w, rift::REVEAL_T + rift::SCAN);
    assert!(hidden(&w, 0));
    // out of the brush: in sight as soon as the last hiding runs out
    place(&mut w, 0, (patch.0 + rift::BRUSH_R + 20_000, patch.1));
    advance(&mut w, rift::HIDE_T + rift::SCAN);
    assert!(!hidden(&w, 0));
    // one hidden by his own skill is left to it (this mod never shortens another's stealth)
    w.champ_mut(1).stealth = true;
    place(&mut w, 1, rift::OCEAN_BRUSH[4]);
    advance(&mut w, 3 * rift::SCAN);
    assert_eq!(w.champ(1).unseen_until, 0);
    // the Chemtech rift's fog is somewhere else: nothing there now
    place(&mut w, 2, rift::CHEM_BRUSH[0]);
    advance(&mut w, rift::SCAN);
    assert!(!hidden(&w, 2));

    // ---- honeyfruit: ripe 10 s after the rift turned
    let since = turned(&w);
    let fruit = rift::FRUITS[0];
    assert!(w.tick < since + rift::FRUIT_FIRST);
    w.champ_mut(3).hp = 400;
    place(&mut w, 3, fruit);
    advance(&mut w, 2 * rift::SCAN);
    assert!(w.heals.is_empty(), "not grown yet");
    run_to(&mut w, since + rift::FRUIT_FIRST + rift::SCAN);
    assert_eq!(w.heals, vec![(ent(&w, 3), rift::fruit_heal(400, 1000))]);
    assert_eq!(w.champ(3).hp, 400 + 80 + 60);
    // eaten: nothing for the next one until it has grown again; a healthy champion never eats
    advance(&mut w, 10 * rift::SCAN);
    assert_eq!(w.heals.len(), 1);
    w.champ_mut(3).hp = 1000;
    place(&mut w, 4, rift::FRUITS[2]);
    advance(&mut w, 2 * rift::SCAN);
    assert_eq!(w.heals.len(), 1, "full health: the fruit stays");
    w.champ_mut(4).hp = 900;
    advance(&mut w, rift::SCAN);
    assert_eq!(w.heals.last(), Some(&(ent(&w, 4), rift::fruit_heal(900, 1000))));
    advance(&mut w, rift::FRUIT_RESPAWN);
    w.champ_mut(3).hp = 500;
    advance(&mut w, rift::SCAN);
    assert_eq!(w.heals.len(), 3, "the first one has grown again");
    let eaten: Vec<fx::Kind> = feed::fx_where(77, 2, w.tick, |f| matches!(f.kind, fx::Kind::Fruit(_))).into_iter().map(|f| f.kind).collect();
    assert_eq!(eaten, vec![fx::Kind::Fruit(0), fx::Kind::Fruit(2), fx::Kind::Fruit(0)]);
    state(&w, |s| assert_eq!((s.terrain.eaten, s.terrain.healed), (3, 140 + 90 + 130)));
    feed::clear();
}

/// Chemtech: its fog hides like the Ocean rift's brush, at its own places.
#[test]
fn the_chemtech_rifts_fog_hides_too() {
    let mut w = rift_world(Element::Chemtech, SimOriginKindV1::ServerPresim, true);
    place(&mut w, 5, rift::CHEM_BRUSH[4]);
    place(&mut w, 0, rift::OCEAN_BRUSH[2]);
    advance(&mut w, rift::SCAN);
    assert!(hidden(&w, 5) && !hidden(&w, 0));
    assert!(w.heals.is_empty(), "no honeyfruit in this rift");
}

/// Mountain (0.5.1, user 2026-11-12: 「会卡住人的」): the rocks are rubble - nobody is moved; a champion on a pile is slowed
/// (one buff kept up while he is on it); nothing before they have risen; both teams; each step onto a pile counted once;
/// the dead get nothing.
#[test]
fn the_mountain_rifts_rubble_slows_and_moves_nobody() {
    let mut w = rift_world(Element::Mountain, SimOriginKindV1::ServerPresim, false);
    let rock = rift::ROCKS[0];
    place(&mut w, 0, (rock.0 - 10_000, rock.1));
    advance(&mut w, rift::SCAN);
    assert!(w.has(0, rift::RUBBLE).is_none(), "the rocks have not risen yet");
    advance(&mut w, rift::RISE_T);
    // red's jungler on red's jungle pile, blue's jungler next to blue's but off it
    place(&mut w, 6, rift::ROCKS[5]);
    place(&mut w, 1, (rift::ROCKS[4].0 + rift::ROCK_R + 2 * rift::BODY + 1_000, rift::ROCKS[4].1));
    advance(&mut w, rift::SCAN);
    assert_eq!(w.champ(0).at, (rock.0 - 10_000, rock.1), "the rubble moves nobody");
    assert_eq!(w.champ(6).at, rift::ROCKS[5]);
    assert_eq!(w.has(0, rift::RUBBLE).map(|b| (b.move_speed_mult, b.duration_tick)), Some((rift::RUBBLE_MS, rift::RUBBLE_T)));
    assert!(w.has(6, rift::RUBBLE).is_some(), "the rubble is everybody's");
    assert!(w.has(1, rift::RUBBLE).is_none() && w.has(5, rift::RUBBLE).is_none());
    advance(&mut w, 10 * rift::SCAN);
    assert_eq!(w.count(0, rift::RUBBLE), 1, "kept up, not stacked");
    state(&w, |s| assert!(s.terrain.rubble == 2 && s.terrain.slowed >= 20, "two steps onto the rubble"));
    // off it and back on: a second step of his
    place(&mut w, 0, (rock.0 - 60_000, rock.1));
    advance(&mut w, rift::SCAN);
    place(&mut w, 0, rock);
    advance(&mut w, rift::SCAN);
    state(&w, |s| assert_eq!(s.terrain.rubble, 3));
    assert_eq!(w.champ(0).at, rock, "standing on the rock's centre: still not moved");
    // the dead get nothing
    w.die(7);
    w.champ_mut(7).buffs.clear();
    w.champ_mut(7).at = rift::ROCKS[1];
    advance(&mut w, 2 * rift::SCAN);
    assert!(w.has(7, rift::RUBBLE).is_none());
}

/// 炼狱（0.5.16，用户：「火龙现在地形效果只有特效 没效果 想个办法做个效果？」）：站在任一个坑边火圈里的英雄攻击力、法强 +15%
/// （一个 buff，在里面一直续着、不叠层）；圈外没有；火起来之前没有；别的峡谷的东西一样都没有（风、门、草丛、碎石）。
#[test]
fn the_infernal_rifts_rings_of_fire_power_champions_up() {
    let mut w = rift_world(Element::Infernal, SimOriginKindV1::ServerPresim, false);
    place(&mut w, 0, (rift::SERPEN.0 - 60_000, rift::SERPEN.1));
    advance(&mut w, rift::SCAN);
    assert!(w.has(0, rift::FIRE).is_none(), "火还没起来");
    advance(&mut w, rift::RISE_T);
    // 蓝方上单在小龙坑边，红方中单在男爵坑边，蓝方打野在河道正中，蓝方中单站在门上，蓝方辅助在海洋的草丛位置
    place(&mut w, 7, (rift::EPIC.0 + 50_000, rift::EPIC.1 + 50_000));
    place(&mut w, 1, (480_000, 480_000));
    place(&mut w, 2, rift::GATES[0].0);
    place(&mut w, 3, rift::OCEAN_BRUSH[0]);
    advance(&mut w, rift::SCAN);
    assert_eq!(w.has(0, rift::FIRE).map(|b| (b.attack_mult, b.magic_power_mult, b.duration_tick)),
               Some((rift::FIRE_PCT, rift::FIRE_PCT, rift::FIRE_T)));
    assert!(w.has(7, rift::FIRE).is_some(), "两队都有");
    assert!(w.has(1, rift::FIRE).is_none() && w.has(2, rift::FIRE).is_none() && w.has(5, rift::FIRE).is_none());
    advance(&mut w, 10 * rift::SCAN);
    assert_eq!(w.count(0, rift::FIRE), 1, "续着，不叠层");
    // 别的峡谷的东西都没有
    assert_eq!(w.champ(2).at, rift::GATES[0].0);
    assert!(!hidden(&w, 3) && w.has(1, rift::WIND).is_none() && w.has(1, rift::RUBBLE).is_none() && w.heals.is_empty());
    state(&w, |s| {
        assert_eq!(s.terrain.live(w.tick), Some(Element::Infernal));
        assert!(s.terrain.fire_steps >= 2 && s.terrain.fired >= 20);
    });
    // 死了的没有
    w.die(7);
    w.champ_mut(7).buffs.clear();
    advance(&mut w, 2 * rift::SCAN);
    assert!(w.has(7, rift::FIRE).is_none());
}

#[test]
fn the_sim_tag_reads_back_and_is_skipped_by_the_divergence_check() {
    assert_eq!(parse_tag(&tag(42)), Some(42));
    assert_eq!(parse_tag("league_eggs_sim:3"), None);
    assert!(tag(7).contains("_sim:") && tag(u64::MAX).len() <= BUFF_NAME_CAP);
    // nothing else of ours carries a simulation's number: the record and the events are the same in every run
    assert!(!rules::ST.contains("_sim:") && !rules::EV.contains("_sim:"));
}

#[test]
fn a_simulation_without_anchors_is_looked_at_again_later() {
    assert!(waiting(100 + RETRY, 101) && waiting(100 + RETRY, 699));
    assert!(!waiting(100 + RETRY, 700));
    assert!(!waiting(5000 + RETRY, 0));
    assert!(waiting(usize::MAX, 0));
}

#[test]
fn statistics_numbers_parse() {
    assert_eq!(parse_num(" 12 "), Some(12));
    assert_eq!(parse_num("12.0"), Some(12));
    assert_eq!(parse_num("x"), None);
    assert_eq!(find_num("{\"deal\": 1534,\"epic_secure\":2}", "epic_secure"), Some(2));
    assert_eq!(find_num("{\"deal\":1534.5}", "deal"), Some(1534));
    assert_eq!(find_num("{\"deal_ad\":3}", "deal"), None);
}

/// 2026-11-26（Rin 峡谷 0.1.65 加了虚空巢虫和峡谷先锋，用户：「我们大小龙也要调一下进行适配了吧 时间不要冲突」）：地图 mod 自己的
/// 史诗野怪就算也是 Epic / Serpen 实体，也不是我们的龙：不换成小龙，拿下没有纳什男爵之手、不算小龙层数。游戏自己的莫甘德照旧是
/// 纳什男爵。
#[test]
fn the_maps_own_grubs_and_herald_are_neither_baron_nor_a_drake() {
    log_to_temp();
    let mut w = World::new(82, SimOriginKindV1::ServerPresim, CAST);
    start(&mut w);
    tick(&mut w);
    let grub = w.spawn(Unit::new(EntityKindV1::Epic, 2, mock::EPIC_AT, "rift_voidgrub_L", 1_500));
    let herald = w.spawn(Unit::new(EntityKindV1::Epic, 2, mock::EPIC_AT, "tfm2_rift_herald", 8_000));
    let odd = w.spawn(Unit::new(EntityKindV1::Serpen, 2, mock::SERPEN_AT, "rift_voidgrub_R", 1_500));
    advance(&mut w, SCAN + 1);
    state(&w, |s| assert!(s.epic.is_none() && s.serpen.is_none(), "none of them is ours"));
    assert!(w.units[odd].buffs.is_empty(), "no element marker on the map's monster");
    w.secure(grub, 2);
    w.secure(herald, 7);
    advance(&mut w, PENDING_T + KEEP_EVERY + 2);
    assert!((0..10).all(|p| w.has(p, rules::BARON).is_none()), "no Hand of Baron for a grub or the Herald");
    state(&w, |s| assert_eq!((s.drakes, s.baron.iter().flatten().count()), (0, 0)));
    // the game's own Morgard beside them: Baron Nashor as ever
    let e = spawn_epic(&mut w);
    state(&w, |s| assert_eq!(s.epic.map(|a| a.ent), Some(e)));
    w.secure(e, 2);
    tick(&mut w);
    assert!((0..5).all(|p| w.has(p, rules::BARON).is_some()));
}

#[test]
fn a_camp_is_ours_by_its_name() {
    for n in ["serpen_monster", "serpen_jungle"] {
        assert!(Camp::Serpen.own(Some(n)) && !Camp::Epic.own(Some(n)), "{n}");
    }
    for n in ["epic_monster", "epic_jungle", "morgard"] {
        assert!(Camp::Epic.own(Some(n)) && !Camp::Serpen.own(Some(n)), "{n}");
    }
    for n in ["rift_voidgrub_L", "rift_voidgrub_R", "tfm2_rift_herald"] {
        assert!(!Camp::Epic.own(Some(n)) && !Camp::Serpen.own(Some(n)), "{n}");
    }
    // a host that gives no name: as before, the kind decides
    assert!(Camp::Epic.own(None) && Camp::Serpen.own(None));
}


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
