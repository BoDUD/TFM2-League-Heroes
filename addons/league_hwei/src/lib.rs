//! 彗（异画师）原生附加包：
//! 1. **落款（Signature of the Visionary）按目标独立计数 + 范围引爆**：主包纯数据只有一个全局施法者旗子，
//!    打 A 再打 B 会互相引爆且仅单体；附加包对每位敌方英雄独立记录 `sig_t`（4s）印记，同目标第二次技能命中
//!    在 `sig_at` 帧后于目标脚下范围引爆（半径 `sig_r`），造成 `sig_dmg + sig_ratio% AP` 魔法伤害（彗阵亡后仍结算）。
//! 2. **没骨火（QQ）百分比最大生命改为真实魔法伤害**：主包因 `ApAttack` 无 `target_hp_ratio` 只能用真实伤害，
//!    附加包通过 `league_hwei:qq_hp` 以 `DamageTypeV1::Magic` 结算 `q_q_hp%` 最大生命魔法伤害，与英雄联盟一致。
//! 3. **主题：灾（Q）使用真实冷却 + 智能连招 AI**：摆脱主包 60 帧假槽位反复卡顿且不吃技能急速的问题；Q 槽位为真实
//!    `q_cd`，技能急速装备完整生效，由 `HweiAi` 在 `悚(E)` 控住或 `焚心绚华绘(R)` 挂上画卷时立即衔接 Q（控中自动落攒聚雷 QW）。
//! 4. **焚心绚华绘（R）精准跟踪、递增不叠加减速、阵亡即爆且彗死后持续**：主包纯数据存在 `<20t`/脉冲前 1 帧漏爆及彗阵亡误爆；
//!    附加包每 `r_per` 帧以目标实时位置为圆心造成魔法持续伤害并刷新递增减速（`r_slow0 -> r_slow1`，先删后加绝不叠加），
//!    目标提前阵亡当帧或 `r_t` 结束瞬间立即范围引爆并播完整特效音效，彗阵亡后由 `league_hwei:pulse` 无缝接力至结算完毕。

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Weak};

use game_places::pickup;
use mod_api_stable::*;

const ID: &str = "league_hwei";
const HERO: &str = "league_hwei";
const VERSION: &str = match option_env!("ADDON_VERSION_league_hwei") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

fn hw(x: &str) -> String {
    format!("league_hwei_{x}")
}

const SIM_TAG: &str = "league_hwei_sim:";
const COMBO_TAG: &str = "league_hwei_cb:";
const Q_DIRECT_W: &str = "league_hwei_q_dw";
const Q_DIRECT_Q: &str = "league_hwei_q_dq";
const COMBO_WINDOW: usize = 24;
const SIGN_DEDUP_T: usize = 2;
const MAX_DETACHED_SIMS: usize = 64;
const PULSE_RETRY_LIMIT: usize = 3;
const BODY: f64 = 10_000.0;
const AI_PRIORITY: i32 = 420;

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_HWEI_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_hwei.log");
        }
    }
    PathBuf::from("league_hwei.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

pub fn wlog(msg: impl AsRef<str>) {
    let _g = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = LOG_FILE.lock().unwrap_or_else(|e| e.into_inner());
    if file.is_none() {
        *file = OpenOptions::new().create(true).append(true).open(&*LOG_PATH).ok();
    }
    if let Some(f) = file.as_mut() {
        let _ = f.write_all(format!("{}\n", msg.as_ref()).as_bytes());
    }
}

fn close_log() {
    *LOG_FILE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

const LOG_FIRST: usize = 40;
const LOG_EVERY: usize = 50;
static COUNTS: LazyLock<Mutex<HashMap<&'static str, usize>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn counted(kind: &'static str) -> Option<usize> {
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.entry(kind).or_insert(0);
    *n += 1;
    (*n <= LOG_FIRST || *n % LOG_EVERY == 0).then_some(*n)
}

fn head(sim: &StableSim<'_>, id: usize) -> String {
    let o = sim.sim_origin().unwrap_or_default();
    let kind = match SimOriginKindV1::from_code(o.kind) {
        Some(SimOriginKindV1::ServerPresim) => "presim",
        Some(SimOriginKindV1::ClientMatchView) => "view",
        Some(SimOriginKindV1::ClientSpectate) => "spectate",
        Some(SimOriginKindV1::ClientReplay) => "replay",
        Some(SimOriginKindV1::Tool) => "tool",
        _ => "unknown",
    };
    let m = |v: u64| if v == SimOriginV1::NONE { "-".to_string() } else { v.to_string() };
    format!("[{kind} m={} s={}] t={} #{id}", m(o.match_id), m(o.set_index), sim.tick())
}

// ===================== 参数 =====================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    pub sig_t: usize,
    pub sig_at: usize,
    pub sig_dmg: usize,
    pub sig_ratio: usize,
    pub sig_r: u64,
    pub q_q_hp: usize,
    pub r_r: u64,
    pub r_t: usize,
    pub r_per: usize,
    pub r_dps: usize,
    pub r_dps_r: usize,
    pub r_slow0: i64,
    pub r_slow1: i64,
    pub r_dmg: usize,
    pub r_ratio: usize,
    pub q_range: u64,
    pub e_range: u64,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            sig_t: 240,
            sig_at: 30,
            sig_dmg: 45,
            sig_ratio: 35,
            sig_r: 22_000,
            q_q_hp: 3,
            r_r: 25_000,
            r_t: 180,
            r_per: 20,
            r_dps: 12,
            r_dps_r: 8,
            r_slow0: 15,
            r_slow1: 45,
            r_dmg: 110,
            r_ratio: 55,
            q_range: 80_000,
            e_range: 85_000,
        }
    }
}

pub fn parse_params(json: &str) -> Params {
    let mut p = Params::default();
    let body = json.trim().trim_start_matches('{').trim_end_matches('}');
    for pair in body.split(',') {
        let Some((k, v)) = pair.split_once(':') else { continue };
        let k = k.trim().trim_matches('"');
        let Ok(v) = v.trim().parse::<i64>() else { continue };
        match k {
            "sig_t" => p.sig_t = v.max(1) as usize,
            "sig_at" => p.sig_at = v.max(1) as usize,
            "sig_dmg" => p.sig_dmg = v.max(0) as usize,
            "sig_ratio" => p.sig_ratio = v.max(0) as usize,
            "sig_r" => p.sig_r = v.max(1) as u64,
            "q_q_hp" => p.q_q_hp = v.max(0) as usize,
            "r_r" => p.r_r = v.max(1) as u64,
            "r_t" => p.r_t = v.max(1) as usize,
            "r_per" => p.r_per = v.max(1) as usize,
            "r_dps" => p.r_dps = v.max(0) as usize,
            "r_dps_r" => p.r_dps_r = v.max(0) as usize,
            "r_slow0" => p.r_slow0 = v.max(0),
            "r_slow1" => p.r_slow1 = v.max(0),
            "r_dmg" => p.r_dmg = v.max(0) as usize,
            "r_ratio" => p.r_ratio = v.max(0) as usize,
            "q_range" => p.q_range = v.max(1) as u64,
            "e_range" => p.e_range = v.max(1) as u64,
            _ => {}
        }
    }
    p
}

// ===================== 核心状态（按仿真隔离） =====================

#[derive(Clone, Debug)]
struct SigBurst {
    victim: usize,
    last_pos: (u64, u64),
    detonate_at: usize,
    ap: usize,
}

#[derive(Clone, Debug)]
struct UltCanvas {
    target: usize,
    last_pos: (u64, u64),
    next_pulse: usize,
    pulse_k: usize,
    total_pulses: usize,
    end_tick: usize,
    ap: usize,
}

