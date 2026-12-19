//! 惊才绝景（R）照英雄联盟 V26.21（用户 2026-11-04：「奇亚娜很多机制和英雄联盟不一样」）：
//!
//! - **风**（[`launch`]，主包 R 第 `r_at` - 1 tick）：朝目标英雄吹，碰到第一面墙（墙格子、5v5 地图四边、地图外，[`terrain::windblast`]）
//!   就停，最远 `r_len`。画面是主包的 `league_qiyana_r_wave`（本包放的飞行物，飞到停点）；它路上碰到的敌人（[`push`]）只被
//!   沿风的方向击退 `r_kb_speed` x `r_kb_t`（撞墙就停在墙前，免控的不动），**不受伤害**。
//! - **冲击波**（[`boom`]，风放出后 `r_det` tick，被吹的人都到了）：沿风路过的草丛（连着的那一片）、河道（进河的地方前后 `r_span`）
//!   和撞上的那面墙（连着的墙格子里离停点 `r_span` 内的，墙边 `r_border` 内；地图的边是停点前后 `r_span` 的一段）走
//!   （[`terrain::Shock::caught`]）。被打到的：`r_dmg` + `r_ratio`% 攻击力 + 最大生命的 `r_hp`%（野怪这部分最多 `r_mon_cap`）物理
//!   伤害，按离这股冲击波起点的远近晕 `r_stun_max`（贴着）到 `r_stun_min`（`r_span` 外）tick（[`stun_ticks`]）。打到敌方英雄时给她挂
//!   `league_qiyana_r_go`，主包数据下一 tick 接 R -> E -> Q。风没碰到任何地形：只击退。凌人贵气不算 R。
//! - **读不到地图**（地图钩子没跑）：照主包，风路上的人都伤害、击退、`r_stun` tick 后晕（[`stun`]）。
//! - **AI 钩子**（[`super::ai`]）用 [`best`] 挑目标：朝每个够得着的敌方英雄吹一次，风路上的人先按击退挪过去，看冲击波打到几个
//!   敌方英雄。

use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};

use game_places::terrain::Map;
use mod_api_stable::*;

use super::terrain::{self, Blast, Kind, MapGrids, Pt, Shock};
use super::{alive_at, break_field, current_map, dist, foe_of, foes, note, params_of, pt, qy, queue, seg, sim_no, unit, upos, Foe,
            Params, ID};

/// 冲击波的画面最多放几处（保留给旧测试）。
pub const SPOTS: usize = 8;
/// 墙体绕边画面点数上限（原版小地图 / 召唤师峡谷大地图）。
pub const WALL_SPOTS_NATIVE: usize = 18;
pub const WALL_SPOTS_RIFT: usize = 22;
/// 草丛 / 河道各自画面点数上限。
pub const EXTRA_SPOTS_NATIVE: usize = 6;
pub const EXTRA_SPOTS_RIFT: usize = 8;
/// 她挂 `r_go` 多久（主包数据在冲击波后第 2 tick 读）。
pub const GO_T: usize = 4;

fn spot_caps(m: &MapGrids) -> (usize, usize) {
    match m.map {
        Map::Rift => (WALL_SPOTS_RIFT, EXTRA_SPOTS_RIFT),
        Map::Native => (WALL_SPOTS_NATIVE, EXTRA_SPOTS_NATIVE),
    }
}

/// Stage-1 LoL wall-wrap wave schedule: starts at `hit_tick` (when the windblast reaches the wall),
/// races symmetrically along both arms of the wall contour by geodesic `travel`, and arrives at the
/// far ends right before `det_tick` so Stage-2 detonation fires across the fully wrapped perimeter.
pub fn wall_wave_schedule(hit_tick: usize, det_tick: usize, travels: &[f64]) -> Vec<usize> {
    let start = hit_tick.clamp(1, det_tick.saturating_sub(1).max(1));
    let span_ticks = det_tick.saturating_sub(start).max(1);
    let max_t = travels.iter().copied().fold(0.0_f64, f64::max);
    travels
        .iter()
        .map(|&t| {
            if max_t <= 1e-3 || span_ticks <= 1 {
                start
            } else {
                let frac = (t / max_t).clamp(0.0, 1.0);
                start + (frac * (span_ticks - 1) as f64).round() as usize
            }
        })
        .collect()
}

/// Subtle outward seismic ripple (0..=4 ticks) during Stage-2 terrain detonation so the whole wall
/// erupts together like League of Legends with crisp directional energy.
pub fn boom_ripple_delay(travel: f64) -> usize {
    (travel / 40_000.0).floor().clamp(0.0, 4.0) as usize
}

/// 一阵风：(这份模拟, 她) -> 它。`blast` 为 None：读不到地图，照主包。
#[derive(Clone, Debug)]
struct Shot {
    blast: Option<Blast>,
    dir: Pt,
    pushed: usize,
    champs: usize,
}

