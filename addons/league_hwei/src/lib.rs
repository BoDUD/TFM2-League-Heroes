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
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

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
const COMBO_WINDOW: usize = 24;
const SIGN_DEDUP_T: usize = 2;
const MAX_SIMS: usize = 64;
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
    fn new(caster: usize, team: usize, p: Params, touched: u64) -> Self {
        Self {
            caster,
            team,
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

static NEXT_SID: AtomicU64 = AtomicU64::new(1);
static TOUCH_SEQ: AtomicU64 = AtomicU64::new(1);
static SIMS: LazyLock<Mutex<HashMap<u64, HweiSim>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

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

fn ensure_sim(sim: &mut StableSim<'_>, caster: usize, params_override: Option<Params>) -> u64 {
    let team = sim.get_entity(caster).map_or(0, |e| e.team());
    let mut map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
    let touch = TOUCH_SEQ.fetch_add(1, Ordering::Relaxed);
    if let Some(sid) = read_sim_tag(sim, caster) {
        if let Some(st) = map.get_mut(&sid) {
            st.caster = caster;
            st.team = team;
            if let Some(p) = params_override {
                st.p = p;
            }
            st.touched = touch;
            return sid;
        }
    }
    let sid = NEXT_SID.fetch_add(1, Ordering::Relaxed);
    if map.len() >= MAX_SIMS {
        if let Some((&oldest, _)) = map.iter().min_by_key(|(_, v)| v.touched) {
            map.remove(&oldest);
        }
    }
    let p = params_override.unwrap_or_default();
    map.insert(sid, HweiSim::new(caster, team, p, touch));
    drop(map);
    sim.add_buff(caster, &BuffV1::named(&sim_tag_name(sid)));
    sid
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
    let now = sim.tick();
    let (caster, team, p, ready_bursts, pulses_to_run, detonations, still_pending) = {
        let mut map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(st) = map.get_mut(&sid) else { return false };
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
        let my_team = sim.get_entity(caster).map_or(usize::MAX, |e| e.team());
        if !v_champ || v_team == my_team {
            return;
        }
        let now = sim.tick();
        let sid = ensure_sim(sim, caster, None);
        let ap = ap_of(sim, caster);
        let action = {
            let mut map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
            let Some(st) = map.get_mut(&sid) else { return };
            if st.last_sign_tick.get(&victim).is_some_and(|&t| now.saturating_sub(t) < SIGN_DEDUP_T) {
                return;
            }
            st.last_sign_tick.insert(victim, now);
            let marked = st.marks.get(&victim).is_some_and(|&exp| exp > now);
            if marked {
                st.marks.remove(&victim);
                let det_at = now.saturating_add(st.p.sig_at);
                st.bursts.push(SigBurst { victim, last_pos: v_pos, detonate_at: det_at, ap });
                Some((true, st.p.sig_t))
            } else if v_alive {
                st.marks.insert(victim, now.saturating_add(st.p.sig_t));
                Some((false, st.p.sig_t))
            } else {
                None
            }
        };
        match action {
            Some((true, _)) => {
                sim.entity_remove_buff(victim, &hw("p_mark"));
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
        let sid = ensure_sim(sim, caster, None);
        let pct = SIMS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&sid)
            .map_or(Params::default().q_q_hp, |s| s.p.q_q_hp);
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
        let sid = ensure_sim(sim, caster, None);
        let ap = ap_of(sim, caster);
        let r_t = {
            let mut map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
            let Some(st) = map.get_mut(&sid) else { return };
            let p = st.p;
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
        sim.add_buff(caster, &BuffV1::timed(&format!("{COMBO_TAG}{victim}"), COMBO_WINDOW));
    }
}

/// 彗阵亡期间的接力脉冲（`league_hwei:pulse`）：维持已挂上的 R 画卷与延迟落款爆炸直到全部结算完成。
struct PulseFx;

impl StableEffectType for PulseFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        let sid = input.x;
        let still_pending = step_sim(sim, sid, false);
        let alive = sim.get_entity(caster).is_some_and(|e| e.is_alive());
        if still_pending && !alive {
            sim.queue_effect(&format!("{ID}:pulse"), AttackTypeV1::Skill, caster, &InputTargetV1::pos(sid, 0), 1);
        } else {
            let mut map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut(&sid) {
                st.pulse_armed = false;
            }
        }
    }
}

// ===================== 被动 =====================

#[derive(Clone, Default)]
struct Visionary {
    p: Params,
    sid: Option<u64>,
    me: Option<usize>,
}

impl StablePassive for Visionary {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        self.me = Some(me);
        // 复用上一条命的 sid（保留还在场的 R 画卷与落款爆炸），并在新实体上补挂 SIM_TAG
        let sid = if let Some(old_sid) = self.sid {
            let mut map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut(&old_sid) {
                st.caster = me;
                st.team = sim.get_entity(me).map_or(st.team, |e| e.team());
                st.p = self.p;
                st.pulse_armed = false;
                st.touched = TOUCH_SEQ.fetch_add(1, Ordering::Relaxed);
                drop(map);
                sim.add_buff(me, &BuffV1::named(&sim_tag_name(old_sid)));
                old_sid
            } else {
                drop(map);
                ensure_sim(sim, me, Some(self.p))
            }
        } else {
            ensure_sim(sim, me, Some(self.p))
        };
        self.sid = Some(sid);
        if let Some(k) = counted("spawn") {
            wlog(format!("{} SPAWN #{k} (player {player}, sid {sid}): {:?}", head(sim, me), self.p));
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, me: usize) {
        self.me = Some(me);
        let sid = match self.sid {
            Some(s) => s,
            None => {
                let s = ensure_sim(sim, me, Some(self.p));
                self.sid = Some(s);
                s
            }
        };
        step_sim(sim, sid, true);
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, _: usize) {
        let (Some(sid), Some(me)) = (self.sid, self.me) else { return };
        let arm = {
            let mut map = SIMS.lock().unwrap_or_else(|e| e.into_inner());
            let Some(st) = map.get_mut(&sid) else { return };
            if st.has_pending() && !st.pulse_armed {
                st.pulse_armed = true;
                true
            } else {
                false
            }
        };
        if arm {
            sim.queue_effect(&format!("{ID}:pulse"), AttackTypeV1::Skill, me, &InputTargetV1::pos(sid, 0), 1);
        }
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
                .and_then(|sid| SIMS.lock().unwrap_or_else(|e| e.into_inner()).get(&sid).map(|s| s.p.q_range))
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
    module.add_native_effect(format!("{ID}:pulse"), PulseFx);
    module.add_player_input_ai(HweiAi::default());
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
}