#[derive(Clone, Debug)]
struct HweiSim {
    caster: usize,
    team: usize,
    ap: usize,
    p: Params,
    marks: HashMap<usize, usize>,
    last_sign_tick: HashMap<usize, usize>,
    bursts: Vec<SigBurst>,
    canvases: Vec<UltCanvas>,
    last_step_tick: usize,
    pulse_armed: bool,
    touched: u64,
}

impl HweiSim {
    fn new(caster: usize, team: usize, ap: usize, p: Params, touched: u64) -> Self {
        Self {
            caster,
            team,
            ap,
            p,
            marks: HashMap::new(),
            last_sign_tick: HashMap::new(),
            bursts: Vec::new(),
            canvases: Vec::new(),
            last_step_tick: usize::MAX,
            pulse_armed: false,
            touched,
        }
    }

    fn has_pending(&self) -> bool {
        !self.bursts.is_empty() || !self.canvases.is_empty()
    }
}

enum SimSlot {
    /// Passive-owned simulation state: never evicted while the Visionary passive lives.
    Live(Weak<Mutex<HweiSim>>),
    /// Active dead-caster relay holding pending R canvases or Signature bursts:
    /// NEVER evicted by the idle/detached cache cap; released when pending completes, Hwei respawns, or match ends.
    Relay {
        strong: Arc<Mutex<HweiSim>>,
        live: Option<Weak<Mutex<HweiSim>>>,
    },
    /// Standalone no-passive fallback cache (capped at `MAX_DETACHED_SIMS`).
    Detached(Arc<Mutex<HweiSim>>),
}

impl SimSlot {
    fn upgrade(&self) -> Option<Arc<Mutex<HweiSim>>> {
        match self {
            SimSlot::Live(w) => w.upgrade(),
            SimSlot::Relay { strong, .. } => Some(Arc::clone(strong)),
            SimSlot::Detached(a) => Some(Arc::clone(a)),
        }
    }
}

static NEXT_SID: AtomicU64 = AtomicU64::new(1);
static TOUCH_SEQ: AtomicU64 = AtomicU64::new(1);
static PENDING_RELAYS: AtomicUsize = AtomicUsize::new(0);
static SIMS: LazyLock<Mutex<HashMap<u64, SimSlot>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static LAST_PARAMS: Mutex<Option<Params>> = Mutex::new(None);

fn sync_relay_count(map: &HashMap<u64, SimSlot>) {
    let n = map.values().filter(|s| matches!(s, SimSlot::Relay { .. })).count();
    PENDING_RELAYS.store(n, Ordering::Relaxed);
}

fn pin_relay(sid: u64, arc: &Arc<Mutex<HweiSim>>) {
    let mut map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
    let live = match map.get(&sid) {
        Some(SimSlot::Live(w)) => Some(Weak::clone(w)),
        Some(SimSlot::Relay { live, .. }) => live.as_ref().map(Weak::clone),
        _ => None,
    };
    map.insert(sid, SimSlot::Relay { strong: Arc::clone(arc), live });
    sync_relay_count(&map);
}

fn release_relay(sid: u64) {
    let mut map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
    let next = match map.remove(&sid) {
        Some(SimSlot::Relay { live: Some(w), .. }) if w.strong_count() > 0 => Some(SimSlot::Live(w)),
        Some(SimSlot::Relay { .. }) => None,
        Some(SimSlot::Detached(a)) if Arc::strong_count(&a) == 1 => None,
        other => other,
    };
    if let Some(slot) = next {
        map.insert(sid, slot);
    }
    sync_relay_count(&map);
}

fn last_params() -> Params {
    LAST_PARAMS.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or_default()
}

fn sim_tag_name(sid: u64) -> String {
    format!("{SIM_TAG}{sid}")
}

fn read_sim_tag(sim: &StableSim<'_>, entity: usize) -> Option<u64> {
    let e = sim.get_entity(entity)?;
    for i in 0..e.buff_count() {
        if let Some(b) = e.buff_at(i) {
            if let Some(rest) = b.name().strip_prefix(SIM_TAG) {
                if let Ok(sid) = rest.parse::<u64>() {
                    return Some(sid);
                }
            }
        }
    }
    None
}

fn set_sim_tag(sim: &mut StableSim<'_>, entity: usize, sid: u64) {
    let want = sim_tag_name(sid);
    let existing: Vec<String> = sim
        .get_entity(entity)
        .map(|e| {
            (0..e.buff_count())
                .filter_map(|i| e.buff_at(i))
                .map(|b| b.name().to_string())
                .filter(|n| n.starts_with(SIM_TAG))
                .collect()
        })
        .unwrap_or_default();
    if existing.len() == 1 && existing[0] == want {
        return;
    }
    for old in existing {
        sim.entity_remove_buff(entity, &old);
    }
    if sim.get_entity(entity).is_some() {
        sim.add_buff(entity, &BuffV1::named(&want));
    }
}

fn prune_sims(map: &mut HashMap<u64, SimSlot>) {
    map.retain(|_, slot| match slot {
        SimSlot::Live(w) => w.strong_count() > 0,
        SimSlot::Relay { .. } | SimSlot::Detached(_) => true,
    });
    loop {
        let mut detached_count = 0usize;
        let mut oldest_idle: Option<(u64, u64)> = None;
        let mut oldest_any: Option<(u64, u64)> = None;
        for (&sid, slot) in map.iter() {
            let SimSlot::Detached(arc) = slot else { continue };
            detached_count += 1;
            let (pending, touched) = {
                let st = arc.lock().unwrap_or_else(|e| e.into_inner());
                (st.has_pending(), st.touched)
            };
            if !pending && oldest_idle.is_none_or(|(_, t)| touched < t) {
                oldest_idle = Some((sid, touched));
            }
            if oldest_any.is_none_or(|(_, t)| touched < t) {
                oldest_any = Some((sid, touched));
            }
        }
        if detached_count < MAX_DETACHED_SIMS {
            break;
        }
        let Some((victim, _)) = oldest_idle.or(oldest_any) else { break };
        map.remove(&victim);
    }
    sync_relay_count(map);
}

fn lookup_sim(sid: u64) -> Option<Arc<Mutex<HweiSim>>> {
    let map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
    map.get(&sid).and_then(SimSlot::upgrade)
}

fn ensure_sim(
    sim: &mut StableSim<'_>,
    caster: usize,
    preferred_sid: Option<u64>,
    params_override: Option<Params>,
) -> (u64, Arc<Mutex<HweiSim>>) {
    let caster_info = sim.get_entity(caster).map(|e| (e.team(), e.stat().magic_power, e.is_alive()));
    let tag_sid = read_sim_tag(sim, caster);
    let wanted_sid = preferred_sid.or(tag_sid);
    let touch = TOUCH_SEQ.fetch_add(1, Ordering::Relaxed);

    let (sid, arc) = {
        let mut map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
        prune_sims(&mut map);
        if let Some(sid) = wanted_sid {
            if let Some(arc) = map.get(&sid).and_then(SimSlot::upgrade) {
                (sid, arc)
            } else {
                let (team, ap) = caster_info.map_or((0, 0), |(t, a, _)| (t, a));
                let p = params_override.unwrap_or_else(last_params);
                let arc = Arc::new(Mutex::new(HweiSim::new(caster, team, ap, p, touch)));
                map.insert(sid, SimSlot::Detached(Arc::clone(&arc)));
                (sid, arc)
            }
        } else {
            let sid = NEXT_SID.fetch_add(1, Ordering::Relaxed);
            let (team, ap) = caster_info.map_or((0, 0), |(t, a, _)| (t, a));
            let p = params_override.unwrap_or_else(last_params);
            let arc = Arc::new(Mutex::new(HweiSim::new(caster, team, ap, p, touch)));
            map.insert(sid, SimSlot::Detached(Arc::clone(&arc)));
            (sid, arc)
        }
    };

    {
        let mut st = arc.lock().unwrap_or_else(|e| e.into_inner());
        st.caster = caster;
        if let Some((team, ap, alive)) = caster_info {
            st.team = team;
            if alive || ap > 0 {
                st.ap = ap;
            }
        }
        if let Some(p) = params_override {
            st.p = p;
        }
        st.touched = touch;
    }
    set_sim_tag(sim, caster, sid);
    (sid, arc)
}