static SHOTS: LazyLock<Mutex<HashMap<(u64, usize), Shot>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// 0.3.1: AI 钩子定下的那次 R（[`super::ai`] 的 R TERRAIN）：哪个 tick、对谁、风朝哪个方向、算出来打到几个。引擎接下按键后
/// 风要到第 `r_at` - 1 tick 才放，这期间他走开了：以前 [`launch`] 重新朝他那时的位置吹，撞的墙不是算过的那面（2026-11-05 日志：
/// 104 次有预测的 R 里 15 次谁都没打到，21 阵风对着人吹却没推到人）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Planned {
    pub tick: usize,
    pub target: usize,
    pub dir: Pt,
    pub caught: usize,
}

/// 定下的 R 过了这么多 tick 还没放就作废（AI 的按键 30 tick 内算同一次，再加出手的 `r_at`）。
pub const PLAN_FRESH: usize = 60;

/// (这份模拟, 她) -> 打算。0.3.2（2026-11-06）：每份模拟记新的打算时删掉自己作废了的（过了 `PLAN_FRESH`，按这份模拟的 tick），
/// 超过 [`PLANS_MOST`] 行丢编号最小（早已打完）的模拟的，以前超过 256 行整张清掉（别的模拟刚定下、还没放的 R 也没了）。
pub type Plans = BTreeMap<(u64, usize), Planned>;
static PLANS: Mutex<Plans> = Mutex::new(BTreeMap::new());
pub const PLANS_MOST: usize = 256;

/// AI 钩子记下这次 R 的打算（(这份模拟, 她)）。
pub fn remember(key: (u64, usize), plan: Planned) {
    remember_in(&mut PLANS.lock().unwrap_or_else(|e| e.into_inner()), key, plan);
}

/// [`remember`] in the table `all`.
pub fn remember_in(all: &mut Plans, key: (u64, usize), plan: Planned) {
    // this simulation's plans past PLAN_FRESH (another life of hers, never cast) are void: gone, by its own clock
    let stale: Vec<_> = all
        .range((key.0, 0)..=(key.0, usize::MAX))
        .filter(|(_, p)| p.tick + PLAN_FRESH < plan.tick)
        .map(|(k, _)| *k)
        .collect();
    for k in stale {
        all.remove(&k);
    }
    all.insert(key, plan);
    // past PLANS_MOST: the oldest simulation's (the smallest number: one that ended), never this one's
    while all.len() > PLANS_MOST {
        let Some(old) = all.keys().next().map(|k| k.0).filter(|&s| s != key.0) else { break };
        let gone: Vec<_> = all.range((old, 0)..=(old, usize::MAX)).map(|(k, _)| *k).collect();
        for k in gone {
            all.remove(&k);
        }
    }
}

/// 她放 R 了：取出 `tick` 前 `PLAN_FRESH` tick 内定下的打算（更早的作废）。
pub fn planned(key: (u64, usize), tick: usize) -> Option<Planned> {
    let plan = PLANS.lock().unwrap_or_else(|e| e.into_inner()).remove(&key)?;
    (tick >= plan.tick && tick - plan.tick <= PLAN_FRESH).then_some(plan)
}

