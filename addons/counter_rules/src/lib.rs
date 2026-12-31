//! 主动反击连招 / 反打断（第三层）的共享核心库：威胁雷达（[`ThreatRadar`]）、职业选手级反应延迟、
//! 不可阻挡过滤（`cc_immune`）、连按退避（[`Presses`]）与统一反击日志（`league_counter.log`）。
//!
//! 与 [`push_rules`] 一样作为纯库 crate 被各英雄附加包（`league_syndra`、`league_poppy` 等）、
//! `league_counter` 和合集 `league_addons` 共同链接。所有每局状态均存放在各被动 / AI 钩子的实例中
//! （引擎按模拟克隆），不共享全局对局状态，确保服务端预演与客户端画面严格确定性一致。

use std::collections::{BTreeMap, HashMap};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use game_places::skill_scale::sk;
use mod_api_stable::*;

/// 反击型 AI 钩子优先级：高于常规进攻连招（`league_ult_press` 100、`league_zed_mark` 110 等），
/// 低于不可覆盖的生死机制（`league_sion::zombie` 130、`league_hwei` 420、`league_renata` 1_000_000、
/// `league_unlock_guard` `i32::MAX`）。
pub const COUNTER_PRIORITY: i32 = 125;

/// 默认职业级反应延迟（tick）：2 tick ≈ 33 ms，既能干净打断鳄鱼 E（10 tick）等突进，
/// 又保留拟人延迟与对瞬发闪现/不可阻挡大招的博弈空间。
pub const DEFAULT_REACT_TICKS: usize = 2;

/// 同一反击键连续按下这么多 tick 仍未被引擎接走就进入退避，避免卡死 AI。
pub const PRESS_MAX: usize = 3;
/// 连按被挡后退避的 tick 数。
pub const BACKOFF: usize = 24;

/// 「朝保护点突进」的方向余弦阈值（约 66° 半角）：放过斜向拉扯或逃跑位移，抓住直冲或斜切贴脸。
pub const DEFAULT_CLOSING_COS: f64 = 0.40;
/// 贴脸兜底半径（大地图随 `sk()` 缩放）：在此距离内只要在靠近，即算贴脸威胁。
pub const FACE_SNAP_R: f64 = 24_000.0;

pub type Pt = (f64, f64);

pub fn dist_sq(a: Pt, b: Pt) -> f64 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    dx * dx + dy * dy
}

pub fn dist(a: Pt, b: Pt) -> f64 {
    dist_sq(a, b).sqrt()
}

pub fn unit(v: Pt) -> Option<Pt> {
    let l = (v.0 * v.0 + v.1 * v.1).sqrt();
    (l > 1.0).then_some((v.0 / l, v.1 / l))
}

/// 位移向量 `(to - from)` 与朝向目标 `(target - from)` 的方向余弦；
/// 已经在目标身上返回 `1.0`，几乎没动返回 `0.0`。
pub fn closing_cos(from: Pt, to: Pt, target: Pt) -> f64 {
    let vx = to.0 - from.0;
    let vy = to.1 - from.1;
    let vl = (vx * vx + vy * vy).sqrt();
    if vl <= 1.0 {
        return 0.0;
    }
    let tx = target.0 - from.0;
    let ty = target.1 - from.1;
    let tl = (tx * tx + ty * ty).sqrt();
    if tl <= 1.0 {
        return 1.0;
    }
    (vx * tx + vy * ty) / (vl * tl)
}

/// 这一步位移是不是正在逼近 `target`：
/// - 方向余弦 >= `min_cos`（直冲/斜切逼近），或
/// - 距离在明显缩短，且落点已进入贴脸兜底半径 `sk(FACE_SNAP_R)` 内。
pub fn is_closing(from: Pt, to: Pt, target: Pt, min_cos: f64) -> bool {
    let step = dist(from, to);
    if step <= 1.0 {
        return false;
    }
    let d0 = dist(from, target);
    let d1 = dist(to, target);
    if d1 >= d0 {
        return false;
    }
    closing_cos(from, to, target) >= min_cos || d1 <= sk(FACE_SNAP_R)
}

/// 放不出技能的控制（同 `league_ult_press` / `league_zed_mark`）。
pub const NO_CAST: [CcKindV1; 7] = [
    CcKindV1::Airborne,
    CcKindV1::Stun,
    CcKindV1::Bind,
    CcKindV1::Taunt,
    CcKindV1::Fear,
    CcKindV1::Charm,
    CcKindV1::BlockSkill,
];