fn arm_pulse_if_dead(sim: &mut StableSim<'_>, sid: u64, fallback_caster: usize) {
    let Some(arc) = lookup_sim(sid) else { return };
    let (live_caster, has_pending, should_arm) = {
        let mut st = arc.lock().unwrap_or_else(|e| e.into_inner());
        let c = st.caster;
        if sim.get_entity(c).is_some_and(|e| e.is_alive()) {
            st.pulse_armed = false;
            return;
        }
        let pending = st.has_pending();
        if pending && !st.pulse_armed {
            st.pulse_armed = true;
            (c, true, true)
        } else {
            (c, pending, false)
        }
    };
    if !has_pending {
        release_relay(sid);
        return;
    }
    // Pin into active-relay slot (never evicted by idle/detached cache cap)
    // so both PulseFx and independent match-tick recovery (`Relay::on_match_tick`) always locate this sid.
    pin_relay(sid, &arc);
    if !should_arm {
        return;
    }
    let target_caster = if sim.get_entity(live_caster).is_some() { live_caster } else { fallback_caster };
    let mut ok = false;
    for _ in 0..PULSE_RETRY_LIMIT {
        if sim.queue_effect(
            &format!("{ID}:pulse"),
            AttackTypeV1::Skill,
            target_caster,
            &InputTargetV1::pos(sid, 0),
            1,
        ) {
            ok = true;
            break;
        }
    }
    if !ok {
        let mut st = arc.lock().unwrap_or_else(|e| e.into_inner());
        st.pulse_armed = false;
    }
}

/// 独立存活的比赛 tick 兜底接力：彗阵亡期间若 `queue_effect` 被宿主拒收导致接力队列断开，
/// 由本比赛级回调在下一 tick 自动推进待结算画卷/落款并重新入队；对局结束时自动回收接力槽位。
pub struct Relay;

impl StableMatchHook for Relay {
    fn on_match_tick(&self, sim: &mut StableSim<'_>, _: u64) {
        if PENDING_RELAYS.load(Ordering::Relaxed) == 0 {
            return;
        }
        let mut sids: Vec<u64> = Vec::new();
        for i in 0..sim.entity_count() {
            let Some(e) = sim.entity_at(i) else { continue };
            if let Some(sid) = read_sim_tag(sim, e.id()) {
                if !sids.contains(&sid) {
                    sids.push(sid);
                }
            }
        }
        if sids.is_empty() {
            return;
        }
        let ended = sim.is_end();
        for sid in sids {
            let arc = {
                let map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
                match map.get(&sid) {
                    Some(SimSlot::Relay { strong, .. }) => Some(Arc::clone(strong)),
                    _ => None,
                }
            };
            let Some(arc) = arc else { continue };
            if ended {
                release_relay(sid);
                continue;
            }
            let (caster, has_pending, armed) = {
                let st = arc.lock().unwrap_or_else(|e| e.into_inner());
                (st.caster, st.has_pending(), st.pulse_armed)
            };
            if !has_pending || sim.get_entity(caster).is_some_and(|e| e.is_alive()) {
                release_relay(sid);
                continue;
            }
            if !armed {
                let still_pending = step_sim(sim, sid, false);
                if still_pending {
                    arm_pulse_if_dead(sim, sid, caster);
                } else {
                    release_relay(sid);
                }
            }
        }
    }
}

fn is_hard_cc(e: &StableEntity<'_, '_>) -> bool {
    (0..e.cc_count()).filter_map(|i| e.cc_at(i)).any(|c| {
        matches!(
            CcKindV1::from_code(c.kind),
            Some(
                CcKindV1::Airborne
                    | CcKindV1::Stun
                    | CcKindV1::Bind
                    | CcKindV1::ForceMove
                    | CcKindV1::Taunt
                    | CcKindV1::Fear
                    | CcKindV1::Charm
            )
        )
    })
}

fn clear_combo_marks(sim: &mut StableSim<'_>, caster: usize) {
    let old: Vec<String> = sim
        .get_entity(caster)
        .map(|e| {
            (0..e.buff_count())
                .filter_map(|i| e.buff_at(i))
                .map(|b| b.name().to_string())
                .filter(|n| n.starts_with(COMBO_TAG))
                .collect()
        })
        .unwrap_or_default();
    for name in old {
        sim.entity_remove_buff(caster, &name);
    }
}

fn ap_of(sim: &StableSim<'_>, caster: usize) -> usize {
    sim.get_entity(caster).map_or(0, |e| e.stat().magic_power)
}

fn dist(a: (u64, u64), b: (u64, u64)) -> f64 {
    ((a.0 as f64) - (b.0 as f64)).hypot((a.1 as f64) - (b.1 as f64))
}

fn magic_amount(base: usize, ratio_pct: usize, ap: usize) -> usize {
    base.saturating_add(ap.saturating_mul(ratio_pct) / 100)
}

fn enemies_in_radius(sim: &StableSim<'_>, team: usize, center: (u64, u64), r: u64) -> Vec<usize> {
    let rf = r as f64;
    let mut out = Vec::new();
    for i in 0..sim.entity_count() {
        let Some(u) = sim.entity_at(i) else { continue };
        if u.team() == team || !u.is_alive() || !u.is_targetable() {
            continue;
        }
        if u.is_tower() || matches!(u.kind(), Some(EntityKindV1::Nexus | EntityKindV1::Tower)) {
            continue;
        }
        let body = if u.radius() > 0 { u.radius() as f64 } else { BODY };
        if dist(u.pos(), center) <= rf + body {
            out.push(u.id());
        }
    }
    out
}

fn apply_non_stacking_slow(sim: &mut StableSim<'_>, target: usize, slow_pct: i64, ticks: usize) {
    let name = hw("r_slow");
    sim.entity_remove_buff(target, &name);
    let mut b = BuffV1::timed(&name, ticks);
    b.move_speed_mult = -(slow_pct as i32);
    sim.add_buff(target, &b);
}

fn detonate_canvas(sim: &mut StableSim<'_>, caster: usize, team: usize, p: &Params, c: &UltCanvas) {
    let spot = InputTargetV1::pos(c.last_pos.0, c.last_pos.1);
    sim.entity_remove_buff(c.target, &hw("r_painted"));
    sim.play_view_effect(&hw("r_burst"), caster, &spot, 0, 0, 0);
    sim.play_sfx(&hw("r_burst"), caster, &spot);
    let dmg = magic_amount(p.r_dmg, p.r_ratio, c.ap);
    for id in enemies_in_radius(sim, team, c.last_pos, p.r_r) {
        sim.deal_damage_typed(caster, id, dmg, DamageTypeV1::Ap, AttackTypeV1::Skill);
        let on = InputTargetV1::target(id);
        sim.play_view_effect(&hw("r_hit"), caster, &on, 0, 0, 0);
        sim.play_sfx(&hw("r_hit"), caster, &on);
    }
    if let Some(k) = counted("r_burst") {
        wlog(format!(
            "{} R BURST #{k} on target #{} at ({}, {}): {} magic dmg (r={})",
            head(sim, caster),
            c.target,
            c.last_pos.0,
            c.last_pos.1,
            dmg,
            p.r_r
        ));
    }
}