/// 风朝哪吹（[`launch`]）：定下的方向（`plan`）、目标现在的位置（`target`）、看得见的每个敌方英雄（`champs`）各算一次冲击波打到
/// 几个敌方英雄，取最多的；一样多时先定下的方向、再目标。读不到地图（`m` None）时定下的方向，不然目标。
/// 返回 (方向, 怎么选的, 算出来打到几个)。
pub fn aim(m: Option<&MapGrids>, from: Pt, plan: Option<Pt>, target: Option<Pt>, champs: &[Foe], p: &Params)
           -> Option<(Pt, &'static str, usize)> {
    let toward = |at: Pt| unit((at.0 - from.0, at.1 - from.1));
    let mut options: Vec<(Pt, &'static str)> = Vec::new();
    if let Some(d) = plan {
        options.push((d, "along the plan's line"));
    }
    if let Some(d) = target.and_then(toward) {
        options.push((d, "at the target"));
    }
    let Some(m) = m else { return options.first().map(|(d, how)| (*d, *how, 0)) };
    for f in champs {
        if let Some(d) = toward(f.at) {
            options.push((d, "re-aimed at another champion"));
        }
    }
    let len = p.r_len as f64;
    options
        .into_iter()
        .map(|(d, how)| (d, how, caught_by(m, from, (from.0 + d.0 * len, from.1 + d.1 * len), champs, p).len()))
        .min_by_key(|(_, _, n)| std::cmp::Reverse(*n)) // the first of equals
}

/// 击退多远：`full`，路上撞墙就停在墙前（身体 `r` + 1000）。
pub fn push_len(m: Option<&MapGrids>, at: Pt, dir: Pt, r: f64, full: f64) -> f64 {
    m.and_then(|m| terrain::wall_travel(m, at, dir, full, r)).map_or(full, |w| w.min(full))
}

/// 离冲击波起点 `d` 的人晕多久：贴着 `r_stun_max`，`r_span` 外 `r_stun_min`，中间按距离。
pub fn stun_ticks(p: &Params, d: f64) -> usize {
    let k = (d / p.r_span.max(1) as f64).clamp(0.0, 1.0);
    (p.r_stun_max as f64 - (p.r_stun_max.saturating_sub(p.r_stun_min)) as f64 * k).round() as usize
}

/// 冲击波打一个人多少（物理，护甲前）：`r_dmg` + `r_ratio`% 攻击力 + 最大生命 `r_hp`%（野怪这部分最多 `r_mon_cap`）。
pub fn r_damage(p: &Params, ad: usize, max_hp: usize, monster: bool) -> usize {
    let hp = max_hp * p.r_hp / 100;
    p.r_dmg + ad * p.r_ratio / 100 + if monster { hp.min(p.r_mon_cap) } else { hp }
}

/// 风从 `from` 朝 `toward` 吹：它走的路和冲击波。
pub fn wind(m: &MapGrids, from: Pt, toward: Pt, p: &Params) -> Option<(Blast, Shock)> {
    let dir = unit((toward.0 - from.0, toward.1 - from.1))?;
    let b = terrain::windblast(m, from, dir, p.r_len as f64);
    let s = terrain::shockwave(m, &b, p.r_span as f64);
    Some((b, s))
}

/// 朝 `toward` 放 R 的话，冲击波打得到 `champs` 里的谁（风路上的人先按击退挪过去，免控的不动）。
pub fn caught_by(m: &MapGrids, from: Pt, toward: Pt, champs: &[Foe], p: &Params) -> Vec<usize> {
    let Some((b, s)) = wind(m, from, toward, p) else { return Vec::new() };
    if s.none() {
        return Vec::new();
    }
    let full = (p.r_kb_speed * p.r_kb_t) as f64;
    champs
        .iter()
        .filter(|f| {
            let (off, along) = seg(f.at, from, b.stop);
            let on_path = off <= p.r_w as f64 + f.r && along > -f.r;
            let at = if on_path && !f.immune {
                let len = push_len(Some(m), f.at, b.dir, f.r, full);
                (f.at.0 + b.dir.0 * len, f.at.1 + b.dir.1 * len)
            } else {
                f.at
            };
            s.caught(m, at.0, at.1, f.r, p.r_border as f64, p.r_span as f64).is_some()
        })
        .map(|f| f.id)
        .collect()
}

/// R 的目标：朝哪个（`cands`：够得着的敌方英雄）吹，冲击波打到的敌方英雄（`champs` 里）最多；一样多时 AI 想打的那个、再挑生命
/// 比例低的。一个都打不到为 None。
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub target: usize,
    pub caught: Vec<usize>,
}

pub fn best(m: &MapGrids, from: Pt, cands: &[Foe], champs: &[Foe], aimed: Option<usize>, p: &Params) -> Option<Plan> {
    cands
        .iter()
        .map(|t| (t, caught_by(m, from, t.at, champs, p)))
        .filter(|(_, c)| !c.is_empty())
        .max_by_key(|(t, c)| (c.len(), Some(t.id) == aimed, std::cmp::Reverse(t.hp * 1000 / t.max.max(1))))
        .map(|(t, c)| Plan { target: t.id, caught: c })
}

fn stage(sim: &mut StableSim<'_>, me: usize, name: &str, input: InputTargetV1, delay: usize) {
    queue(sim, name, me, input, delay);
}