/// 会让英雄无法开被动/防反光环的硬控（不含定身：定身时波比仍可开 W）。
pub const HARD_CC: [CcKindV1; 5] = [
    CcKindV1::Airborne,
    CcKindV1::Stun,
    CcKindV1::Taunt,
    CcKindV1::Fear,
    CcKindV1::Charm,
];

/// 正在播动作或被强制位移。
pub const BUSY: [CcKindV1; 2] = [CcKindV1::Animation, CcKindV1::ForceMove];

pub fn has_cc(e: &StableEntity<'_, '_>, kinds: &[CcKindV1]) -> bool {
    (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| kinds.iter().any(|k| k.code() == c.kind)))
}

pub fn can_cast(e: &StableEntity<'_, '_>) -> bool {
    e.is_alive() && !has_cc(e, &NO_CAST) && !has_cc(e, &BUSY)
}

pub fn is_hard_cc(e: &StableEntity<'_, '_>) -> bool {
    has_cc(e, &HARD_CC)
}

pub fn slot_ready(e: &StableEntity<'_, '_>, slot: SkillSlotV1) -> bool {
    e.cooldown(slot).is_some_and(|c| c.unlocked && c.remaining == 0)
}

pub fn has_buff(e: &StableEntity<'_, '_>, name: &str) -> bool {
    e.any_buff(|b| b.name() == name)
}

pub fn cc_immune(e: &StableEntity<'_, '_>) -> bool {
    e.any_buff(|b| b.cc_immune)
}

/// 别人推/拉着他走（不是他自己的突进）：同 `league_poppy` / `league_dash_cut` 的判定。
pub fn is_external_push(e: &StableEntity<'_, '_>) -> bool {
    if push_rules::force_dash_speed(e).is_some() {
        return false;
    }
    let mut fm = false;
    let mut anim = false;
    for i in 0..e.cc_count() {
        let Some(c) = e.cc_at(i) else { continue };
        if c.kind == CcKindV1::ForceMove.code() {
            fm = true;
        } else if c.kind == CcKindV1::Animation.code() {
            anim = true;
        }
    }
    fm && !anim
}

/// 一 tick 的移动算不算敌方自己的突进位移（引擎突进、`league_dashing` 逐帧位移或 `league_dashing_fm` 强制位移冲刺；
/// 排除闪现/传送和被他人击退）。
pub fn is_dash_motion(step: f64, walk: f64, marked: bool, forced: bool, external_push: bool) -> bool {
    if external_push {
        return false;
    }
    if push_rules::is_dash_step(step, walk) {
        return true;
    }
    (marked || forced) && step > walk * push_rules::DASH_WALK && step <= sk(push_rules::BLINK_MAX)
}

pub fn hp_share((hp, max): (usize, usize)) -> f64 {
    if max > 0 { hp as f64 / max as f64 } else { 1.0 }
}

pub fn entity_pos(e: &StableEntity<'_, '_>) -> Pt {
    let (x, y) = e.pos();
    (x as f64, y as f64)
}

pub fn who(sim: &StableSim<'_>, id: usize) -> String {
    sim.get_entity(id)
        .and_then(|e| e.name())
        .map_or_else(|| format!("#{id}"), |n| format!("{n}#{id}"))
}

pub fn head(sim: &StableSim<'_>, id: usize) -> String {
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

// ===================== 连按退避 =====================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressOutcome {
    /// 这一串反击连按的第一下（可以记日志并送出输入）。
    First,
    /// 连按重试中（仍送出输入，不再重复记日志）。
    Retry(usize),
    /// 连续超过 `PRESS_MAX` tick 未被接走，进入退避（本 tick 不再送出输入）。
    Backoff { first: usize, tries: usize },
}

/// 同一反击动作连按跟踪器：防止某帧被状态挡住时反复霸占输入。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Presses {
    pub kind: &'static str,
    pub first: usize,
    pub last: usize,
    pub n: usize,
    pub hold_until: usize,
}