/// 推进该仿真下彗的全部延迟落款爆炸与附身画卷（存活期由 `on_update` 调，阵亡期由 `PulseFx` 调；同帧去重）。
fn step_sim(sim: &mut StableSim<'_>, sid: u64, from_passive: bool) -> bool {
    let Some(arc) = lookup_sim(sid) else { return false };
    let now = sim.tick();
    let (caster, team, p, ready_bursts, pulses_to_run, detonations, still_pending) = {
        let mut st = arc.lock().unwrap_or_else(|e| e.into_inner());
        if st.last_step_tick == now {
            return st.has_pending();
        }
        st.last_step_tick = now;
        if from_passive {
            st.pulse_armed = false;
        }
        let caster = st.caster;
        let team = st.team;
        let p = st.p;

        // 清理过期落款印记
        st.marks.retain(|&vid, exp| *exp > now && sim.get_entity(vid).is_some_and(|e| e.is_alive()));
        st.last_sign_tick.retain(|_, t| now.saturating_sub(*t) <= SIGN_DEDUP_T + 4);

        // 更新并收割到点落款范围爆炸
        let mut ready_bursts = Vec::new();
        let mut keep_bursts = Vec::with_capacity(st.bursts.len());
        for mut b in std::mem::take(&mut st.bursts) {
            if let Some(e) = sim.get_entity(b.victim).filter(|e| e.is_alive()) {
                b.last_pos = e.pos();
            }
            if now >= b.detonate_at {
                ready_bursts.push(b);
            } else {
                keep_bursts.push(b);
            }
        }
        st.bursts = keep_bursts;

        // 更新并收割附身画卷：存活则更新坐标并按周期脉冲，目标阵亡当帧或到期立即引爆
        let mut pulses_to_run: Vec<((u64, u64), usize, i64)> = Vec::new();
        let mut detonations = Vec::new();
        let mut keep_canvases = Vec::with_capacity(st.canvases.len());
        for mut c in std::mem::take(&mut st.canvases) {
            let live_pos = sim.get_entity(c.target).filter(|e| e.is_alive()).map(|e| e.pos());
            if let Some(pos) = live_pos {
                c.last_pos = pos;
                if now >= c.end_tick {
                    detonations.push(c);
                    continue;
                }
                if now >= c.next_pulse {
                    let denom = c.total_pulses.saturating_sub(1).max(1) as i64;
                    let k = c.pulse_k.min(c.total_pulses.saturating_sub(1)) as i64;
                    let slow = p.r_slow0 + (p.r_slow1 - p.r_slow0) * k / denom;
                    pulses_to_run.push((c.last_pos, c.ap, slow));
                    c.pulse_k += 1;
                    c.next_pulse = c.next_pulse.saturating_add(p.r_per.max(1));
                }
                keep_canvases.push(c);
            } else {
                // 目标提前阵亡：当帧立刻引爆，无任何漏窗！
                detonations.push(c);
            }
        }
        st.canvases = keep_canvases;

        (caster, team, p, ready_bursts, pulses_to_run, detonations, st.has_pending())
    };

    // 结算落款范围引爆
    for b in ready_bursts {
        let dmg = magic_amount(p.sig_dmg, p.sig_ratio, b.ap);
        let spot = InputTargetV1::pos(b.last_pos.0, b.last_pos.1);
        sim.play_view_effect(&hw("p_burst"), caster, &spot, 0, 0, 0);
        sim.play_sfx(&hw("p_burst"), caster, &spot);
        for id in enemies_in_radius(sim, team, b.last_pos, p.sig_r) {
            sim.deal_damage_typed(caster, id, dmg, DamageTypeV1::Ap, AttackTypeV1::Skill);
        }
        if let Some(k) = counted("sig_burst") {
            wlog(format!(
                "{} SIG BURST #{k} around #{} at ({}, {}): {} magic dmg (r={})",
                head(sim, caster),
                b.victim,
                b.last_pos.0,
                b.last_pos.1,
                dmg,
                p.sig_r
            ));
        }
    }

    // 结算画卷脉冲伤害与不叠加递增减速
    for (center, ap, slow) in pulses_to_run {
        let dps = magic_amount(p.r_dps, p.r_dps_r, ap);
        for id in enemies_in_radius(sim, team, center, p.r_r) {
            sim.deal_damage_typed(caster, id, dps, DamageTypeV1::Ap, AttackTypeV1::Skill);
            apply_non_stacking_slow(sim, id, slow, p.r_per);
        }
    }

    // 结算画卷引爆
    for c in detonations {
        detonate_canvas(sim, caster, team, &p, &c);
    }

    still_pending
}

// ===================== 原生效果 =====================

/// 落款（`league_hwei:sign`）：每个敌方英雄独立挂印记，4s 内再次被不同技能命中则安排范围引爆。
struct SignFx;

impl StableEffectType for SignFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        if input.kind != InputTargetKindV1::Target.code() {
            return;
        }
        let victim = input.target_id;
        let Some((v_alive, v_champ, v_pos, v_team)) =
            sim.get_entity(victim).map(|e| (e.is_alive(), e.is_champion(), e.pos(), e.team()))
        else {
            return;
        };
        if !v_champ {
            return;
        }
        let (sid, arc) = ensure_sim(sim, caster, None, None);
        let now = sim.tick();
        let caster_ap = ap_of(sim, caster);
        let caster_team = sim.get_entity(caster).map(|e| e.team());
        let action = {
            let mut st = arc.lock().unwrap_or_else(|e| e.into_inner());
            let my_team = caster_team.unwrap_or(st.team);
            if v_team == my_team {
                return;
            }
            if st.last_sign_tick.get(&victim).is_some_and(|&t| now.saturating_sub(t) < SIGN_DEDUP_T) {
                return;
            }
            let ap = if caster_ap > 0 { caster_ap } else { st.ap };
            st.last_sign_tick.insert(victim, now);
            let marked = st.marks.get(&victim).is_some_and(|&exp| exp > now);
            let (sig_at, sig_t) = (st.p.sig_at, st.p.sig_t);
            if marked {
                st.marks.remove(&victim);
                let det_at = now.saturating_add(sig_at);
                st.bursts.push(SigBurst { victim, last_pos: v_pos, detonate_at: det_at, ap });
                Some((true, sig_t))
            } else if v_alive {
                st.marks.insert(victim, now.saturating_add(sig_t));
                Some((false, sig_t))
            } else {
                None
            }
        };
        match action {
            Some((true, _)) => {
                sim.entity_remove_buff(victim, &hw("p_mark"));
                arm_pulse_if_dead(sim, sid, caster);
            }
            Some((false, sig_t)) => {
                let mark = hw("p_mark");
                sim.entity_remove_buff(victim, &mark);
                sim.add_buff(victim, &BuffV1::timed(&mark, sig_t));
            }
            None => {}
        }
    }
}

/// 没骨火（`league_hwei:qq_hp`）：按目标最大生命 `q_q_hp%` 造成真实魔法伤害（非真伤）。
struct QqHpFx;

impl StableEffectType for QqHpFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        if input.kind != InputTargetKindV1::Target.code() {
            return;
        }
        let victim = input.target_id;
        let Some((alive, max_hp)) = sim.get_entity(victim).map(|e| (e.is_alive(), e.hp().1)) else { return };
        if !alive || max_hp == 0 {
            return;
        }
        let (_, arc) = ensure_sim(sim, caster, None, None);
        let pct = arc.lock().unwrap_or_else(|e| e.into_inner()).p.q_q_hp;
        let dmg = max_hp.saturating_mul(pct) / 100;
        if dmg > 0 {
            sim.deal_damage_typed(caster, victim, dmg, DamageTypeV1::Ap, AttackTypeV1::Skill);
        }
    }
}