/// 放 R（主包第 `r_at` - 1 tick，目标 = 那个英雄）：风朝他吹到第一面墙，`r_det` tick 后冲击波。
pub fn launch(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    break_field(sim, me, "R");
    let Some(here) = alive_at(sim, me) else { return };
    let p = params_of(sim, me);
    let target = (input.kind == InputTargetKindV1::Target.code()).then_some(input.target_id);
    let target_at = target.and_then(|t| alive_at(sim, t));
    let toward = target_at.or_else(|| {
        foes(sim, me)
            .into_iter()
            .filter(|f| f.champion)
            .min_by(|a, b| dist(a.at, here).total_cmp(&dist(b.at, here)))
            .map(|f| f.at)
    });
    let map = current_map(sim);
    // 0.3.1: along the line the AI hook planned (its terrain), unless another direction catches more now
    let key = (sim_no(sim, me), me);
    let plan = planned(key, sim.tick()).filter(|pl| Some(pl.target) == target);
    let team = sim.get_entity(me).map_or(0, |e| e.team());
    let champs: Vec<Foe> = foes(sim, me).into_iter().filter(|f| f.champion && sim.is_visible(team, f.id)).collect();
    let Some((dir, how, expect)) = aim(map.as_deref(), here, plan.map(|pl| pl.dir), toward, &champs, &p) else {
        note(sim, "r", me, |n| format!("R #{n}: no champion to blow at"));
        return;
    };
    let blast = map.as_ref().map(|m| terrain::windblast(m, here, dir, p.r_len as f64));
    let stop = blast.as_ref().map_or((here.0 + dir.0 * p.r_len as f64, here.1 + dir.1 * p.r_len as f64), |b| b.stop);
    // the wind leaves from her front (nobody behind her is caught)
    let my_r = sim.get_entity(me).map_or(0.0, |e| e.radius() as f64);
    let lead = my_r.min(dist(here, stop));
    let start = (here.0 + dir.0 * lead, here.1 + dir.1 * lead);
    let (x, y) = upos(start);
    let (tx, ty) = upos(stop);
    let spec = ProjectileSpawnV1 {
        caster_id: me,
        team: sim.get_entity(me).map_or(0, |e| e.team()),
        x,
        y,
        radius: p.r_w as u64,
        speed: p.r_speed.max(1) as u64,
        move_kind: ProjectileMoveKindV1::Linear.code(),
        target_id: 0,
        target_x: tx,
        target_y: ty,
        penetrate: true,
        attack_type: AttackTypeV1::Skill.code(),
        casting_type: CastingTypeV1::Targeting.code(),
        casting_target: CastingTargetV1::EnemyWithoutTower.code(),
    };
    let flew = sim.spawn_projectile(&qy("r_wave"), &format!("{ID}:r_push"), &spec);
    let key = (sim_no(sim, me), me);
    SHOTS.lock().unwrap_or_else(|e| e.into_inner()).insert(key, Shot { blast: blast.clone(), dir, pushed: 0, champs: 0 });
    if let (Some(m), Some(b)) = (map.as_ref(), blast.as_ref()) {
        stage(sim, me, "r_boom", InputTargetV1::pos(tx, ty), p.r_det);
        // Stage-1 LoL wall-wrap shockwave: the instant the windblast hits the wall, race an Ixtali
        // turquoise-gold seismic wave around both sides of the wall contour right before r_boom detonates.
        if b.wall.is_some() {
            let shock = terrain::shockwave(m, b, p.r_span as f64);
            let (wcap, _) = spot_caps(m);
            let wall_spots: Vec<_> = shock
                .visual_spots(m, b.dir, p.r_span as f64, wcap, 0)
                .into_iter()
                .filter(|s| s.kind == Kind::Wall)
                .collect();
            if !wall_spots.is_empty() {
                let flight = (dist(start, stop) / p.r_speed.max(1) as f64).ceil() as usize;
                let hit_tick = flight.clamp(1, p.r_det.saturating_sub(2).max(1));
                let travels: Vec<f64> = wall_spots.iter().map(|s| s.travel).collect();
                for (spot, delay) in wall_spots.iter().zip(wall_wave_schedule(hit_tick, p.r_det, &travels)) {
                    let (wx, wy) = upos(spot.at);
                    stage(sim, me, "r_wall_wave_view", InputTargetV1::pos(wx, wy), delay);
                }
            }
        }
    }
    let said = match &blast {
        None => "no map read: every one on its way struck as in the main pack".to_string(),
        Some(b) => {
            let stop_said = match (b.wall, map.as_ref()) {
                // a cell of that map's own grid (the Rift's are its own)
                (Some(w), Some(m)) => match m.walls.as_ref().filter(|g| g.at(w.0, w.1)) {
                    Some(g) => {
                        let c = g.cell_of(w.0, w.1);
                        format!("stops at the wall cell ({}, {})", c.0, c.1)
                    }
                    None => format!("stops at the map's {} edge",
                                    m.edge(w.0, w.1).map_or("?".to_string(), |e| format!("{:?}", e.0))),
                },
                _ => "blows its whole length".to_string(),
            };
            format!("{stop_said} after {:.0}; brush {} cells; river {}", dist(here, b.stop), b.brush.len(),
                    b.river.map_or("no".to_string(), |c| format!("at {}", pt(c))))
        }
    };
    // 0.3.1: how the line was chosen, and how far off it the target stands now (the wind is r_w wide)
    let aimed = match (plan, target_at) {
        (Some(pl), Some(at)) => {
            let (off, along) = seg(at, start, stop);
            format!("; {how} (planned {} ticks ago to catch {}, now {expect}): #{} is {off:.0} off the line{}", sim.tick() - pl.tick,
                    pl.caught, pl.target, if along < 0.0 { ", behind her" } else { "" })
        }
        (Some(pl), None) => format!("; {how} (planned {} ticks ago, #{} gone)", sim.tick() - pl.tick, pl.target),
        (None, Some(at)) => format!("; {how} (no plan): the target is {:.0} off the line", seg(at, start, stop).0),
        (None, None) => format!("; {how} (no plan)"),
    };
    note(sim, "r", me, |n| format!("R #{n} at #{}: the wind {said}{aimed}{}", target.unwrap_or(0),
                                   if flew { "" } else { " (spawn_projectile refused: nobody pushed)" }));
}