impl Presses {
    pub fn is_backing_off(&self, tick: usize) -> bool {
        tick < self.hold_until
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn record(&mut self, kind: &'static str, tick: usize) -> PressOutcome {
        if self.kind == kind && self.n > 0 && tick == self.last + 1 {
            self.n += 1;
        } else {
            self.kind = kind;
            self.first = tick;
            self.n = 1;
        }
        self.last = tick;
        if self.n > PRESS_MAX {
            self.hold_until = tick + BACKOFF;
            PressOutcome::Backoff { first: self.first, tries: self.n - 1 }
        } else if self.n == 1 {
            PressOutcome::First
        } else {
            PressOutcome::Retry(self.n)
        }
    }
}

// ===================== 威胁雷达 =====================

/// 敌方英雄单帧采样（纯数据结构，便于离线单元测试）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoeSample {
    pub id: usize,
    pub at: Pt,
    pub radius: f64,
    pub move_speed: f64,
    pub hp_share: f64,
    pub cc_immune: bool,
    pub hard_cc: bool,
    pub dashing_marked: bool,
    pub force_dash: bool,
    pub external_push: bool,
    /// `[Skill, Skill2, Ult]` 的剩余冷却 tick（读不到时为 `None`）。
    pub cds: [Option<usize>; 3],
}