/// 焚心绚华绘（`league_hwei:r_attach`）：将画卷附着在命中的敌方英雄身上，由 `step_sim` 跟踪脉冲与精准引爆。
struct RattachFx;

impl StableEffectType for RattachFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        if input.kind != InputTargetKindV1::Target.code() {
            return;
        }
        let target = input.target_id;
        let Some(pos) = sim.get_entity(target).map(|e| e.pos()) else { return };
        let now = sim.tick();
        let (sid, arc) = ensure_sim(sim, caster, None, None);
        let caster_ap = ap_of(sim, caster);
        let r_t = {
            let mut st = arc.lock().unwrap_or_else(|e| e.into_inner());
            let p = st.p;
            let ap = if caster_ap > 0 { caster_ap } else { st.ap };
            let total_pulses = p.r_t.saturating_sub(1) / p.r_per.max(1);
            st.canvases.push(UltCanvas {
                target,
                last_pos: pos,
                next_pulse: now.saturating_add(p.r_per.max(1)),
                pulse_k: 0,
                total_pulses: total_pulses.max(1),
                end_tick: now.saturating_add(p.r_t),
                ap,
            });
            p.r_t
        };
        let painted = hw("r_painted");
        sim.entity_remove_buff(target, &painted);
        sim.add_buff(target, &BuffV1::timed(&painted, r_t));
        arm_pulse_if_dead(sim, sid, caster);
        if let Some(k) = counted("r_attach") {
            wlog(format!("{} R ATTACH #{k} on #{target} for {r_t}t", head(sim, caster)));
        }
    }
}

/// 悚 / R 命中后给彗自己挂上短暂连招目标标记（`league_hwei_cb:<victim_id>`），供 `HweiAi` 立刻衔接真实 Q 槽位。
struct ComboMarkFx;

impl StableEffectType for ComboMarkFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        if input.kind != InputTargetKindV1::Target.code() {
            return;
        }
        let victim = input.target_id;
        if !sim.get_entity(caster).is_some_and(|e| e.is_alive()) {
            return;
        }
        if !sim.get_entity(victim).is_some_and(|e| e.is_alive() && e.is_champion()) {
            return;
        }
        // 清掉旧的连招目标标记，保持最新命中者
        clear_combo_marks(sim, caster);
        sim.add_buff(caster, &BuffV1::timed(&format!("{COMBO_TAG}{victim}"), COMBO_WINDOW));
    }
}

/// 连招 Q 精准落点判定（`league_hwei:q_pick`）：若本次 Q 施法目标正好是 `combo_mark` 记录的英雄 A，
/// 依据 A 自身是否受硬控直接选择 QW（`q_dw`）或 QQ（`q_dq`）并直接作用于 A，避免被 `RandomTarget` 抢到另一受控敌方 B。
struct QPickFx;

impl StableEffectType for QPickFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        sim.entity_remove_buff(caster, Q_DIRECT_W);
        sim.entity_remove_buff(caster, Q_DIRECT_Q);
        if input.kind != InputTargetKindV1::Target.code() {
            return;
        }
        let target = input.target_id;
        let Some((me_team, combo_id)) = sim
            .get_entity(caster)
            .filter(|e| e.is_alive())
            .map(|e| (e.team(), combo_target_on(&e)))
        else {
            return;
        };
        if combo_id != Some(target) {
            return;
        }
        clear_combo_marks(sim, caster);
        let Some(in_cc) = sim
            .get_entity(target)
            .filter(|t| t.is_alive() && t.is_targetable() && t.is_champion() && t.team() != me_team)
            .map(|t| is_hard_cc(&t))
        else {
            return;
        };
        let flag = if in_cc { Q_DIRECT_W } else { Q_DIRECT_Q };
        sim.add_buff(caster, &BuffV1::timed(flag, 1));
    }
}

/// 彗阵亡期间的接力脉冲（`league_hwei:pulse`）：维持已挂上的 R 画卷与延迟落款爆炸直到全部结算完成。
struct PulseFx;

impl StableEffectType for PulseFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        let sid = input.x;
        if let Some(arc) = lookup_sim(sid) {
            let mut st = arc.lock().unwrap_or_else(|e| e.into_inner());
            st.pulse_armed = false;
        }
        let still_pending = step_sim(sim, sid, false);
        if still_pending {
            arm_pulse_if_dead(sim, sid, caster);
        } else {
            release_relay(sid);
        }
    }
}

// ===================== 被动 =====================

#[derive(Clone, Default)]
struct Visionary {
    p: Params,
    sid: Option<u64>,
    state: Option<Arc<Mutex<HweiSim>>>,
    me: Option<usize>,
}

impl Visionary {
    fn ensure_attached(&mut self, sim: &mut StableSim<'_>, me: usize) -> (u64, Arc<Mutex<HweiSim>>) {
        let caster_info = sim.get_entity(me).map(|e| (e.team(), e.stat().magic_power, e.is_alive()));
        let touch = TOUCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let (sid, arc) = if let (Some(sid), Some(arc)) = (self.sid, self.state.as_ref().cloned()) {
            {
                let mut st = arc.lock().unwrap_or_else(|e| e.into_inner());
                st.caster = me;
                if let Some((team, ap, alive)) = caster_info {
                    st.team = team;
                    if alive || ap > 0 {
                        st.ap = ap;
                    }
                }
                st.p = self.p;
                st.touched = touch;
            }
            {
                let mut map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
                prune_sims(&mut map);
                map.insert(sid, SimSlot::Live(Arc::downgrade(&arc)));
                sync_relay_count(&map);
            }
            (sid, arc)
        } else {
            let existing = read_sim_tag(sim, me);
            let (sid, arc) = {
                let mut map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
                prune_sims(&mut map);
                if let Some(tag_sid) = existing {
                    let arc = map.get(&tag_sid).and_then(SimSlot::upgrade).unwrap_or_else(|| {
                        let (team, ap) = caster_info.map_or((0, 0), |(t, a, _)| (t, a));
                        Arc::new(Mutex::new(HweiSim::new(me, team, ap, self.p, touch)))
                    });
                    map.insert(tag_sid, SimSlot::Live(Arc::downgrade(&arc)));
                    sync_relay_count(&map);
                    (tag_sid, arc)
                } else {
                    let sid = NEXT_SID.fetch_add(1, Ordering::Relaxed);
                    let (team, ap) = caster_info.map_or((0, 0), |(t, a, _)| (t, a));
                    let arc = Arc::new(Mutex::new(HweiSim::new(me, team, ap, self.p, touch)));
                    map.insert(sid, SimSlot::Live(Arc::downgrade(&arc)));
                    (sid, arc)
                }
            };
            {
                let mut st = arc.lock().unwrap_or_else(|e| e.into_inner());
                st.caster = me;
                if let Some((team, ap, alive)) = caster_info {
                    st.team = team;
                    if alive || ap > 0 {
                        st.ap = ap;
                    }
                }
                st.p = self.p;
                st.touched = touch;
            }
            self.sid = Some(sid);
            self.state = Some(Arc::clone(&arc));
            (sid, arc)
        };
        set_sim_tag(sim, me, sid);
        (sid, arc)
    }
}

impl StablePassive for Visionary {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
        *LAST_PARAMS.lock().unwrap_or_else(|e| e.into_inner()) = Some(self.p);
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        self.me = Some(me);
        // 复用上一条命的 sid 与被动持有的 state（保留还在场的 R 画卷与落款爆炸），并在新实体上补挂唯一 SIM_TAG
        let (sid, arc) = self.ensure_attached(sim, me);
        arc.lock().unwrap_or_else(|e| e.into_inner()).pulse_armed = false;
        if let Some(k) = counted("spawn") {
            wlog(format!("{} SPAWN #{k} (player {player}, sid {sid}): {:?}", head(sim, me), self.p));
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, me: usize) {
        self.me = Some(me);
        let (sid, _) = self.ensure_attached(sim, me);
        step_sim(sim, sid, true);
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, _: usize) {
        let Some(me) = self.me else { return };
        let (sid, _) = self.ensure_attached(sim, me);
        arm_pulse_if_dead(sim, sid, me);
    }
}