/// 风碰到一个敌人：沿风的方向击退（撞墙停在墙前，免控的不动）；读不到地图时照主包：伤害、击退、晕。
pub fn push(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    if input.kind != InputTargetKindV1::Target.code() {
        return;
    }
    let Some(f) = foe_of(sim, input.target_id) else { return };
    let key = (sim_no(sim, me), me);
    let shot = SHOTS.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned();
    let p = params_of(sim, me);
    let dir = shot.as_ref().map(|s| s.dir).or_else(|| alive_at(sim, me).and_then(|h| unit((f.at.0 - h.0, f.at.1 - h.1))));
    let Some(dir) = dir else { return };
    let fallback = shot.as_ref().is_none_or(|s| s.blast.is_none());
    if !f.immune {
        let map = if fallback { None } else { current_map(sim) };
        let full = (p.r_kb_speed * p.r_kb_t) as f64;
        let len = push_len(map.as_deref(), f.at, dir, f.r, full);
        if len >= 1.0 {
            let ticks = (len / p.r_kb_speed.max(1) as f64).ceil().max(1.0);
            let mut cc = CcV1::of_kind(CcKindV1::ForceMove, ticks as u64);
            cc.dx = (dir.0 * len).round() as i64;
            cc.dy = (dir.1 * len).round() as i64;
            cc.speed = (len / ticks).ceil() as u64;
            sim.apply_cc(f.id, &cc);
        }
    }
    if let Some(s) = SHOTS.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&key) {
        s.pushed += 1;
        s.champs += f.champion as usize;
    }
    if fallback {
        let ad = sim.get_entity(me).map_or(0, |e| e.stat().attack);
        sim.deal_damage(me, f.id, r_damage(&p, ad, f.max, f.monster), 0, AttackTypeV1::Skill);
        let on = InputTargetV1::target(f.id);
        sim.play_view_effect(&qy("r_hit"), me, &on, 0, 0, 0);
        sim.play_sfx(&qy("r_hit"), me, &on);
        stage(sim, me, "r_stun", on, p.r_kb_t);
        if f.champion {
            sim.entity_remove_buff(me, &qy("r_go"));
            // read by the data r_at - 1 + r_det + 2 ticks after the cast: past the hit of anyone on the way
            sim.add_buff(me, &BuffV1::timed(&qy("r_go"), p.r_det + GO_T + 2));
        }
    }
}

/// 读不到地图时（照主包）：击退完了晕 `r_stun` tick。
pub fn stun(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    if input.kind != InputTargetKindV1::Target.code() {
        return;
    }
    let Some(f) = foe_of(sim, input.target_id) else { return };
    if !f.immune {
        let p = params_of(sim, me);
        sim.apply_cc(f.id, &CcV1::stun(p.r_stun as u64));
    }
}

/// Show the Stage-1 LoL wall-wrap seismic shockwave at a wall perimeter point.
pub fn wall_wave_view(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    sim.play_view_effect(&qy("r_wall_wave"), me, &input, 0, 0, 0);
}

/// Show the Stage-2 LoL crystalline wall detonation at a wall perimeter point.
pub fn wall_view(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    sim.play_view_effect(&qy("r_wall"), me, &input, 0, 0, 0);
}

/// Show the River R glacial crystal detonation at a river point.
pub fn river_view(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    sim.play_view_effect(&qy("r_river"), me, &input, 0, 0, 0);
}

/// Show the Brush R emerald-gold detonation at a brush point.
pub fn brush_view(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    sim.play_view_effect(&qy("r_brush"), me, &input, 0, 0, 0);
}

#[cfg(test)]
fn wall_picture_point(m: &MapGrids, at: Pt, direction: Pt) -> Pt {
    [2500.0, 5500.0, 10500.0, 0.0]
        .into_iter()
        .map(|d| (at.0 - direction.0 * d, at.1 - direction.1 * d))
        .find(|&(x, y)| !m.is_wall(x, y))
        .unwrap_or(at)
}