/// 雷达对单个敌方英雄的持续追踪记录。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoeTrack {
    pub id: usize,
    pub tick: usize,
    pub from: Pt,
    pub at: Pt,
    pub vel: Pt,
    pub step: f64,
    pub walk: f64,
    pub radius: f64,
    pub move_speed: f64,
    pub hp_share: f64,
    pub cc_immune: bool,
    pub hard_cc: bool,
    pub is_dashing: bool,
    /// 连续检测到突进的 tick 数（用于 `REACT_TICKS` 反应延迟门限）。
    pub dash_ticks: usize,
    /// 这一 tick 刚刚进入冷却的技能槽（0=Q/Skill, 1=W/Skill2, 2=R/Ult）。
    pub fresh_cast: Option<u8>,
    pub cds: [Option<usize>; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreatKind {
    /// 敌方正在朝保护目标突进。
    IncomingDash,
    /// 敌方已压入贴脸危险圈。
    FaceDive,
    /// 敌方刚刚在警戒圈内施放了技能（槽位 0/1/2）。
    IncomingCast(u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Threat {
    pub foe_id: usize,
    pub kind: ThreatKind,
    pub at: Pt,
    pub vel: Pt,
    pub step: f64,
    pub walk: f64,
    pub radius: f64,
    pub dist: f64,
    pub hp_share: f64,
    pub cc_immune: bool,
    pub seen_ticks: usize,
    /// 紧迫度评分（越高越优先反制）。
    pub score: f64,
}

/// 从 `StableSim` 采集所有活着的敌方英雄快照。
/// `require_visible` 为 `true` 时严格遵守视野规则（AI 不隔墙/不透隐身作弊）。
pub fn sample_foes(sim: &StableSim<'_>, my_team: usize, require_visible: bool) -> Vec<FoeSample> {
    let mut out = Vec::with_capacity(sim.champion_count());
    for i in 0..sim.champion_count() {
        let id = sim.champion_id_at(i);
        let Some(e) = sim.get_entity(id) else { continue };
        if e.team() == my_team || !e.is_alive() || !e.is_targetable() {
            continue;
        }
        if require_visible && !sim.is_visible(my_team, id) {
            continue;
        }
        out.push(FoeSample {
            id,
            at: entity_pos(&e),
            radius: e.radius() as f64,
            move_speed: e.stat().move_speed as f64,
            hp_share: hp_share(e.hp()),
            cc_immune: cc_immune(&e),
            hard_cc: is_hard_cc(&e),
            dashing_marked: push_rules::dashing_marked(&e),
            force_dash: push_rules::force_dash_speed(&e).is_some(),
            external_push: is_external_push(&e),
            cds: [
                e.cooldown(SkillSlotV1::Skill).map(|c| c.remaining),
                e.cooldown(SkillSlotV1::Skill2).map(|c| c.remaining),
                e.cooldown(SkillSlotV1::Ult).map(|c| c.remaining),
            ],
        });
    }
    out
}

/// 单英雄实例持有的威胁雷达（按模拟克隆，无跨局状态）。
#[derive(Clone, Debug, Default)]
pub struct ThreatRadar {
    last_tick: usize,
    tracks: HashMap<usize, FoeTrack>,
}

impl ThreatRadar {
    pub fn reset(&mut self) {
        self.last_tick = 0;
        self.tracks.clear();
    }

    pub fn last_tick(&self) -> usize {
        self.last_tick
    }

    pub fn track(&self, foe_id: usize) -> Option<&FoeTrack> {
        self.tracks.get(&foe_id)
    }

    pub fn tracks(&self) -> impl Iterator<Item = &FoeTrack> {
        self.tracks.values()
    }

    /// 用本帧敌方快照推进雷达状态。同一 tick 重复调用直接跳过；出现时间回跳或断档自动清零历史。
    pub fn update(&mut self, tick: usize, samples: &[FoeSample]) {
        if self.last_tick != 0 && tick == self.last_tick {
            return;
        }
        if self.last_tick != 0 && (tick < self.last_tick || tick > self.last_tick + 2) {
            self.tracks.clear();
        }
        let mut next = HashMap::with_capacity(samples.len());
        for s in samples {
            let prev = self.tracks.get(&s.id).filter(|p| p.tick + 1 == tick);
            let (from, vel, step, walk, is_dashing, dash_ticks, fresh_cast) = match prev {
                Some(p) => {
                    let vel = (s.at.0 - p.at.0, s.at.1 - p.at.1);
                    let step = (vel.0 * vel.0 + vel.1 * vel.1).sqrt();
                    let walk = s.move_speed.max(p.move_speed);
                    let dashing = is_dash_motion(step, walk, s.dashing_marked, s.force_dash, s.external_push);
                    let dt = if dashing { p.dash_ticks + 1 } else { 0 };
                    let mut cast = None;
                    // 优先记大招，其次 skill2，再 skill
                    for slot in [2usize, 1, 0] {
                        if p.cds[slot] == Some(0) && s.cds[slot].is_some_and(|r| r > 0) {
                            cast = Some(slot as u8);
                            break;
                        }
                    }
                    (p.at, vel, step, walk, dashing, dt, cast)
                }
                None => (s.at, (0.0, 0.0), 0.0, s.move_speed, false, 0, None),
            };
            next.insert(
                s.id,
                FoeTrack {
                    id: s.id,
                    tick,
                    from,
                    at: s.at,
                    vel,
                    step,
                    walk,
                    radius: s.radius,
                    move_speed: s.move_speed,
                    hp_share: s.hp_share,
                    cc_immune: s.cc_immune,
                    hard_cc: s.hard_cc,
                    is_dashing,
                    dash_ticks,
                    fresh_cast,
                    cds: s.cds,
                },
            );
        }
        self.tracks = next;
        self.last_tick = tick;
    }

    pub fn update_from_sim(&mut self, sim: &StableSim<'_>, my_team: usize, require_visible: bool) {
        let tick = sim.tick();
        if self.last_tick != 0 && tick == self.last_tick {
            return;
        }
        let samples = sample_foes(sim, my_team, require_visible);
        self.update(tick, &samples);
    }

    /// 朝 `anchor` 突进的威胁列表（按紧迫度降序）。
    /// `max_range` 是调用方已经按需 `sk()` 缩放后的技能拦截射程。
    pub fn incoming_dashes(
        &self,
        anchor: Pt,
        max_range: f64,
        react_ticks: usize,
        include_unstoppable: bool,
    ) -> Vec<Threat> {
        let min_ticks = react_ticks.max(1);
        let mut out = Vec::new();
        for f in self.tracks.values() {
            if !f.is_dashing || f.dash_ticks < min_ticks {
                continue;
            }
            if !include_unstoppable && f.cc_immune {
                continue;
            }
            let d = dist(anchor, f.at);
            if d > max_range + f.radius {
                continue;
            }
            if !is_closing(f.from, f.at, anchor, DEFAULT_CLOSING_COS) {
                continue;
            }
            let cos = closing_cos(f.from, f.at, anchor).max(0.0);
            let proximity = ((max_range + f.radius - d) / max_range.max(1.0)).clamp(0.0, 1.0);
            let score = 100.0 + proximity * 50.0 + cos * 30.0;
            out.push(Threat {
                foe_id: f.id,
                kind: ThreatKind::IncomingDash,
                at: f.at,
                vel: f.vel,
                step: f.step,
                walk: f.walk,
                radius: f.radius,
                dist: d,
                hp_share: f.hp_share,
                cc_immune: f.cc_immune,
                seen_ticks: f.dash_ticks,
                score,
            });
        }
        sort_threats(&mut out);
        out
    }

    /// 光环反位移（波比 W 等）专用查询：
    /// 1) 已经在 `aura_range + radius` 内突进（任意方向，满足 `react_inside`）；
    /// 2) 在 `approach_range + radius` 内且正朝 `anchor` 突进（满足 `react_approaching`）。
    pub fn aura_dashes(
        &self,
        anchor: Pt,
        aura_range: f64,
        approach_range: f64,
        react_inside: usize,
        react_approaching: usize,
        include_unstoppable: bool,
    ) -> Vec<Threat> {
        let min_in = react_inside.max(1);
        let min_out = react_approaching.max(1);
        let mut out = Vec::new();
        for f in self.tracks.values() {
            if !f.is_dashing {
                continue;
            }
            if !include_unstoppable && f.cc_immune {
                continue;
            }
            let d = dist(anchor, f.at);
            let inside = d <= aura_range + f.radius && f.dash_ticks >= min_in;
            let approaching = !inside
                && d <= approach_range + f.radius
                && f.dash_ticks >= min_out
                && is_closing(f.from, f.at, anchor, DEFAULT_CLOSING_COS);
            if !inside && !approaching {
                continue;
            }
            let score = if inside { 200.0 - d * 0.001 } else { 140.0 - d * 0.001 };
            out.push(Threat {
                foe_id: f.id,
                kind: ThreatKind::IncomingDash,
                at: f.at,
                vel: f.vel,
                step: f.step,
                walk: f.walk,
                radius: f.radius,
                dist: d,
                hp_share: f.hp_share,
                cc_immune: f.cc_immune,
                seen_ticks: f.dash_ticks,
                score,
            });
        }
        sort_threats(&mut out);
        out
    }

    /// 贴脸危险威胁（已冲到脸上且未被硬控）：用于鳄鱼闪现贴脸、慢速近身等兜底自保。
    pub fn face_dives(&self, anchor: Pt, danger_range: f64, include_unstoppable: bool) -> Vec<Threat> {
        let mut out = Vec::new();
        for f in self.tracks.values() {
            if f.hard_cc {
                continue;
            }
            if !include_unstoppable && f.cc_immune {
                continue;
            }
            let d = dist(anchor, f.at);
            if d > danger_range + f.radius {
                continue;
            }
            // 已经贴得很近，或正在靠近
            let tight = d <= danger_range * 0.85 + f.radius;
            if !tight && !is_closing(f.from, f.at, anchor, 0.25) {
                continue;
            }
            let score = 60.0 + ((danger_range + f.radius - d) / danger_range.max(1.0)).clamp(0.0, 1.0) * 35.0;
            out.push(Threat {
                foe_id: f.id,
                kind: ThreatKind::FaceDive,
                at: f.at,
                vel: f.vel,
                step: f.step,
                walk: f.walk,
                radius: f.radius,
                dist: d,
                hp_share: f.hp_share,
                cc_immune: f.cc_immune,
                seen_ticks: f.dash_ticks.max(1),
                score,
            });
        }
        sort_threats(&mut out);
        out
    }

    /// 警戒圈内本帧刚刚起手的敌方技能（Phase 1 格挡/法盾基础接口）。
    pub fn incoming_casts(&self, anchor: Pt, watch_range: f64) -> Vec<Threat> {
        let mut out = Vec::new();
        for f in self.tracks.values() {
            let Some(slot) = f.fresh_cast else { continue };
            let d = dist(anchor, f.at);
            if d > watch_range + f.radius {
                continue;
            }
            let bonus = match slot {
                2 => 40.0,
                1 => 20.0,
                _ => 10.0,
            };
            let score = 50.0 + bonus - d * 0.0005;
            out.push(Threat {
                foe_id: f.id,
                kind: ThreatKind::IncomingCast(slot),
                at: f.at,
                vel: f.vel,
                step: f.step,
                walk: f.walk,
                radius: f.radius,
                dist: d,
                hp_share: f.hp_share,
                cc_immune: f.cc_immune,
                seen_ticks: 1,
                score,
            });
        }
        sort_threats(&mut out);
        out
    }

    /// 留技能纪律查询：`watch_range` 内是否存在未被硬控的活体敌方英雄正在威胁 `anchor`。
    pub fn live_threat_within(&self, anchor: Pt, watch_range: f64) -> bool {
        self.tracks.values().any(|f| !f.hard_cc && dist(anchor, f.at) <= watch_range + f.radius)
    }
}

fn sort_threats(v: &mut [Threat]) {
    v.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.dist.total_cmp(&b.dist))
            .then_with(|| a.foe_id.cmp(&b.foe_id))
    });
}