// ===================== 连招 AI（悚/R -> 灾） =====================

#[derive(Clone, Default)]
pub struct HweiAi {
    recalling: bool,
}

fn combo_target_on(me: &StableEntity<'_, '_>) -> Option<usize> {
    for i in 0..me.buff_count() {
        if let Some(b) = me.buff_at(i) {
            if let Some(rest) = b.name().strip_prefix(COMBO_TAG) {
                if let Ok(id) = rest.parse::<usize>() {
                    return Some(id);
                }
            }
        }
    }
    None
}

impl StablePlayerAi for HweiAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:combo")
    }

    fn priority(&self) -> i32 {
        AI_PRIORITY
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name == HERO
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        self.recalling = pickup::still_recalling(self.recalling, base);
        if self.recalling {
            return None;
        }
        // 不抢大招或技能 2 的施放
        if base.is_some_and(|b| b.kind == InputKindV1::Ult.code() || b.kind == InputKindV1::Skill2.code()) {
            return None;
        }
        let player = ctx.player_id();
        let target_id = {
            let sim = ctx.sim()?;
            let pl = sim.get_player(player)?;
            let me = pl.champion()?;
            if !me.is_alive() {
                return None;
            }
            let mid = me.id();
            // 必须确认 Q 槽位真正就绪（尊重真实冷却与技能急速）
            let q_ready = me.cooldown(SkillSlotV1::Skill).is_some_and(|c| c.unlocked && c.remaining == 0);
            if !q_ready {
                return None;
            }
            let vid = combo_target_on(&me)?;
            let v = sim.get_entity(vid)?;
            if !v.is_alive() || !v.is_targetable() || v.team() == me.team() || !sim.is_visible(me.team(), vid) {
                return None;
            }
            let q_range = read_sim_tag(&sim, mid)
                .and_then(lookup_sim)
                .map(|arc| arc.lock().unwrap_or_else(|e| e.into_inner()).p.q_range)
                .unwrap_or(Params::default().q_range);
            if dist(me.pos(), v.pos()) > q_range as f64 {
                return None;
            }
            vid
        };
        let cast = InputV1::action(InputKindV1::Skill, InputTargetV1::target(target_id));
        ctx.is_valid_input(&cast).then_some(cast)
    }
}

// ===================== 注册 =====================

pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (Hwei: per-target AoE Signature, magic QQ % max HP, real Q CD + combo AI, persistent R canvas) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_passive(format!("{ID}:visionary"), Visionary::default());
    module.add_native_effect(format!("{ID}:sign"), SignFx);
    module.add_native_effect(format!("{ID}:qq_hp"), QqHpFx);
    module.add_native_effect(format!("{ID}:r_attach"), RattachFx);
    module.add_native_effect(format!("{ID}:combo_mark"), ComboMarkFx);
    module.add_native_effect(format!("{ID}:q_pick"), QPickFx);
    module.add_native_effect(format!("{ID}:pulse"), PulseFx);
    module.add_player_input_ai(HweiAi::default());
    module.set_match_hook(Relay);
    host.log(LogLevel::Info, "league_hwei loaded (per-target Signature, magic QQ % max HP, real Q CD combo AI, persistent R canvas).");
}

#[cfg_attr(league_bundle, allow(dead_code))]
fn init(host: &StableHost) -> StableMod {
    let mut module = StableMod::new(ID);
    register(host, &mut module);
    module
}

#[cfg(not(league_bundle))]
declare_stable_mod!(init, requires = 10);

#[cfg(test)]
#[path = "../../league_shaco_backstab/src/summon_mock.rs"]
mod mock;

#[cfg(test)]
mod tests {
    use super::*;
    use mock::{champion, MPlayer, World};

    fn drain_pulses(w: &mut World) {
        let mut i = 0;
        while i < w.queue.len() {
            if w.queue[i].0 <= w.tick {
                let (_, name, caster, input) = w.queue.remove(i);
                if name == "league_hwei:pulse" {
                    w.sim(|sim| PulseFx.apply(sim, 0, caster, input));
                }
            } else {
                i += 1;
            }
        }
    }

    #[test]
    fn params_from_the_kit() {
        let text = include_str!("../override/league_hwei.data_champion");
        let at = text.find("\"passive_ref\": \"league_hwei:visionary\"").expect("passive in override");
        let body = &text[at..];
        let open = body.find("\"params\":").expect("params") + "\"params\":".len();
        let rest = body[open..].trim_start();
        let end = rest.find('}').expect("closing brace") + 1;
        assert_eq!(parse_params(&rest[..end]), Params::default());
    }