/// 冲击波：沿风路过的草丛、河道和撞上的墙边走，伤害并按远近晕；打到敌方英雄就给她挂 `r_go`（R -> E -> Q）。
pub fn boom(sim: &mut StableSim<'_>, me: usize, _input: InputTargetV1) {
    let key = (sim_no(sim, me), me);
    let Some(shot) = SHOTS.lock().unwrap_or_else(|e| e.into_inner()).remove(&key) else { return };
    let Some(blast) = shot.blast else { return };
    let Some(m) = current_map(sim) else { return };
    let p = params_of(sim, me);
    let shock = terrain::shockwave(&m, &blast, p.r_span as f64);
    let ad = sim.get_entity(me).map_or(0, |e| e.stat().attack);
    let (mut champs, mut others) = (Vec::new(), 0);
    if !shock.none() {
        for f in foes(sim, me) {
            let Some(d) = shock.caught(&m, f.at.0, f.at.1, f.r, p.r_border as f64, p.r_span as f64) else { continue };
            sim.deal_damage(me, f.id, r_damage(&p, ad, f.max, f.monster), 0, AttackTypeV1::Skill);
            let t = stun_ticks(&p, d);
            if !f.immune {
                sim.apply_cc(f.id, &CcV1::stun(t as u64));
            }
            let on = InputTargetV1::target(f.id);
            sim.play_view_effect(&qy("r_hit"), me, &on, 0, 0, 0);
            sim.play_sfx(&qy("r_hit"), me, &on);
            if f.champion {
                champs.push(format!("#{} {}{}", f.id, if f.immune { "immune".to_string() } else { format!("{t}t") },
                                    format_args!(" {:.0} off", d)));
            } else {
                others += 1;
            }
        }
        let (wcap, ecap) = spot_caps(&m);
        for spot in shock.visual_spots(&m, blast.dir, p.r_span as f64, wcap, ecap) {
            let (x, y) = upos(spot.at);
            let point = InputTargetV1::pos(x, y);
            let delay = boom_ripple_delay(spot.travel);
            match spot.kind {
                Kind::Wall => {
                    if delay == 0 {
                        wall_view(sim, me, point);
                    } else {
                        stage(sim, me, "r_wall_view", point, delay);
                    }
                }
                Kind::River => {
                    if delay == 0 {
                        river_view(sim, me, point);
                    } else {
                        stage(sim, me, "r_river_view", point, delay);
                    }
                }
                Kind::Brush => {
                    if delay == 0 {
                        brush_view(sim, me, point);
                    } else {
                        stage(sim, me, "r_brush_view", point, delay);
                    }
                }
            }
        }
    }
    if !champs.is_empty() {
        sim.entity_remove_buff(me, &qy("r_go"));
        sim.add_buff(me, &BuffV1::timed(&qy("r_go"), GO_T));
    }
    let terrain_said = if shock.none() {
        "no terrain reached: knock-back only".to_string()
    } else {
        format!("wall {} cells{}, brush {} cells, river {}", shock.wall.len(),
                shock.edge.map_or(String::new(), |e| format!(" / the {e:?} edge")), shock.brush.len(),
                if shock.river.is_some() { "yes" } else { "no" })
    };
    note(sim, "boom", me, |n| format!("R BOOM #{n}: {} champions [{}] and {others} others caught; {} pushed ({} champions); {terrain_said}",
                                      champs.len(), champs.join(", "), shot.pushed, shot.champs));
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::terrain::{rift_grids, rift_layers, Grid, CELL};
    use game_places::terrain::{Map, Walls, RIFT_EXTENT};

    #[test]
    fn the_big_map_edge_bursts_to_both_sides_and_draws_in_front_of_the_wall() {
        let mut m = MapGrids::default();
        m.map = Map::Rift;
        let x = m.size();
        let shock = Shock { stop: (x, x / 2.0), edge: Some(terrain::Edge::Right), ..Shock::default() };
        let spots = shock.spots(&m, 96_000.0, SPOTS);
        assert!(spots.iter().any(|(kind, p)| *kind == Kind::Wall && p.1 < shock.stop.1));
        assert!(spots.iter().any(|(kind, p)| *kind == Kind::Wall && p.1 > shock.stop.1));
        for (_, p) in spots {
            let shown = wall_picture_point(&m, p, (1.0, 0.0));
            assert_eq!(shown.1, p.1);
            assert!(!m.is_wall(shown.0, shown.1));
        }
    }

    fn map(walls: &[(usize, usize)]) -> MapGrids {
        let rows: Vec<String> = (0..30).map(|y| (0..30).map(|x| if walls.contains(&(x, y)) { '#' } else { '.' }).collect()).collect();
        let empty: Vec<String> = (0..30).map(|_| ".".repeat(30)).collect();
        MapGrids {
            mode: GameModeKindV1::Moba.code(),
            walls: Some(Grid::from_rows(&rows.iter().map(|s| s.as_str()).collect::<Vec<_>>())),
            bushes: Some(Grid::from_rows(&empty.iter().map(|s| s.as_str()).collect::<Vec<_>>())),
            river: None,
            map: Map::Native,
            rock: None,
        }
    }

    /// The Rift (game_places' layout of the author's walls: 355 x 356 cells of 60000/11 from x = 30000/11), `#` at `walls`.
    fn rift(walls: &[(usize, usize)]) -> MapGrids {
        let rows: Vec<String> =
            (0..356).map(|y| (0..355).map(|x| if walls.contains(&(x, y)) { '#' } else { '.' }).collect()).collect();
        let rows: Vec<&str> = rows.iter().map(|s| s.as_str()).collect();
        rift_grids(Some(&Walls::from_rows(&rows, 60_000.0 / 11.0, (30_000.0 / 11.0, 0.0), (RIFT_EXTENT, RIFT_EXTENT))), None)
    }

    fn champ(id: usize, at: Pt) -> Foe {
        Foe { id, at, r: 10_000.0, champion: true, monster: false, hp: 800, max: 1000, immune: false }
    }

    #[test]
    fn stun_by_proximity_and_damage() {
        let p = Params::default();
        assert_eq!(stun_ticks(&p, 0.0), 60);
        assert_eq!(stun_ticks(&p, 48_000.0), 45);
        assert_eq!(stun_ticks(&p, 500_000.0), 30);
        assert_eq!(r_damage(&p, 200, 2000, false), 50 + 180 + 200);
        // the max-health part capped on monsters
        assert_eq!(r_damage(&p, 200, 9000, true), 50 + 180 + 300);
    }

    #[test]
    fn the_shockwave_finds_the_one_pushed_into_the_wall() {
        // a wall column at x = 15 (cells 15, 1..5), far from the river; Qiyana 57600 from its face, the champion between
        let m = map(&[(15, 1), (15, 2), (15, 3), (15, 4), (15, 5)]);
        let p = Params::default();
        let me = (13.2 * CELL, 3.5 * CELL);
        let him = champ(1, (14.0 * CELL, 3.5 * CELL));
        // he stands 32000 from the wall: pushed against it (21000), caught
        assert_eq!(caught_by(&m, me, him.at, &[him], &p), vec![1]);
        // immune to crowd control: not pushed, and too far from the wall to be caught
        let still = Foe { immune: true, ..him };
        assert_eq!(caught_by(&m, me, still.at, &[still], &p), Vec::<usize>::new());
        // the other way, open ground: nobody
        let away = champ(2, (10.0 * CELL, 3.5 * CELL));
        assert_eq!(caught_by(&m, me, away.at, &[away], &p), Vec::<usize>::new());
        // the plan picks the one whose wind reaches a wall
        let plan = best(&m, me, &[away, him], &[away, him], Some(2), &p).unwrap();
        assert_eq!(plan.target, 1);
        assert_eq!(best(&m, me, &[away], &[away], Some(2), &p), None);
        // a wall beyond the wind's reach: nothing
        let short = (12.0 * CELL, 3.5 * CELL);
        assert_eq!(caught_by(&m, short, him.at, &[him], &p), Vec::<usize>::new());
    }

    #[test]
    fn the_wind_keeps_the_plans_line() {
        // 0.3.1: the AI planned the wind at the one by the wall; 15 ticks on he has stepped off the line's end into the
        // open - the wind still blows along the plan's line (he is still on its path, pushed into the wall)
        let m = map(&[(15, 1), (15, 2), (15, 3), (15, 4), (15, 5)]);
        let p = Params::default();
        let me = (13.2 * CELL, 3.5 * CELL);
        let planned_dir = (1.0, 0.0);
        let moved = champ(1, (14.0 * CELL, 3.7 * CELL));
        let (dir, how, n) = aim(Some(&m), me, Some(planned_dir), Some(moved.at), &[moved], &p).unwrap();
        assert_eq!((dir, how, n), (planned_dir, "along the plan's line", 1));
        // he walked clear of the line (and the wall): another champion's direction catches more - re-aimed
        let gone = champ(1, (13.2 * CELL, 8.0 * CELL));
        let other = champ(2, (14.0 * CELL, 3.5 * CELL));
        let (_, how, n) = aim(Some(&m), me, Some(planned_dir), Some(gone.at), &[gone, other], &p).unwrap();
        assert_eq!((how, n), ("along the plan's line", 1), "the plan's line still catches the other one");
        let (_, how, n) = aim(Some(&m), me, Some((0.0, 1.0)), Some(gone.at), &[gone, other], &p).unwrap();
        assert_eq!((how, n), ("re-aimed at another champion", 1));
        // nobody caught anywhere: the plan's line, else the target
        let open = champ(3, (10.0 * CELL, 3.5 * CELL));
        assert_eq!(aim(Some(&m), me, Some((0.0, 1.0)), Some(open.at), &[open], &p), Some(((0.0, 1.0), "along the plan's line", 0)));
        assert_eq!(aim(Some(&m), me, None, Some(open.at), &[open], &p), Some(((-1.0, 0.0), "at the target", 0)));
        // no map read: the plan's line, else the target; nothing at all: None
        assert_eq!(aim(None, me, Some((0.0, 1.0)), Some(open.at), &[open], &p), Some(((0.0, 1.0), "along the plan's line", 0)));
        assert_eq!(aim(None, me, None, None, &[], &p), None);
        // the plan outlives PLAN_FRESH ticks: dropped
        let key = (77, 1);
        remember(key, Planned { tick: 100, target: 1, dir: planned_dir, caught: 1 });
        assert_eq!(planned(key, 100 + PLAN_FRESH + 1), None);
        remember(key, Planned { tick: 100, target: 1, dir: planned_dir, caught: 1 });
        assert_eq!(planned(key, 115).map(|pl| pl.target), Some(1));
        assert_eq!(planned(key, 116), None, "taken once");
    }

    #[test]
    fn pushes_stop_at_walls() {
        let m = map(&[(15, 12)]);
        let at = (14.0 * CELL, 12.5 * CELL);
        // 32000 to the wall's face minus the body and the gap
        assert_eq!(push_len(Some(&m), at, (1.0, 0.0), 10_000.0, 25_000.0), 21_000.0);
        assert_eq!(push_len(Some(&m), at, (-1.0, 0.0), 10_000.0, 25_000.0), 25_000.0);
        assert_eq!(push_len(None, at, (1.0, 0.0), 10_000.0, 25_000.0), 25_000.0);
    }

    /// 2026-11-10: the Rift's walls, at the Rift's places (past 1000000), never the game's own map's.
    #[test]
    fn on_the_rift_the_shockwave_finds_the_one_pushed_into_a_rift_wall() {
        // the native test above on the Rift, far out: a wall down the column x = 250 (rows 100..139, its face at about
        // 1366364); Qiyana 57600 from the face, the champion 32500 from it
        let col: Vec<(usize, usize)> = (100..140).map(|y| (250, y)).collect();
        let m = rift(&col);
        let p = Params::default();
        let (face, y) = (30_000.0 / 11.0 + 250.0 * 60_000.0 / 11.0, 120.5 * 60_000.0 / 11.0);
        let me = (face - 57_600.0, y);
        let him = champ(1, (face - 32_500.0, y));
        assert!(me.0 > 1_000_000.0);
        assert_eq!(push_len(Some(&m), him.at, (1.0, 0.0), 10_000.0, 25_000.0), 22_000.0);
        assert_eq!(caught_by(&m, me, him.at, &[him], &p), vec![1]);
        // where only the game's own map has that wall (the native test's places): caught there, nothing on the Rift
        let wall15 = map(&[(15, 1), (15, 2), (15, 3), (15, 4), (15, 5)]);
        let (me_n, him_n) = ((13.2 * CELL, 3.5 * CELL), champ(2, (14.0 * CELL, 3.5 * CELL)));
        assert_eq!(caught_by(&wall15, me_n, him_n.at, &[him_n], &p), vec![2]);
        assert_eq!(caught_by(&m, me_n, him_n.at, &[him_n], &p), Vec::<usize>::new());
        // past 960000 with no wall known (no walls file): open ground on the Rift; the game's own map took it all as wall
        let bare = rift_grids(None, None);
        let (me_f, him_f) = ((1_150_000.0, 300_000.0), champ(3, (1_175_000.0, 300_000.0)));
        assert_eq!(caught_by(&map(&[]), me_f, him_f.at, &[him_f], &p), vec![3]);
        assert_eq!(caught_by(&bare, me_f, him_f.at, &[him_f], &p), Vec::<usize>::new());
        assert_eq!(push_len(Some(&bare), him_f.at, (1.0, 0.0), 10_000.0, 25_000.0), 25_000.0);
    }

    /// 2026-11-28：峡谷上两层：被风推的人身体推到真墙边才停、停在长出来的那一圈外面（旧的停在那一圈前面），冲击波照样打到他。
    #[test]
    fn on_the_rift_the_wind_pushes_him_to_the_rock_and_the_shockwave_still_catches_him() {
        let col: Vec<(usize, usize)> = (100..140).map(|y| (250, y)).collect();
        let rows: Vec<String> =
            (0..356).map(|y| (0..355).map(|x| if col.contains(&(x, y)) { '#' } else { '.' }).collect()).collect();
        let rows: Vec<&str> = rows.iter().map(|s| s.as_str()).collect();
        let rock = Walls::from_rows(&rows, 60_000.0 / 11.0, (30_000.0 / 11.0, 0.0), (RIFT_EXTENT, RIFT_EXTENT));
        let m = rift_layers(Some(&rock), Some(&rock.padded()), None);
        let old = rift_grids(Some(&rock.padded()), None);
        let p = Params::default();
        let (face, y) = (30_000.0 / 11.0 + 250.0 * 60_000.0 / 11.0, 120.5 * 60_000.0 / 11.0);
        let me = (face - 57_600.0, y);
        let him = champ(1, (face - 32_500.0, y));
        let full = (p.r_kb_speed * p.r_kb_t) as f64;
        let len = push_len(Some(&m), him.at, (1.0, 0.0), him.r, full);
        assert!((len - (32_500.0 - him.r - 1_000.0)).abs() <= 1_000.0 && !m.is_wall(him.at.0 + len, y), "{len}");
        assert!(len - push_len(Some(&old), him.at, (1.0, 0.0), him.r, full) >= 4_000.0);
        assert_eq!(caught_by(&m, me, him.at, &[him], &p), vec![1]);
    }

    #[test]
    fn wall_wave_races_from_hit_tick_to_right_before_detonation() {
        let travels = [0.0, 22_000.0, 22_000.0, 44_000.0, 66_000.0, 88_000.0];
        let sched = wall_wave_schedule(5, 16, &travels);
        assert_eq!(sched[0], 5, "impact point ignites immediately on wall hit");
        assert_eq!(sched[1], sched[2], "symmetric CW and CCW arms ignite on the same tick");
        assert_eq!(*sched.last().unwrap(), 15, "far end arrives 1 tick before r_det=16");
        assert!(sched.windows(2).all(|w| w[1] >= w[0]), "monotonic wave propagation: {sched:?}");
        // Stage-2 detonation ripple stays tight (0..=4 ticks)
        assert_eq!(boom_ripple_delay(0.0), 0);
        assert_eq!(boom_ripple_delay(45_000.0), 1);
        assert_eq!(boom_ripple_delay(250_000.0), 4);
    }

    #[test]
    fn big_map_edge_visual_spots_inset_and_expand_symmetrically() {
        let mut m = MapGrids::default();
        m.map = Map::Rift;
        let x = m.size();
        let shock = Shock { stop: (x, x / 2.0), edge: Some(terrain::Edge::Right), ..Shock::default() };
        let spots = shock.visual_spots(&m, (1.0, 0.0), 124_800.0, WALL_SPOTS_RIFT, EXTRA_SPOTS_RIFT);
        assert!(spots.len() >= 9, "dense Rift edge wrap: {}", spots.len());
        assert!(spots.iter().any(|s| s.at.1 < shock.stop.1 - 60_000.0));
        assert!(spots.iter().any(|s| s.at.1 > shock.stop.1 + 60_000.0));
        for s in &spots {
            assert!(!m.is_wall(s.at.0, s.at.1), "edge visual must sit inside playable ground: {s:?}");
        }
    }
}