// ===================== 统一反击日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
static COUNTS: Mutex<BTreeMap<&'static str, usize>> = Mutex::new(BTreeMap::new());

const LOG_FIRST: usize = 40;
const LOG_EVERY: usize = 100;

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_COUNTER_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_counter.log");
        }
    }
    PathBuf::from("league_counter.log")
}

pub static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

pub fn wlog(msg: impl AsRef<str>) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = LOG_FILE.lock().unwrap_or_else(|e| e.into_inner());
    if file.is_none() {
        *file = OpenOptions::new().create(true).append(true).open(&*LOG_PATH).ok();
    }
    if let Some(f) = file.as_mut() {
        let _ = f.write_all(format!("{}\n", msg.as_ref()).as_bytes());
    }
}

/// 初始化 `league_counter.log`：轮转旧日志到 `.prev.log` 并写入启动头（由 `league_counter::register` 调用）。
pub fn init_log(header: impl AsRef<str>) {
    {
        let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        *LOG_FILE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    }
    COUNTS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    wlog(header);
}

pub fn counted(kind: &'static str) -> Option<usize> {
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.entry(kind).or_insert(0);
    *n += 1;
    (*n <= LOG_FIRST || *n % LOG_EVERY == 0).then_some(*n)
}

/// 限频写入一条反击事件到 `league_counter.log`。
pub fn log_event(kind: &'static str, msg: impl AsRef<str>) {
    if let Some(k) = counted(kind) {
        wlog(format!("{} #{k}", msg.as_ref()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: usize, at: Pt) -> FoeSample {
        FoeSample {
            id,
            at,
            radius: 6_000.0,
            move_speed: 1_000.0,
            hp_share: 1.0,
            cc_immune: false,
            hard_cc: false,
            dashing_marked: false,
            force_dash: false,
            external_push: false,
            cds: [Some(0), Some(0), Some(0)],
        }
    }

    #[test]
    fn detects_renekton_dash_after_pro_reaction_delay() {
        let mut radar = ThreatRadar::default();
        let syndra = (0.0, 0.0);
        // 鳄鱼 E 速度 4000/tick，朝辛德拉直冲
        radar.update(10, &[sample(1, (56_000.0, 0.0))]);
        assert!(radar.incoming_dashes(syndra, 70_000.0, DEFAULT_REACT_TICKS, false).is_empty());

        // 第 1 tick 冲刺：仅看到 1 tick，职业选手反应延迟 (2 tick) 尚未放行
        radar.update(11, &[sample(1, (52_000.0, 0.0))]);
        assert!(radar.incoming_dashes(syndra, 70_000.0, DEFAULT_REACT_TICKS, false).is_empty());
        assert_eq!(radar.incoming_dashes(syndra, 70_000.0, 1, false).len(), 1);

        // 第 2 tick 冲刺：满足 2 tick 反应延迟，确认反击！
        radar.update(12, &[sample(1, (48_000.0, 0.0))]);
        let threats = radar.incoming_dashes(syndra, 70_000.0, DEFAULT_REACT_TICKS, false);
        assert_eq!(threats.len(), 1);
        assert_eq!(threats[0].foe_id, 1);
        assert_eq!(threats[0].kind, ThreatKind::IncomingDash);
        assert_eq!(threats[0].seen_ticks, 2);
    }

    #[test]
    fn ignores_walkers_blinks_retreating_dashes_external_pushes_and_unstoppables() {
        let mut radar = ThreatRadar::default();
        let anchor = (0.0, 0.0);
        let init = [
            // 1: 后期高移速走路（走 2400，自身移速 2000）
            FoeSample { move_speed: 2_000.0, ..sample(1, (40_000.0, 0.0)) },
            // 2: 闪现（一帧跳 35000 > BLINK_MAX）
            sample(2, (60_000.0, 0.0)),
            // 3: 远离逃跑的突进
            sample(3, (30_000.0, 0.0)),
            // 4: 被队友推过来（external_push）
            FoeSample { external_push: true, ..sample(4, (45_000.0, 0.0)) },
            // 5: 墨菲特/奥拉夫不可阻挡大招（cc_immune）
            FoeSample { cc_immune: true, ..sample(5, (50_000.0, 0.0)) },
        ];
        radar.update(100, &init);
        for step_idx in 1..=2 {
            let k = step_idx as f64;
            let frame = [
                FoeSample { move_speed: 2_000.0, ..sample(1, (40_000.0 - 2_400.0 * k, 0.0)) },
                sample(2, (60_000.0 - 35_000.0 * k, 0.0)),
                sample(3, (30_000.0 + 4_000.0 * k, 0.0)),
                FoeSample { external_push: true, ..sample(4, (45_000.0 - 4_000.0 * k, 0.0)) },
                FoeSample { cc_immune: true, ..sample(5, (50_000.0 - 4_000.0 * k, 0.0)) },
            ];
            radar.update(100 + step_idx, &frame);
        }
        // 默认不反击不可阻挡目标，以上 5 种全部忽略
        assert!(radar.incoming_dashes(anchor, 70_000.0, DEFAULT_REACT_TICKS, false).is_empty());
        // 如果调用方显式允许不可阻挡（如位移自保类英雄），可查到 #5
        let with_unstoppable = radar.incoming_dashes(anchor, 70_000.0, DEFAULT_REACT_TICKS, true);
        assert_eq!(with_unstoppable.len(), 1);
        assert_eq!(with_unstoppable[0].foe_id, 5);
    }

    #[test]
    fn detects_kalista_marked_hop_inside_poppy_aura() {
        let mut radar = ThreatRadar::default();
        let poppy = (0.0, 0.0);
        // 卡莉丝塔横跳：每帧 2000（低于 DASH_STEP 2200），但挂了 league_dashing
        radar.update(50, &[FoeSample { dashing_marked: true, ..sample(7, (25_000.0, 0.0)) }]);
        radar.update(51, &[FoeSample { dashing_marked: true, ..sample(7, (25_000.0, 2_000.0)) }]);
        let hit = radar.aura_dashes(poppy, 35_000.0, 52_000.0, 1, 2, false);
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].foe_id, 7);
    }

    #[test]
    fn detects_approaching_dash_for_aura_anticipation() {
        let mut radar = ThreatRadar::default();
        let poppy = (0.0, 0.0);
        // 鳄鱼在波比 W 外沿 46000 处起手 E 冲向波比
        radar.update(20, &[sample(3, (50_000.0, 0.0))]);
        radar.update(21, &[sample(3, (46_000.0, 0.0))]);
        assert!(radar.aura_dashes(poppy, 35_000.0, 52_000.0, 1, 2, false).is_empty());
        radar.update(22, &[sample(3, (42_000.0, 0.0))]);
        let hit = radar.aura_dashes(poppy, 35_000.0, 52_000.0, 1, 2, false);
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].foe_id, 3);
    }

    #[test]
    fn detects_fresh_enemy_cast_and_prioritizes_ult() {
        let mut radar = ThreatRadar::default();
        radar.update(30, &[sample(9, (40_000.0, 0.0))]);
        radar.update(
            31,
            &[FoeSample { cds: [Some(0), Some(0), Some(3600)], ..sample(9, (40_000.0, 0.0)) }],
        );
        let casts = radar.incoming_casts((0.0, 0.0), 60_000.0);
        assert_eq!(casts.len(), 1);
        assert_eq!(casts[0].kind, ThreatKind::IncomingCast(2));
    }

    #[test]
    fn presses_backoff_after_press_max() {
        let mut p = Presses::default();
        assert_eq!(p.record("syndra_eq", 10), PressOutcome::First);
        assert_eq!(p.record("syndra_eq", 11), PressOutcome::Retry(2));
        assert_eq!(p.record("syndra_eq", 12), PressOutcome::Retry(3));
        assert_eq!(p.record("syndra_eq", 13), PressOutcome::Backoff { first: 10, tries: 3 });
        assert!(p.is_backing_off(13 + BACKOFF - 1));
        assert!(!p.is_backing_off(13 + BACKOFF));
    }

    #[test]
    fn live_threat_within_ignores_hard_cc_enemies() {
        let mut radar = ThreatRadar::default();
        radar.update(1, &[FoeSample { hard_cc: true, ..sample(1, (30_000.0, 0.0)) }]);
        assert!(!radar.live_threat_within((0.0, 0.0), 65_000.0));
        radar.update(2, &[FoeSample { hard_cc: false, ..sample(1, (30_000.0, 0.0)) }]);
        assert!(radar.live_threat_within((0.0, 0.0), 65_000.0));
    }
}