    #[test]
    fn signature_marks_champions_independently_and_detonates_aoe() {
        let mut w = World::default();
        let mut hw_u = champion(HERO, 0, 100_000.0, 100_000.0);
        hw_u.stat.magic_power = 100;
        let a = champion("league_jhin", 1, 140_000.0, 100_000.0);
        let b = champion("league_lux", 1, 155_000.0, 100_000.0); // within sig_r (22k) of A
        w.units = vec![hw_u, a, b];
        w.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }];

        let mut p = Visionary::default();
        p.configure("{}");
        w.sim(|sim| p.on_spawn(sim, 0, 0));

        // Hit A -> marked; hit B -> also marked (does NOT cross-detonate A!)
        w.sim(|sim| SignFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        w.sim(|sim| SignFx.apply(sim, 0, 0, InputTargetV1::target(2)));
        assert!(w.has(1, "league_hwei_p_mark"));
        assert!(w.has(2, "league_hwei_p_mark"));

        // Advance past dedup (2t), hit A again -> consumes A's mark and schedules AoE burst; B stays marked!
        for _ in 0..3 {
            w.sim(|sim| p.on_update(sim, 1, 0, 0));
            w.step();
        }
        w.sim(|sim| SignFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        assert!(!w.has(1, "league_hwei_p_mark"));
        assert!(w.has(2, "league_hwei_p_mark"));

        // Advance sig_at (30t) -> AoE magic damage hits BOTH A and nearby B
        for _ in 0..32 {
            w.sim(|sim| p.on_update(sim, 1, 0, 0));
            w.step();
        }
        assert!(w.damage.iter().any(|&(_, _, t, d, dt)| t == 1 && d == 80 && dt == DamageTypeV1::Ap.code()));
        assert!(w.damage.iter().any(|&(_, _, t, d, dt)| t == 2 && d == 80 && dt == DamageTypeV1::Ap.code()));
        assert_eq!(w.viewed("league_hwei_p_burst"), 1);
    }

    #[test]
    fn qq_percent_max_hp_deals_magic_damage() {
        let mut w = World::default();
        let hw_u = champion(HERO, 0, 100_000.0, 100_000.0);
        let mut tank = champion("league_sion", 1, 140_000.0, 100_000.0);
        (tank.hp, tank.max) = (2000, 2000);
        w.units = vec![hw_u, tank];
        let mut p = Visionary::default();
        p.configure("{}");
        w.sim(|sim| p.on_spawn(sim, 0, 0));

        w.sim(|sim| QqHpFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        assert_eq!(w.damage.len(), 1);
        assert_eq!(w.damage[0].3, 60, "3% of 2000 max HP");
        assert_eq!(w.damage[0].4, DamageTypeV1::Ap.code(), "must be Magic (Ap) damage, not Fixed");
    }

    #[test]
    fn ult_canvas_tracks_non_stacking_slow_bursts_on_early_death_and_survives_hwei_death() {
        let mut w = World::default();
        let mut hw_u = champion(HERO, 0, 100_000.0, 100_000.0);
        hw_u.stat.magic_power = 100;
        let victim = champion("league_jhin", 1, 150_000.0, 100_000.0);
        let bystander = champion("league_lux", 1, 155_000.0, 100_000.0);
        w.units = vec![hw_u, victim, bystander];
        w.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }];

        let mut p = Visionary::default();
        p.configure("{}");
        w.sim(|sim| p.on_spawn(sim, 0, 0));

        // Attach R at t=0
        w.sim(|sim| RattachFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        assert!(w.has(1, "league_hwei_r_painted"));

        // Hwei dies at t=5! Canvas must NOT falsely burst on Hwei's death; PulseFx takes over.
        for _ in 0..5 {
            w.sim(|sim| p.on_update(sim, 1, 0, 0));
            w.step();
        }
        w.units[0].hp = 0;
        w.units[0].died = Some(w.tick);
        w.sim(|sim| p.on_dead(sim, 0));
        assert_eq!(w.viewed("league_hwei_r_burst"), 0, "must not burst early when Hwei dies");

        // Victim walks far away (to 200k) and survives past first pulse (t=20) -> non-stacking slow + DPS at live pos!
        w.units[1].x = 200_000.0;
        w.units[2].x = 205_000.0;
        for _ in 0..17 {
            drain_pulses(&mut w);
            w.step();
        }
        assert_eq!(w.viewed("league_hwei_r_burst"), 0, "still alive after first pulse");
        let slow_count = w.units[1].buffs.iter().filter(|(b, _)| b.name() == "league_hwei_r_slow").count();
        assert_eq!(slow_count, 1, "r_slow never stacks");
        assert!(w.damage.iter().any(|&(_, _, t, d, _)| t == 1 && d == 20), "pulse DPS 12 + 8% of 100 AP = 20");

        // Victim dies early at t=23 (between pulses) -> bursts IMMEDIATELY on next tick at victim's live position!
        w.units[1].hp = 0;
        w.units[1].died = Some(w.tick);
        drain_pulses(&mut w);
        assert_eq!(w.viewed("league_hwei_r_burst"), 1, "instant burst on victim death even while Hwei is dead");
        assert!(
            w.damage.iter().any(|&(_, _, t, d, dt)| t == 2 && d == 165 && dt == DamageTypeV1::Ap.code()),
            "bystander near victim's live pos takes 110 + 55% of 100 AP = 165 magic burst"
        );
    }

    #[test]
    fn combo_mark_sets_and_replaces_target_tag_within_buff_cap() {
        let mut w = World::default();
        let hw_u = champion(HERO, 0, 100_000.0, 100_000.0);
        let a = champion("league_jhin", 1, 150_000.0, 100_000.0);
        let b = champion("league_lux", 1, 160_000.0, 100_000.0);
        w.units = vec![hw_u, a, b];

        w.sim(|sim| ComboMarkFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        assert!(w.has(0, "league_hwei_cb:1"));
        w.sim(|sim| ComboMarkFx.apply(sim, 0, 0, InputTargetV1::target(2)));
        assert!(!w.has(0, "league_hwei_cb:1"));
        assert!(w.has(0, "league_hwei_cb:2"));
    }

    #[test]
    fn review916_dead_hwei_late_r_and_second_sign_still_detonate() {
        // Case A: Hwei dies BEFORE in-flight R hits -> RattachFx must arm pulse and detonate after r_t ticks
        let mut w = World::default();
        let mut hw_u = champion(HERO, 0, 100_000.0, 100_000.0);
        hw_u.stat.magic_power = 100;
        let victim = champion("league_jhin", 1, 150_000.0, 100_000.0);
        w.units = vec![hw_u, victim];
        w.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }];

        let mut p = Visionary::default();
        p.configure("{}");
        w.sim(|sim| p.on_spawn(sim, 0, 0));

        // Hwei dies with no pending canvas/burst yet -> on_dead queues nothing
        w.units[0].hp = 0;
        w.units[0].died = Some(w.tick);
        w.sim(|sim| p.on_dead(sim, 0));
        assert!(w.queue.is_empty(), "nothing pending at death");

        // In-flight R lands 5 ticks later while Hwei is already dead
        for _ in 0..5 {
            w.step();
        }
        w.sim(|sim| RattachFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        assert!(w.has(1, "league_hwei_r_painted"));
        assert_eq!(w.queue.len(), 1, "RattachFx must arm dead-caster pulse relay");

        for _ in 0..190 {
            drain_pulses(&mut w);
            w.step();
        }
        assert_eq!(w.viewed("league_hwei_r_burst"), 1, "late R hit after Hwei death must detonate");
        assert!(
            w.damage.iter().any(|&(_, _, t, d, dt)| t == 1 && d == 165 && dt == DamageTypeV1::Ap.code()),
            "R burst deals 110 + 55% of 100 AP = 165"
        );

        // Case B: Hwei marks victim, dies BEFORE 2nd spell lands -> SignFx schedules SigBurst and arms pulse
        let mut w2 = World::default();
        let mut hw2 = champion(HERO, 0, 100_000.0, 100_000.0);
        hw2.stat.magic_power = 100;
        let v2 = champion("league_lux", 1, 140_000.0, 100_000.0);
        w2.units = vec![hw2, v2];
        w2.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }];
        let mut p2 = Visionary::default();
        p2.configure("{}");
        w2.sim(|sim| p2.on_spawn(sim, 0, 0));

        // First sign while alive
        w2.sim(|sim| SignFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        assert!(w2.has(1, "league_hwei_p_mark"));
        for _ in 0..3 {
            w2.sim(|sim| p2.on_update(sim, 1, 0, 0));
            w2.step();
        }
        // Hwei dies before 2nd spell hits
        w2.units[0].hp = 0;
        w2.units[0].died = Some(w2.tick);
        w2.sim(|sim| p2.on_dead(sim, 0));
        assert!(w2.queue.is_empty());

        // Queue rejects once first (verify pulse_armed recovers for retry!)
        w2.queue_ok = false;
        w2.sim(|sim| SignFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        assert!(!w2.has(1, "league_hwei_p_mark"));
        assert!(w2.queue.is_empty());

        // Retry arm_pulse_if_dead once queue accepts again (e.g. next late event) -> succeeds!
        w2.queue_ok = true;
        let sid2 = p2.sid.expect("sid");
        w2.sim(|sim| arm_pulse_if_dead(sim, sid2, 0));
        assert_eq!(w2.queue.len(), 1, "failed queue_effect must reset pulse_armed for retry");

        for _ in 0..40 {
            drain_pulses(&mut w2);
            w2.step();
        }
        assert_eq!(w2.viewed("league_hwei_p_burst"), 1, "late 2nd Sign after Hwei death must detonate");
        assert!(
            w2.damage.iter().any(|&(_, _, t, d, dt)| t == 1 && d == 80 && dt == DamageTypeV1::Ap.code()),
            "Signature burst deals 45 + 35% of 100 AP = 80"
        );
    }

    #[test]
    fn review916_cache_eviction_64_sims_keeps_sid_and_detonates() {
        // Original simulation spawns
        let mut w0 = World::default();
        let mut hw0 = champion(HERO, 0, 100_000.0, 100_000.0);
        hw0.stat.magic_power = 100;
        let foe0 = champion("league_jhin", 1, 150_000.0, 100_000.0);
        w0.units = vec![hw0, foe0];
        w0.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }];

        let mut p0 = Visionary::default();
        p0.configure(r#"{"r_dmg":150,"r_ratio":50}"#);
        w0.sim(|sim| p0.on_spawn(sim, 0, 0));
        let orig_sid = p0.sid.expect("orig sid");

        // Spawn 80 new live Hwei simulations (more than old MAX_SIMS=64) and keep them alive simultaneously
        let mut others: Vec<(World, Visionary)> = Vec::with_capacity(80);
        for _ in 0..80 {
            let mut wi = World::default();
            wi.units = vec![champion(HERO, 0, 100_000.0, 100_000.0)];
            wi.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }];
            let mut pi = Visionary::default();
            pi.configure("{}");
            wi.sim(|sim| pi.on_spawn(sim, 0, 0));
            others.push((wi, pi));
        }

        // Original simulation now lands R: sid must stay identical, single SIM_TAG, configured params kept, bursts!
        w0.sim(|sim| RattachFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        let tags: Vec<String> = w0.units[0]
            .buffs
            .iter()
            .map(|(b, _)| b.name().to_string())
            .filter(|n| n.starts_with(SIM_TAG))
            .collect();
        assert_eq!(tags, vec![sim_tag_name(orig_sid)], "entity must carry only the original sid tag");

        for _ in 0..190 {
            w0.sim(|sim| p0.on_update(sim, 1, 0, 0));
            w0.step();
        }
        assert_eq!(p0.sid, Some(orig_sid));
        assert_eq!(w0.viewed("league_hwei_r_burst"), 1, "R canvas in original sim must detonate after 80 other sims");
        assert!(
            w0.damage.iter().any(|&(_, _, t, d, _)| t == 1 && d == 200),
            "configured params (150 + 50% of 100 AP = 200) must survive 80 other sims"
        );
        drop(others);
    }

    #[test]
    fn review916_combo_q_targets_marked_a_not_ccd_b() {
        // Enemy A (#1) is marked by R (not hard-CC'd); enemy B (#2) is stunned by an ally!
        let mut w = World::default();
        w.cd_on = true;
        let hw_u = champion(HERO, 0, 100_000.0, 100_000.0);
        let a = champion("league_jhin", 1, 145_000.0, 100_000.0);
        let mut b = champion("league_lux", 1, 130_000.0, 100_000.0);
        b.ccs.push((CcV1::stun(60), 60));
        w.units = vec![hw_u, a, b];
        w.players = vec![
            MPlayer { team: 0, champion: 0, ..Default::default() },
            MPlayer { team: 1, champion: 1, ..Default::default() },
            MPlayer { team: 1, champion: 2, ..Default::default() },
        ];
        w.cds = vec![(0, [0, 0, 0, 0])];

        let mut p = Visionary::default();
        p.configure("{}");
        w.sim(|sim| p.on_spawn(sim, 0, 0));

        // R marks A -> combo_mark points at A (#1)
        w.sim(|sim| ComboMarkFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        // Q runs on A (#1): QPickFx must pick direct QQ (q_dq) on A, NOT QW (q_dw) for stunned B!
        w.sim(|sim| QPickFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        assert!(w.has(0, Q_DIRECT_Q), "un-CC'd marked A must take direct QQ path on A");
        assert!(!w.has(0, Q_DIRECT_W), "must not take QW path when A is not hard-CC'd");
        assert!(!w.has(0, "league_hwei_cb:1"), "combo mark is consumed on Q cast");

        // Now E roots A (#1) -> combo_mark points at A, A has Bind CC -> QPickFx must pick direct QW (q_dw) on A!
        w.units[1].ccs.push((CcV1::of_kind(CcKindV1::Bind, 60), 60));
        w.sim(|sim| ComboMarkFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        w.sim(|sim| QPickFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        assert!(w.has(0, Q_DIRECT_W), "CC'd marked A must take direct QW path on A");
        assert!(!w.has(0, Q_DIRECT_Q));

        // Normal Q cast with no combo mark -> neither direct flag set (falls back to normal picks)
        w.sim(|sim| QPickFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        assert!(!w.has(0, Q_DIRECT_W) && !w.has(0, Q_DIRECT_Q), "normal cast falls back to picks");
    }

    #[test]
    fn review916b_dead_relay_recovers_after_mid_flight_queue_rejection_without_double_burst() {
        let mut w = World::default();
        let mut hw_u = champion(HERO, 0, 100_000.0, 100_000.0);
        hw_u.stat.magic_power = 100;
        let victim = champion("league_jhin", 1, 150_000.0, 100_000.0);
        w.units = vec![hw_u, victim];
        w.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }];

        let mut p = Visionary::default();
        p.configure("{}");
        w.sim(|sim| p.on_spawn(sim, 0, 0));

        // Attach R, then Hwei dies -> initial pulse queued cleanly
        w.sim(|sim| RattachFx.apply(sim, 0, 0, InputTargetV1::target(1)));
        w.units[0].hp = 0;
        w.units[0].died = Some(w.tick);
        w.sim(|sim| p.on_dead(sim, 0));
        assert_eq!(w.queue.len(), 1);

        // Tick +1: first pulse executes, host rejects ALL queue_effect calls on this tick!
        w.step();
        w.queue_ok = false;
        drain_pulses(&mut w);
        assert!(w.queue.is_empty(), "queue dropped after rejection on this tick");

        // Tick +2 onward: host accepts queue_effect again, NO new spell events!
        // Independent match-tick hook (`Relay`) automatically steps and re-arms PulseFx without double bursts.
        w.queue_ok = true;
        for _ in 0..190 {
            w.step();
            drain_pulses(&mut w);
            w.sim(|sim| Relay.on_match_tick(sim, 0));
        }
        assert_eq!(w.viewed("league_hwei_r_burst"), 1, "R canvas must detonate exactly once after queue rejection");
        assert_eq!(
            w.damage.iter().filter(|&&(_, _, t, d, _)| t == 1 && d == 165).count(),
            1,
            "R burst damage must never fire twice"
        );
        // Active relay cleaned up once finished
        let sid = p.sid.expect("sid");
        let is_still_relay = matches!(
            SIMS.lock().unwrap_or_else(|e| e.into_inner()).get(&sid),
            Some(SimSlot::Relay { .. })
        );
        assert!(!is_still_relay, "completed relay must release back to Live");
    }

    #[test]
    fn review916b_65_dead_relays_are_never_evicted_by_idle_cache() {
        let mut sims: Vec<(World, Visionary)> = Vec::with_capacity(65);
        for _ in 0..65 {
            let mut w = World::default();
            let mut hw_u = champion(HERO, 0, 100_000.0, 100_000.0);
            hw_u.stat.magic_power = 100;
            let victim = champion("league_jhin", 1, 150_000.0, 100_000.0);
            w.units = vec![hw_u, victim];
            w.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }];

            let mut p = Visionary::default();
            p.configure("{}");
            w.sim(|sim| p.on_spawn(sim, 0, 0));
            w.sim(|sim| RattachFx.apply(sim, 0, 0, InputTargetV1::target(1)));
            w.units[0].hp = 0;
            w.units[0].died = Some(w.tick);
            w.sim(|sim| p.on_dead(sim, 0));
            sims.push((w, p));
        }

        // Advance every one of the 65 dead-relay sims 190 ticks: ALL 65 must detonate!
        let mut total_bursts = 0usize;
        for (w, _) in &mut sims {
            for _ in 0..190 {
                w.step();
                drain_pulses(w);
            }
            total_bursts += w.viewed("league_hwei_r_burst");
        }
        assert_eq!(total_bursts, 65, "all 65 concurrent dead-relay sims must detonate without cache eviction");
        let remaining_relays = {
            let map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
            sims.iter()
                .filter(|(_, p)| p.sid.is_some_and(|sid| matches!(map.get(&sid), Some(SimSlot::Relay { .. }))))
                .count()
        };
        assert_eq!(remaining_relays, 0, "all 65 completed relays must be released");
        drop(sims);
    }
}
