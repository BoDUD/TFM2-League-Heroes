//! 纯主包英雄的连招 AI 钩子（不改主包英雄数据，与墨菲特 R 同属 `league_ult_aim`）：
//!
//! - **洛 `league_ult_aim:rakan_combo`**（Codex P1-09）：
//!   1. 优先 E 救受控/残血队友；
//!   2. 进场（W / R）前检查撤离退路（`85_000` 内是否有可达队友），无队友可回且非残血收割时降低深入敌阵意愿；
//!   3. R 魅惑期间等剩余魅惑 ≤ `32` tick 再衔接 W 击飞，避免击飞与魅惑重叠加控；
//!   4. W 落地打完且身处敌阵（或血量 < 65%）且 E 就绪、身后有安全队友 → E 撤回队友身边。
//! - **泽拉斯 `league_ult_aim:xerath_combo`**（Codex P2-14）：
//!   1. E（技能二，会被小兵挡）出手前检测弹道连线上是否有非英雄单位遮挡：被挡时优先改投无遮挡的敌方英雄，
//!      或改放可穿透小兵的 Q（技能一），避免白白把 10s 冷却的控制技能打在兵线上（贴脸防突进除外）；
//!   2. E 实际眩晕敌方英雄（`league_xerath_e_stun` 或 `Stun`）后，锁定 Q（技能一）瞄准该受控英雄（或 Q 冷却时锁定普攻追伤），
//!      不中断 R 引导（`league_xerath_r_chan`）。
//! - **莫甘娜 `league_ult_aim:morgana_combo`**（Codex P2-15）：
//!   1. 保留并优先 E（黑暗之盾）救受控/残血队友，以及开 R 贴脸时自保防断链；
//!   2. Q 禁锢命中且目标本就处在 R 射程（`45_000`）内且自身安全时立即衔接 R（覆盖 3 秒禁锢窗口）；
//!      禁止残血/以少打多/塔下强开 R；
//!   3. R 锁链（`league_morgana_r_chain`）持续期间且自身安全时，若目标接近断链边缘则微调跟进维持二段眩晕。
//! - **艾希 `league_ult_aim:ashe_combo`**（Codex P2-22）：
//!   1. 禁止普攻射程（`60_000`）外提前空开 Q（射手的专注），远距离 R 命中时优先先 W（万箭齐发）或安全前压，
//!      等目标进入普攻射程后再开 Q 打满 4 秒强化普攻；
//!   2. 近距离 R 眩晕敌方英雄且在普攻射程内时立即开 Q 并集火该目标；
//!   3. 绝不为追远距离 R 箭而盲目越敌方防御塔。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{head, wlog, ID};

pub const PRIORITY: i32 = 110;
pub const AWAY: f64 = 10_000.0;
pub const TOWER_REACH: f64 = 75_000.0;

pub type Pt = (f64, f64);

pub fn dist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

const STOP: [CcKindV1; 9] = [
    CcKindV1::Airborne,
    CcKindV1::Stun,
    CcKindV1::Bind,
    CcKindV1::Taunt,
    CcKindV1::Fear,
    CcKindV1::Charm,
    CcKindV1::BlockSkill,
    CcKindV1::Animation,
    CcKindV1::ForceMove,
];

const HARD_CC: [CcKindV1; 6] = [
    CcKindV1::Airborne,
    CcKindV1::Stun,
    CcKindV1::Bind,
    CcKindV1::Taunt,
    CcKindV1::Fear,
    CcKindV1::Charm,
];

fn ready(e: &StableEntity<'_, '_>, slot: SkillSlotV1) -> bool {
    e.cooldown(slot).is_some_and(|c| c.unlocked && (c.remaining == 0 || c.charges > 0))
}

fn buff_left(e: &StableEntity<'_, '_>, name: &str) -> usize {
    (0..e.buff_count())
        .filter_map(|i| e.buff_at(i))
        .filter(|b| b.name() == name)
        .map(|b| b.duration_tick)
        .max()
        .unwrap_or(0)
}

fn cc_left(e: &StableEntity<'_, '_>, kind: CcKindV1) -> u64 {
    (0..e.cc_count())
        .filter_map(|i| e.cc_at(i))
        .filter(|c| c.kind == kind.code())
        .map(|c| c.tick)
        .max()
        .unwrap_or(0)
}

fn any_hard_cc(e: &StableEntity<'_, '_>) -> bool {
    (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| HARD_CC.iter().any(|k| k.code() == c.kind)))
}

fn stopped(e: &StableEntity<'_, '_>) -> bool {
    !e.is_alive() || (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| STOP.iter().any(|k| k.code() == c.kind)))
}

fn walking_away(base: Option<InputV1>, me: Pt, to: Pt) -> bool {
    base.is_some_and(|b| {
        b.kind == InputKindV1::Move.code() && dist((b.x as f64, b.y as f64), to) > dist(me, to) + AWAY
    })
}

// =========================================================================
// 1. 洛（Rakan）— P1-09
// =========================================================================

pub const RAKAN: &str = "league_rakan";
pub const RAKAN_E_REACH: f64 = 90_000.0;
pub const RAKAN_E_XAYAH_REACH: f64 = 130_000.0;
/// 与主包 `league_rakan.data_champion` 中 E 技能由近到远的分档 `RandomTarget` 严格一致：
/// 先 90_000 内被控队友 -> 25_000 内队友 -> 50_000 内队友 -> 90_000 内队友 -> （带 `league_xayah_duo`）130_000 内霞。
pub const RAKAN_E_TIERS: [f64; 3] = [25_000.0, 50_000.0, 90_000.0];
pub const RAKAN_W_RANGE: f64 = 45_000.0;
pub const RAKAN_R_RANGE: f64 = 50_000.0;
pub const RAKAN_R_ON: &str = "league_rakan_r_on";
pub const RAKAN_R_FAST: &str = "league_rakan_r_fast";
pub const RAKAN_XAYAH_DUO: &str = "league_xayah_duo";
pub const RAKAN_XAYAH: &str = "league_xayah";
/// W 突进约 24 tick，`league_xayah_duo` 剩余时长需足以覆盖落地后按出 E。
pub const RAKAN_DUO_MIN_TICKS: usize = 25;
pub const RAKAN_W_CHAIN_LEFT: u64 = 32;
pub const RAKAN_W_OVERLAP: u64 = 42;
pub const RAKAN_ALLY_DANGER_HP: f64 = 0.40;
pub const RAKAN_RETREAT_HP: f64 = 0.65;
pub const RAKAN_SOLO_ABORT_HP: f64 = 0.75;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RakanAlly {
    pub id: usize,
    pub at: Pt,
    pub hp: f64,
    pub in_cc: bool,
    pub is_xayah: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RakanFoe {
    pub id: usize,
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub charm_left: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RakanMe {
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub e_ready: bool,
    pub w_ready: bool,
    pub r_ready: bool,
    pub r_active: bool,
    pub xayah_duo: bool,
}

pub fn rakan_e_reach_for(me: &RakanMe, ally: &RakanAlly) -> f64 {
    // 130_000 延长距离仅在洛身上实际带有有效的 `league_xayah_duo` 标记且目标队友是霞时成立
    if me.xayah_duo && ally.is_xayah {
        sk(RAKAN_E_XAYAH_REACH)
    } else {
        sk(RAKAN_E_REACH)
    }
}

/// 模拟 `league_rakan.data_champion` 中 E 的真实分档目标池：
/// 实际按下 E 时引擎只会在命中的**第一个非空档位**里随机选人，绝不会越过近处的 25_000 档去飞 70_000 外的队友。
pub fn rakan_e_actual_pool<'a>(from: Pt, me: &RakanMe, allies: &'a [RakanAlly]) -> Vec<&'a RakanAlly> {
    let r90 = sk(RAKAN_E_REACH);
    let cc_pool: Vec<&RakanAlly> = allies.iter().filter(|a| a.in_cc && dist(from, a.at) <= r90).collect();
    if !cc_pool.is_empty() {
        return cc_pool;
    }
    for &tier_r in &RAKAN_E_TIERS {
        let r = sk(tier_r);
        let pool: Vec<&RakanAlly> = allies.iter().filter(|a| dist(from, a.at) <= r).collect();
        if !pool.is_empty() {
            return pool;
        }
    }
    if me.xayah_duo {
        let r130 = sk(RAKAN_E_XAYAH_REACH);
        return allies.iter().filter(|a| dist(from, a.at) <= r130).collect();
    }
    Vec::new()
}

/// 检查从 `from` 按下 E 时，实际命中的第一档目标池是否**全部**处于安全位置（威胁严格小于 `from_threat`）。
pub fn rakan_e_pool_safe(
    from: Pt,
    from_threat: usize,
    me: &RakanMe,
    foes: &[RakanFoe],
    allies: &[RakanAlly],
    towers: &[Pt],
) -> bool {
    if !me.e_ready {
        return false;
    }
    let pool = rakan_e_actual_pool(from, me, allies);
    if pool.is_empty() {
        return false;
    }
    pool.iter().all(|a| {
        if a.hp < 0.30 || towers.iter().any(|&tw| dist(tw, a.at) <= TOWER_REACH) {
            return false;
        }
        let ally_threat = foes.iter().filter(|f| dist(a.at, f.at) <= 35_000.0).count();
        ally_threat < from_threat.max(1)
    })
}

/// 从**预计落点 `landing`**检查是否真的存在可用退路：
/// 1. 必须 E 当前就绪；
/// 2. 按 E 真实分档目标池（`rakan_e_actual_pool`）算出按下 E 实际会飞向哪一档队友，
///    绝不因为远处有安全队友 B（70_000）而忽略近处会被 E 优先选中的被围队友 A（10_000）；
/// 3. 该实际档位内的候选队友均未在敌方塔下、血量健康、且所在位置威胁**严格低于**落点。
pub fn rakan_has_return_from(
    landing: Pt,
    me: &RakanMe,
    foes: &[RakanFoe],
    allies: &[RakanAlly],
    towers: &[Pt],
) -> bool {
    let landing_threat = foes.iter().filter(|f| dist(landing, f.at) <= 40_000.0).count();
    rakan_e_pool_safe(landing, landing_threat, me, foes, allies, towers)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RakanWant {
    E,
    W(Option<usize>),
    R(Option<usize>),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RakanCall {
    PressE(&'static str),
    PressW(usize, &'static str),
    BackOff(Pt, &'static str),
}

pub fn rakan_decide(
    me: &RakanMe,
    foes: &[RakanFoe],
    allies: &[RakanAlly],
    towers: &[Pt],
    want: RakanWant,
) -> Option<RakanCall> {
    let w_reach = sk(RAKAN_W_RANGE);

    // 1. 队友被控或残血遇险 -> 优先 E 飞过去救人（绝不因想进场而放弃救队友）
    if me.e_ready {
        let rescue = allies.iter().any(|a| {
            dist(me.at, a.at) <= rakan_e_reach_for(me, a)
                && (a.in_cc || (a.hp < RAKAN_ALLY_DANGER_HP && foes.iter().any(|f| dist(a.at, f.at) <= 45_000.0)))
        });
        if rescue {
            if !matches!(want, RakanWant::E) {
                return Some(RakanCall::PressE("E rescue CC'd or low-HP ally"));
            }
            return None;
        }
    }

    // 2. R 魅惑进行中：等剩余魅惑 <= 32 tick 再接 W 击飞，避免击飞与魅惑大幅重叠
    if me.r_active && me.w_ready {
        if let Some(charmed) = foes
            .iter()
            .filter(|f| f.charm_left > 0 && dist(me.at, f.at) <= w_reach + me.r + f.r)
            .min_by_key(|f| f.charm_left)
        {
            if charmed.charm_left <= RAKAN_W_CHAIN_LEFT {
                if !matches!(want, RakanWant::W(Some(id)) if id == charmed.id) {
                    return Some(RakanCall::PressW(charmed.id, "R charm -> W knockup seamless chain"));
                }
                return None;
            }
            if matches!(want, RakanWant::W(_)) && charmed.charm_left >= RAKAN_W_OVERLAP {
                return Some(RakanCall::BackOff(me.at, "delay W slightly to avoid overlapping R charm"));
            }
        }
    }

    // 3. 进场打完 W（W 已进冷却）且身陷敌阵/血量偏低，且 E 就绪：
    //    - 实际会被 E 选中的第一档候选池全部安全 -> 主动 E 返回撤离；
    //    - 候选池非空但不安全（会飞向被围/塔下队友，且第 1 步已确认无紧急救援），而基础 AI 想按 E ->
    //      主动返回 BackOff 替换危险 E；若候选池为空则保留基础 AI 的 E 自盾（180 tick 护盾）。
    if me.e_ready && !me.w_ready && !me.r_active {
        let foes_close = foes.iter().filter(|f| dist(me.at, f.at) <= 35_000.0).count();
        if foes_close >= 1 && (me.hp < RAKAN_RETREAT_HP || foes_close >= 2) {
            if rakan_e_pool_safe(me.at, foes_close, me, foes, allies, towers) {
                if !matches!(want, RakanWant::E) {
                    return Some(RakanCall::PressE("E disengage back to reachable ally after engage"));
                }
                return None;
            }
            if matches!(want, RakanWant::E) && !rakan_e_actual_pool(me.at, me, allies).is_empty() {
                let retreat = allies
                    .iter()
                    .filter(|a| {
                        !towers.iter().any(|&tw| dist(tw, a.at) <= TOWER_REACH)
                            && foes.iter().filter(|f| dist(a.at, f.at) <= 35_000.0).count() < foes_close
                    })
                    .min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at)))
                    .map_or(me.at, |a| a.at);
                return Some(RakanCall::BackOff(retreat, "veto base E: actual first-tier E target is unsafe"));
            }
        }
    }

    // 4. 进场前从预计落点检查退路：E 必须可用，且落地后仍够得着安全队友（含霞 130_000 延长距离）
    if matches!(want, RakanWant::W(_) | RakanWant::R(_)) {
        let target_id = match want {
            RakanWant::W(t) | RakanWant::R(t) => t,
            _ => None,
        };
        let target = target_id
            .and_then(|id| foes.iter().find(|f| f.id == id))
            .or_else(|| foes.iter().min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at))));
        if let Some(t) = target {
            let landing = t.at;
            let has_return = rakan_has_return_from(landing, me, foes, allies, towers);
            if !has_return {
                let crowd = foes.iter().filter(|f| dist(landing, f.at) <= 50_000.0).count();
                let under_t = towers.iter().any(|&tw| dist(tw, landing) <= TOWER_REACH);
                if (crowd >= 2 || under_t || me.hp < RAKAN_SOLO_ABORT_HP) && t.hp > 0.25 {
                    let retreat = allies
                        .iter()
                        .min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at)))
                        .map_or(me.at, |a| a.at);
                    return Some(RakanCall::BackOff(retreat, "abort deep W/R engage: no usable E return from landing"));
                }
            }
        }
    }

    None
}

#[derive(Clone, Default)]
pub struct RakanCombo {
    recalling: bool,
    logs: usize,
}

impl StablePlayerAi for RakanCombo {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:rakan_combo")
    }

    fn priority(&self) -> i32 {
        PRIORITY
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name == RAKAN
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        self.recalling = match base {
            Some(b) => b.kind == InputKindV1::Return.code(),
            None => self.recalling,
        };
        if self.recalling {
            return None;
        }
        let target_of = |b: InputV1| {
            (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target)).then_some(b.target.target_id)
        };
        let want = match base.and_then(|b| InputKindV1::from_code(b.kind).map(|k| (k, b))) {
            Some((InputKindV1::Skill, _)) => RakanWant::E,
            Some((InputKindV1::Skill2, b)) => RakanWant::W(target_of(b)),
            Some((InputKindV1::Ult, b)) => RakanWant::R(target_of(b)),
            _ => RakanWant::Other,
        };
        let player = ctx.player_id();
        let (call, line) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            let id = e.id();
            if stopped(&e) {
                return None;
            }
            let (hp, max) = e.hp();
            let (x, y) = e.pos();
            let team = e.team();
            let m = RakanMe {
                at: (x as f64, y as f64),
                r: e.radius() as f64,
                hp: if max > 0 { hp as f64 / max as f64 } else { 1.0 },
                e_ready: ready(&e, SkillSlotV1::Skill),
                w_ready: ready(&e, SkillSlotV1::Skill2),
                r_ready: ready(&e, SkillSlotV1::Ult),
                r_active: e.any_buff(|b| b.name() == RAKAN_R_ON || b.name() == RAKAN_R_FAST),
                xayah_duo: buff_left(&e, RAKAN_XAYAH_DUO) >= RAKAN_DUO_MIN_TICKS,
            };
            let (mut foes, mut allies, mut towers) = (Vec::new(), Vec::new(), Vec::new());
            for i in 0..sim.entity_count() {
                let Some(u) = sim.entity_at(i) else { continue };
                if !u.is_alive() {
                    continue;
                }
                let (ux, uy) = u.pos();
                let pt = (ux as f64, uy as f64);
                if u.team() == team {
                    if u.is_champion() && u.id() != id {
                        let (ahp, amax) = u.hp();
                        allies.push(RakanAlly {
                            id: u.id(),
                            at: pt,
                            hp: if amax > 0 { ahp as f64 / amax as f64 } else { 1.0 },
                            in_cc: any_hard_cc(&u),
                            is_xayah: u.name().as_deref() == Some(RAKAN_XAYAH),
                        });
                    }
                    continue;
                }
                if u.is_tower() {
                    towers.push(pt);
                } else if u.is_champion() && u.is_targetable() && sim.is_visible(team, u.id()) {
                    let (uhp, umax) = u.hp();
                    foes.push(RakanFoe {
                        id: u.id(),
                        at: pt,
                        r: u.radius() as f64,
                        hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                        charm_left: cc_left(&u, CcKindV1::Charm),
                    });
                }
            }
            let c = rakan_decide(&m, &foes, &allies, &towers, want)?;
            if let RakanCall::PressW(t, _) = c {
                if foes.iter().find(|f| f.id == t).is_some_and(|f| walking_away(base, m.at, f.at)) {
                    return None;
                }
            }
            (c, head(&sim, id))
        };
        let (input, why) = match call {
            RakanCall::PressE(why) => (InputV1::action(InputKindV1::Skill, InputTargetV1::NONE), why),
            RakanCall::PressW(t, why) => (InputV1::action(InputKindV1::Skill2, InputTargetV1::target(t)), why),
            RakanCall::BackOff((x, y), why) => (InputV1::move_to(x.max(0.0) as u64, y.max(0.0) as u64), why),
        };
        if !ctx.is_valid_input(&input) {
            return None;
        }
        self.logs += 1;
        if self.logs <= 40 || self.logs % 100 == 0 {
            wlog(format!("{line} RAKAN COMBO #{}: {why}", self.logs));
        }
        Some(input)
    }
}

// =========================================================================
// 2. 泽拉斯（Xerath）— P2-14
// =========================================================================

pub const XERATH: &str = "league_xerath";
pub const XERATH_AA_RANGE: f64 = 55_000.0;
pub const XERATH_Q_RANGE: f64 = 100_000.0;
pub const XERATH_E_RANGE: f64 = 95_000.0;
pub const XERATH_E_HALF_W: f64 = 5_000.0;
pub const XERATH_SELF_PEEL: f64 = 25_000.0;
pub const XERATH_E_STUN: &str = "league_xerath_e_stun";
pub const XERATH_R_CHAN: &str = "league_xerath_r_chan";

/// 检查直线弹道 `from -> to`（半宽 `half_w`）上是否存在更近的遮挡单位（小兵/野怪）。
pub fn line_blocked(from: Pt, to: Pt, half_w: f64, blockers: &[(Pt, f64)]) -> bool {
    let vx = to.0 - from.0;
    let vy = to.1 - from.1;
    let len2 = vx * vx + vy * vy;
    if len2 < 1.0 {
        return false;
    }
    let len = len2.sqrt();
    blockers.iter().any(|&(b, br)| {
        let wx = b.0 - from.0;
        let wy = b.1 - from.1;
        let proj = (wx * vx + wy * vy) / len;
        if proj <= 2_000.0 || proj >= len - 2_000.0 {
            return false;
        }
        let perp = (wx * vy - wy * vx).abs() / len;
        perp <= half_w + br
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct XerathFoe {
    pub id: usize,
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub e_stunned: bool,
    pub stun_left: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct XerathMe {
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub q_ready: bool,
    pub e_ready: bool,
    pub r_channeling: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XerathWant {
    Q,
    E(Option<usize>),
    Attack(Option<usize>),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XerathCall {
    PressQ(usize, &'static str),
    PressE(usize, &'static str),
    Attack(usize, &'static str),
    HoldE(&'static str),
}

pub fn xerath_decide(
    me: &XerathMe,
    foes: &[XerathFoe],
    blockers: &[(Pt, f64)],
    want: XerathWant,
) -> Option<XerathCall> {
    if me.r_channeling {
        return None;
    }
    let q_reach = sk(XERATH_Q_RANGE);
    let e_reach = sk(XERATH_E_RANGE);
    let e_w = sk(XERATH_E_HALF_W);

    // 1. E 已晕中敌方英雄（或目标处于长眩晕）-> 锁定该英雄立即 Q 追伤，确保 Q 跟着实际受控者走
    let stunned = foes
        .iter()
        .filter(|f| (f.e_stunned || f.stun_left >= 30) && dist(me.at, f.at) <= q_reach + me.r + f.r)
        .min_by(|a, b| {
            b.e_stunned
                .cmp(&a.e_stunned)
                .then_with(|| b.stun_left.cmp(&a.stun_left))
                .then_with(|| a.hp.total_cmp(&b.hp))
        });
    if let Some(st) = stunned {
        if me.q_ready {
            if !matches!(want, XerathWant::Q) {
                return Some(XerathCall::PressQ(st.id, "follow E stun directly with Q on stunned champion"));
            }
            // 即便基础 AI 已打算按 Q，也重瞄到实际被晕目标身上
            return Some(XerathCall::PressQ(st.id, "aim Q squarely at E-stunned champion"));
        }
        if dist(me.at, st.at) <= XERATH_AA_RANGE + me.r + st.r
            && matches!(want, XerathWant::Attack(t) if t != Some(st.id))
        {
            return Some(XerathCall::Attack(st.id, "focus AA on E-stunned champion while Q on CD"));
        }
    }

    // 2. AI 想放 E（技能二）但弹道被小兵挡住 -> 改瞄无遮挡英雄，或换穿透小兵的 Q，避免空交长冷却控制
    if let XerathWant::E(tid) = want {
        if me.e_ready {
            let aimed_champ = tid.and_then(|id| foes.iter().find(|f| f.id == id));
            let is_minion_or_blocked = match aimed_champ {
                None => !foes.is_empty(), // 瞄着小兵而附近有敌方英雄
                Some(f) => {
                    dist(me.at, f.at) > XERATH_SELF_PEEL
                        && line_blocked(me.at, f.at, e_w, blockers)
                }
            };
            if is_minion_or_blocked {
                // 先找另一条不被小兵挡的敌方英雄
                if let Some(clear) = foes
                    .iter()
                    .filter(|f| dist(me.at, f.at) <= e_reach + me.r + f.r)
                    .filter(|f| !line_blocked(me.at, f.at, e_w, blockers))
                    .min_by(|a, b| a.hp.total_cmp(&b.hp))
                {
                    return Some(XerathCall::PressE(clear.id, "retarget E to unblocked enemy champion"));
                }
                // 全被兵线挡住时，若 Q 可用则用穿透 Q 消耗
                if me.q_ready {
                    if let Some(qf) = foes
                        .iter()
                        .filter(|f| dist(me.at, f.at) <= q_reach + me.r + f.r)
                        .min_by(|a, b| a.hp.total_cmp(&b.hp))
                    {
                        return Some(XerathCall::PressQ(qf.id, "E blocked by minions -> cast penetrating Q instead"));
                    }
                }
                // Q 也在冷却：若普攻能打到英雄就补平 A，否则暂缓交 E（不往小兵堆白扔）
                if let Some(aa_foe) = foes
                    .iter()
                    .filter(|f| dist(me.at, f.at) <= XERATH_AA_RANGE + me.r + f.r)
                    .min_by(|a, b| a.hp.total_cmp(&b.hp))
                {
                    return Some(XerathCall::Attack(aa_foe.id, "E blocked by minions and Q on CD -> AA champion"));
                }
                return Some(XerathCall::HoldE("hold E while minions block line to enemy champion"));
            }
        }
    }

    None
}

#[derive(Clone, Default)]
pub struct XerathCombo {
    recalling: bool,
    logs: usize,
}

impl StablePlayerAi for XerathCombo {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:xerath_combo")
    }

    fn priority(&self) -> i32 {
        PRIORITY
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name == XERATH
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        self.recalling = match base {
            Some(b) => b.kind == InputKindV1::Return.code(),
            None => self.recalling,
        };
        if self.recalling || base.is_some_and(|b| b.kind == InputKindV1::Ult.code()) {
            return None;
        }
        let target_of = |b: InputV1| {
            (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target)).then_some(b.target.target_id)
        };
        let want = match base.and_then(|b| InputKindV1::from_code(b.kind).map(|k| (k, b))) {
            Some((InputKindV1::Skill, _)) => XerathWant::Q,
            Some((InputKindV1::Skill2, b)) => XerathWant::E(target_of(b)),
            Some((InputKindV1::Attack, b)) => XerathWant::Attack(target_of(b)),
            _ => XerathWant::Other,
        };
        let player = ctx.player_id();
        let (call, my_at, target_pt, line) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            let id = e.id();
            if stopped(&e) {
                return None;
            }
            let (hp, max) = e.hp();
            let (x, y) = e.pos();
            let my_at = (x as f64, y as f64);
            let team = e.team();
            let m = XerathMe {
                at: my_at,
                r: e.radius() as f64,
                hp: if max > 0 { hp as f64 / max as f64 } else { 1.0 },
                q_ready: ready(&e, SkillSlotV1::Skill),
                e_ready: ready(&e, SkillSlotV1::Skill2),
                r_channeling: e.any_buff(|b| b.name() == XERATH_R_CHAN),
            };
            let (mut foes, mut blockers) = (Vec::new(), Vec::new());
            for i in 0..sim.entity_count() {
                let Some(u) = sim.entity_at(i) else { continue };
                if u.team() == team || !u.is_alive() || u.is_tower() || !u.is_targetable() || !sim.is_visible(team, u.id()) {
                    continue;
                }
                let (ux, uy) = u.pos();
                let pt = (ux as f64, uy as f64);
                if u.is_champion() {
                    let (uhp, umax) = u.hp();
                    foes.push(XerathFoe {
                        id: u.id(),
                        at: pt,
                        r: u.radius() as f64,
                        hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                        e_stunned: u.any_buff(|b| b.name() == XERATH_E_STUN),
                        stun_left: cc_left(&u, CcKindV1::Stun),
                    });
                } else {
                    blockers.push((pt, u.radius() as f64));
                }
            }
            let c = xerath_decide(&m, &foes, &blockers, want)?;
            let tp = match c {
                XerathCall::PressQ(t, _) | XerathCall::PressE(t, _) | XerathCall::Attack(t, _) => {
                    let pt = foes.iter().find(|f| f.id == t).map(|f| f.at)?;
                    if m.hp < 0.30 && walking_away(base, my_at, pt) {
                        return None;
                    }
                    Some(pt)
                }
                XerathCall::HoldE(_) => None,
            };
            (c, my_at, tp, head(&sim, id))
        };
        let (cands, why): (Vec<InputV1>, &'static str) = match call {
            XerathCall::PressQ(t, why) => {
                let pt = target_pt?;
                (
                    vec![
                        InputV1::action(InputKindV1::Skill, InputTargetV1::dir((pt.0 - my_at.0) as i64, (pt.1 - my_at.1) as i64)),
                        InputV1::action(InputKindV1::Skill, InputTargetV1::target(t)),
                        InputV1::action(InputKindV1::Skill, InputTargetV1::pos(pt.0.max(0.0) as u64, pt.1.max(0.0) as u64)),
                    ],
                    why,
                )
            }
            XerathCall::PressE(t, why) => (vec![InputV1::action(InputKindV1::Skill2, InputTargetV1::target(t))], why),
            XerathCall::Attack(t, why) => (vec![InputV1::action(InputKindV1::Attack, InputTargetV1::target(t))], why),
            XerathCall::HoldE(why) => (vec![InputV1::move_to(my_at.0.max(0.0) as u64, my_at.1.max(0.0) as u64)], why),
        };
        let input = cands.into_iter().find(|inp| ctx.is_valid_input(inp))?;
        self.logs += 1;
        if self.logs <= 40 || self.logs % 100 == 0 {
            wlog(format!("{line} XERATH COMBO #{}: {why}", self.logs));
        }
        Some(input)
    }
}

// =========================================================================
// 3. 莫甘娜（Morgana）— P2-15
// =========================================================================

pub const MORGANA: &str = "league_morgana";
pub const MORGANA_E_ALLY_R: f64 = 50_000.0;
pub const MORGANA_E_CAST_R: f64 = 90_000.0;
pub const MORGANA_R_RANGE: f64 = 45_000.0;
pub const MORGANA_R_KEEP_LOW: f64 = 56_000.0;
pub const MORGANA_R_BREAK_R: f64 = 84_000.0;
pub const MORGANA_E_SHIELD: &str = "league_morgana_e_shield";
pub const MORGANA_R_HASTE: &str = "league_morgana_r_haste";
pub const MORGANA_R_CHAIN: &str = "league_morgana_r_chain";
pub const MORGANA_Q_BIND_MIN: u64 = 90;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MorganaAlly {
    pub id: usize,
    pub at: Pt,
    pub hp: f64,
    pub in_cc: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MorganaFoe {
    pub id: usize,
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub bind_left: u64,
    pub chained: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MorganaMe {
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub e_ready: bool,
    pub r_ready: bool,
    pub has_shield: bool,
    pub r_haste: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MorganaWant {
    Q,
    E,
    R(Option<usize>),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MorganaCall {
    PressE(usize, &'static str),
    PressR(usize, &'static str),
    KeepTether(Pt, &'static str),
    BackOff(Pt, &'static str),
}

pub fn morgana_decide(
    me: &MorganaMe,
    foes: &[MorganaFoe],
    allies: &[MorganaAlly],
    towers: &[Pt],
    want: MorganaWant,
) -> Option<MorganaCall> {
    let e_ally_r = sk(MORGANA_E_ALLY_R);
    let e_cast_r = sk(MORGANA_E_CAST_R);
    let r_reach = sk(MORGANA_R_RANGE);
    let tether_lo = sk(MORGANA_R_KEEP_LOW);
    let tether_hi = sk(MORGANA_R_BREAK_R) - 2_000.0;

    let e_anchor = foes
        .iter()
        .filter(|f| dist(me.at, f.at) <= e_cast_r + me.r + f.r)
        .min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at)))
        .map(|f| f.id);

    // 1. 保留并优先 E（黑暗之盾）救受控/残血队友，或 R 链持续期间自保防断链
    if me.e_ready {
        if let Some(anchor) = e_anchor {
            let ally_needs_peel = allies.iter().any(|a| {
                dist(me.at, a.at) <= e_ally_r
                    && (a.in_cc || (a.hp < 0.40 && foes.iter().any(|f| dist(a.at, f.at) <= 45_000.0)))
            });
            if ally_needs_peel {
                if !matches!(want, MorganaWant::E) {
                    return Some(MorganaCall::PressE(anchor, "E Black Shield rescue for CC'd/low-HP ally"));
                }
                return None;
            }
            if me.r_haste && !me.has_shield && foes.iter().any(|f| f.chained) {
                if !matches!(want, MorganaWant::E) {
                    return Some(MorganaCall::PressE(anchor, "E Black Shield to protect Morgana during R tether"));
                }
                return None;
            }
        }
    }

    let nearby_foes = foes.iter().filter(|f| dist(me.at, f.at) <= 55_000.0).count();
    let nearby_allies = allies.iter().filter(|a| dist(me.at, a.at) <= 75_000.0).count();
    let under_tower = towers.iter().any(|&tw| dist(tw, me.at) <= TOWER_REACH);
    let safe_for_r = (me.hp >= 0.45 || me.has_shield) && nearby_foes <= nearby_allies + 2;

    // 2. Q 禁锢命中且已在 R 射程内且自身安全 -> 趁禁锢剩余时间充足立刻接 R（不远距离硬走浪费禁锢）
    if me.r_ready && !me.r_haste && safe_for_r {
        if let Some(bound) = foes
            .iter()
            .filter(|f| f.bind_left >= MORGANA_Q_BIND_MIN && dist(me.at, f.at) <= r_reach + me.r + f.r)
            .filter(|f| !under_tower || f.hp <= 0.35)
            .min_by(|a, b| a.hp.total_cmp(&b.hp))
        {
            if !matches!(want, MorganaWant::R(Some(id)) if id == bound.id) {
                return Some(MorganaCall::PressR(bound.id, "Q bind in R range & safe -> immediate R tether"));
            }
            return None;
        }
    }

    // 3. 阻止残血/被围/塔下盲目按 R 送死（除非目标残血可收）
    if let MorganaWant::R(tid) = want {
        let target_hp = tid
            .and_then(|id| foes.iter().find(|f| f.id == id))
            .map_or(1.0, |f| f.hp);
        if (!safe_for_r || (under_tower && target_hp > 0.35)) && me.hp < 0.35 && !me.has_shield {
            let retreat = allies
                .iter()
                .min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at)))
                .map_or(me.at, |a| a.at);
            return Some(MorganaCall::BackOff(retreat, "veto suicidal R while low HP and unsafe"));
        }
    }

    // 4. R 锁链维持期间：自身安全且有被链目标快拉出断链距离 -> 微调跟进维持二段眩晕
    if me.r_haste && (me.hp >= 0.35 || me.has_shield) && !matches!(want, MorganaWant::Q | MorganaWant::E) {
        if let Some(chained) = foes
            .iter()
            .filter(|f| f.chained)
            .filter(|f| {
                let d = dist(me.at, f.at);
                d >= tether_lo && d <= tether_hi
            })
            .min_by(|a, b| a.hp.total_cmp(&b.hp))
        {
            // 往目标方向走一小步，但不能走进敌方防御塔
            let dx = chained.at.0 - me.at.0;
            let dy = chained.at.1 - me.at.1;
            let d = (dx * dx + dy * dy).sqrt().max(1.0);
            let step = (d - tether_lo + 6_000.0).clamp(4_000.0, 14_000.0);
            let dest = (me.at.0 + dx / d * step, me.at.1 + dy / d * step);
            let dest_in_tower = towers.iter().any(|&tw| dist(tw, dest) <= TOWER_REACH);
            if !dest_in_tower || chained.hp <= 0.25 {
                return Some(MorganaCall::KeepTether(dest, "stay in range to finish Morgana R tether stun"));
            }
        }
    }

    None
}

#[derive(Clone, Default)]
pub struct MorganaCombo {
    recalling: bool,
    logs: usize,
}

impl StablePlayerAi for MorganaCombo {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:morgana_combo")
    }

    fn priority(&self) -> i32 {
        PRIORITY
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name == MORGANA
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        self.recalling = match base {
            Some(b) => b.kind == InputKindV1::Return.code(),
            None => self.recalling,
        };
        if self.recalling {
            return None;
        }
        let target_of = |b: InputV1| {
            (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target)).then_some(b.target.target_id)
        };
        let want = match base.and_then(|b| InputKindV1::from_code(b.kind).map(|k| (k, b))) {
            Some((InputKindV1::Skill, _)) => MorganaWant::Q,
            Some((InputKindV1::Skill2, _)) => MorganaWant::E,
            Some((InputKindV1::Ult, b)) => MorganaWant::R(target_of(b)),
            _ => MorganaWant::Other,
        };
        let player = ctx.player_id();
        let (call, line) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            let id = e.id();
            if stopped(&e) {
                return None;
            }
            let (hp, max) = e.hp();
            let (x, y) = e.pos();
            let team = e.team();
            let m = MorganaMe {
                at: (x as f64, y as f64),
                r: e.radius() as f64,
                hp: if max > 0 { hp as f64 / max as f64 } else { 1.0 },
                e_ready: ready(&e, SkillSlotV1::Skill2),
                r_ready: ready(&e, SkillSlotV1::Ult),
                has_shield: e.any_buff(|b| b.name() == MORGANA_E_SHIELD),
                r_haste: e.any_buff(|b| b.name() == MORGANA_R_HASTE),
            };
            let (mut foes, mut allies, mut towers) = (Vec::new(), Vec::new(), Vec::new());
            for i in 0..sim.entity_count() {
                let Some(u) = sim.entity_at(i) else { continue };
                if !u.is_alive() {
                    continue;
                }
                let (ux, uy) = u.pos();
                let pt = (ux as f64, uy as f64);
                if u.team() == team {
                    if u.is_champion() && u.id() != id {
                        let (ahp, amax) = u.hp();
                        allies.push(MorganaAlly {
                            id: u.id(),
                            at: pt,
                            hp: if amax > 0 { ahp as f64 / amax as f64 } else { 1.0 },
                            in_cc: any_hard_cc(&u),
                        });
                    }
                    continue;
                }
                if u.is_tower() {
                    towers.push(pt);
                } else if u.is_champion() && u.is_targetable() && sim.is_visible(team, u.id()) {
                    let (uhp, umax) = u.hp();
                    foes.push(MorganaFoe {
                        id: u.id(),
                        at: pt,
                        r: u.radius() as f64,
                        hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                        bind_left: cc_left(&u, CcKindV1::Bind),
                        chained: u.any_buff(|b| b.name() == MORGANA_R_CHAIN),
                    });
                }
            }
            let c = morgana_decide(&m, &foes, &allies, &towers, want)?;
            if let MorganaCall::PressR(t, _) = c {
                if foes.iter().find(|f| f.id == t).is_some_and(|f| walking_away(base, m.at, f.at)) {
                    return None;
                }
            }
            (c, head(&sim, id))
        };
        let (cands, why): (Vec<InputV1>, &'static str) = match call {
            MorganaCall::PressE(anchor, why) => (
                vec![
                    InputV1::action(InputKindV1::Skill2, InputTargetV1::target(anchor)),
                    InputV1::action(InputKindV1::Skill2, InputTargetV1::NONE),
                ],
                why,
            ),
            MorganaCall::PressR(t, why) => (vec![InputV1::action(InputKindV1::Ult, InputTargetV1::target(t))], why),
            MorganaCall::KeepTether((x, y), why) | MorganaCall::BackOff((x, y), why) => {
                (vec![InputV1::move_to(x.max(0.0) as u64, y.max(0.0) as u64)], why)
            }
        };
        let input = cands.into_iter().find(|inp| ctx.is_valid_input(inp))?;
        self.logs += 1;
        if self.logs <= 40 || self.logs % 100 == 0 {
            wlog(format!("{line} MORGANA COMBO #{}: {why}", self.logs));
        }
        Some(input)
    }
}

// =========================================================================
// 4. 艾希（Ashe）— P2-22
// =========================================================================

pub const ASHE: &str = "league_ashe";
pub const ASHE_AA_RANGE: f64 = 60_000.0;
pub const ASHE_W_RANGE: f64 = 70_000.0;
pub const ASHE_FOCUS: &str = "league_ashe_focus";
pub const ASHE_FROST: &str = "league_ashe_frost";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AsheFoe {
    pub id: usize,
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub stun_left: u64,
    pub frosted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AsheMe {
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub q_ready: bool,
    pub w_ready: bool,
    pub q_active: bool,
    /// 普攻射程内是否有任何可攻击敌方单位（小兵/野怪/防御塔），用于避免推塔/清线时误拦 Q
    pub any_unit_in_aa: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AsheWant {
    Q,
    W,
    Attack(Option<usize>),
    Move(Pt),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AsheCall {
    PressQ(&'static str),
    PressW(usize, &'static str),
    Attack(usize, &'static str),
    Step(Pt, &'static str),
}

pub fn ashe_decide(
    me: &AsheMe,
    foes: &[AsheFoe],
    towers: &[Pt],
    want: AsheWant,
) -> Option<AsheCall> {
    let w_reach = sk(ASHE_W_RANGE);
    let in_aa = |f: &AsheFoe| dist(me.at, f.at) <= ASHE_AA_RANGE + me.r + f.r;
    let champ_in_aa = foes.iter().any(in_aa);

    // 1. 绝不为追远距离 R 箭而越敌方防御塔
    if let AsheWant::Move(dest) = want {
        let currently_safe = !towers.iter().any(|&tw| dist(tw, me.at) <= TOWER_REACH);
        let enters_tower = towers.iter().any(|&tw| dist(tw, dest) <= TOWER_REACH);
        if currently_safe && enters_tower {
            // 如果目标正在 W 射程内就用 W 远距补伤/减速，否则原地停住不越塔
            let lethal_in_aa = foes.iter().any(|f| in_aa(f) && f.hp <= 0.15 && me.hp >= 0.75);
            if !lethal_in_aa {
                if me.w_ready {
                    if let Some(wf) = foes
                        .iter()
                        .filter(|f| dist(me.at, f.at) <= w_reach + me.r + f.r)
                        .min_by(|a, b| b.stun_left.cmp(&a.stun_left).then_with(|| a.hp.total_cmp(&b.hp)))
                    {
                        return Some(AsheCall::PressW(wf.id, "avoid tower dive chasing R arrow -> cast W at safe range"));
                    }
                }
                return Some(AsheCall::Step(me.at, "stop at tower edge instead of diving to chase R arrow"));
            }
        }
    }

    // 2. 近距离 R 命中眩晕（或强控）且已在普攻射程内 -> 立刻开 Q 接强化普攻，不浪费眩晕窗口
    if let Some(st) = foes
        .iter()
        .filter(|f| f.stun_left >= 15 && in_aa(f))
        .min_by(|a, b| a.hp.total_cmp(&b.hp))
    {
        if me.q_ready && !me.q_active {
            if !matches!(want, AsheWant::Q) {
                return Some(AsheCall::PressQ("close-range R stun in AA range -> pop Q immediately"));
            }
            return None;
        }
        if matches!(want, AsheWant::Attack(t) if t != Some(st.id)) {
            return Some(AsheCall::Attack(st.id, "focus Q-boosted AA onto stunned target"));
        }
    }

    // 3. 阻止远距离空开 Q：AI 想按 Q 时若射程内根本没有敌方英雄（例如刚远距射中 R，人在 80k 外）
    //    先用 W 消耗或安全贴近，等进入 60k 普攻射程再开 Q 打满 4 秒持续时间
    if matches!(want, AsheWant::Q) && me.q_ready && !me.q_active && !champ_in_aa {
        let far_champ = foes
            .iter()
            .filter(|f| dist(me.at, f.at) <= 115_000.0)
            .min_by(|a, b| b.stun_left.cmp(&a.stun_left).then_with(|| dist(me.at, a.at).total_cmp(&dist(me.at, b.at))));
        if let Some(fc) = far_champ {
            if me.w_ready && dist(me.at, fc.at) <= w_reach + me.r + fc.r {
                return Some(AsheCall::PressW(fc.id, "target outside AA range -> W first instead of wasting Q early"));
            }
            // 向远距目标安全前进一步（绝不踏入防御塔范围）
            let dx = fc.at.0 - me.at.0;
            let dy = fc.at.1 - me.at.1;
            let d = (dx * dx + dy * dy).sqrt().max(1.0);
            let step = (d - ASHE_AA_RANGE + 4_000.0).clamp(4_000.0, 18_000.0);
            let dest = (me.at.0 + dx / d * step, me.at.1 + dy / d * step);
            let dest_safe = !towers.iter().any(|&tw| dist(tw, dest) <= TOWER_REACH);
            if dest_safe && me.hp >= 0.40 {
                return Some(AsheCall::Step(dest, "delay Q until entering AA range of enemy champion"));
            }
            return Some(AsheCall::Step(me.at, "hold Q while target outside AA range and tower blocks advance"));
        }
        if !me.any_unit_in_aa {
            return Some(AsheCall::Step(me.at, "veto empty Q with no attackable target in AA range"));
        }
    }

    None
}

#[derive(Clone, Default)]
pub struct AsheCombo {
    recalling: bool,
    logs: usize,
}

impl StablePlayerAi for AsheCombo {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:ashe_combo")
    }

    fn priority(&self) -> i32 {
        PRIORITY
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name == ASHE
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        self.recalling = match base {
            Some(b) => b.kind == InputKindV1::Return.code(),
            None => self.recalling,
        };
        if self.recalling || base.is_some_and(|b| b.kind == InputKindV1::Ult.code()) {
            return None;
        }
        let target_of = |b: InputV1| {
            (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target)).then_some(b.target.target_id)
        };
        let want = match base.and_then(|b| InputKindV1::from_code(b.kind).map(|k| (k, b))) {
            Some((InputKindV1::Skill, _)) => AsheWant::Q,
            Some((InputKindV1::Skill2, _)) => AsheWant::W,
            Some((InputKindV1::Attack, b)) => AsheWant::Attack(target_of(b)),
            Some((InputKindV1::Move, b)) => AsheWant::Move((b.x as f64, b.y as f64)),
            _ => AsheWant::Other,
        };
        let player = ctx.player_id();
        let (call, my_at, w_pt, line) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            let id = e.id();
            if stopped(&e) {
                return None;
            }
            let (hp, max) = e.hp();
            let (x, y) = e.pos();
            let my_at = (x as f64, y as f64);
            let my_r = e.radius() as f64;
            let team = e.team();
            let (mut foes, mut towers) = (Vec::new(), Vec::new());
            let mut any_unit_in_aa = false;
            for i in 0..sim.entity_count() {
                let Some(u) = sim.entity_at(i) else { continue };
                if u.team() == team || !u.is_alive() || !u.is_targetable() || !sim.is_visible(team, u.id()) {
                    continue;
                }
                let (ux, uy) = u.pos();
                let pt = (ux as f64, uy as f64);
                let ur = u.radius() as f64;
                if dist(my_at, pt) <= ASHE_AA_RANGE + my_r + ur {
                    any_unit_in_aa = true;
                }
                if u.is_tower() {
                    towers.push(pt);
                } else if u.is_champion() {
                    let (uhp, umax) = u.hp();
                    foes.push(AsheFoe {
                        id: u.id(),
                        at: pt,
                        r: ur,
                        hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                        stun_left: cc_left(&u, CcKindV1::Stun),
                        frosted: u.any_buff(|b| b.name() == ASHE_FROST),
                    });
                }
            }
            let m = AsheMe {
                at: my_at,
                r: my_r,
                hp: if max > 0 { hp as f64 / max as f64 } else { 1.0 },
                q_ready: ready(&e, SkillSlotV1::Skill),
                w_ready: ready(&e, SkillSlotV1::Skill2),
                q_active: e.any_buff(|b| b.name() == ASHE_FOCUS),
                any_unit_in_aa,
            };
            let c = ashe_decide(&m, &foes, &towers, want)?;
            let wp = match c {
                AsheCall::PressW(t, _) => foes.iter().find(|f| f.id == t).map(|f| f.at),
                _ => None,
            };
            (c, my_at, wp, head(&sim, id))
        };
        let (cands, why): (Vec<InputV1>, &'static str) = match call {
            AsheCall::PressQ(why) => (vec![InputV1::action(InputKindV1::Skill, InputTargetV1::NONE)], why),
            AsheCall::PressW(t, why) => {
                let mut v = vec![InputV1::action(InputKindV1::Skill2, InputTargetV1::target(t))];
                if let Some(pt) = w_pt {
                    v.push(InputV1::action(
                        InputKindV1::Skill2,
                        InputTargetV1::dir((pt.0 - my_at.0) as i64, (pt.1 - my_at.1) as i64),
                    ));
                }
                (v, why)
            }
            AsheCall::Attack(t, why) => (vec![InputV1::action(InputKindV1::Attack, InputTargetV1::target(t))], why),
            AsheCall::Step((x, y), why) => (vec![InputV1::move_to(x.max(0.0) as u64, y.max(0.0) as u64)], why),
        };
        let input = cands.into_iter().find(|inp| ctx.is_valid_input(inp))?;
        self.logs += 1;
        if self.logs <= 40 || self.logs % 100 == 0 {
            wlog(format!("{line} ASHE COMBO #{}: {why}", self.logs));
        }
        Some(input)
    }
}

pub fn register(module: &mut StableMod) {
    module.add_player_input_ai(RakanCombo::default());
    module.add_player_input_ai(XerathCombo::default());
    module.add_player_input_ai(MorganaCombo::default());
    module.add_player_input_ai(AsheCombo::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rme(e: bool, w: bool, r_active: bool) -> RakanMe {
        RakanMe {
            at: (100_000.0, 100_000.0),
            r: 3_000.0,
            hp: 0.7,
            e_ready: e,
            w_ready: w,
            r_ready: true,
            r_active,
            xayah_duo: false,
        }
    }

    #[test]
    fn rakan_checks_landing_return_reach_e_cd_and_xayah_extended_range() {
        let foe1 = RakanFoe { id: 1, at: (140_000.0, 100_000.0), r: 3_000.0, hp: 0.8, charm_left: 0 };
        let foe2 = RakanFoe { id: 2, at: (145_000.0, 105_000.0), r: 3_000.0, hp: 0.8, charm_left: 0 };
        // Ally in CC -> E rescue immediately
        let cc_ally = RakanAlly { id: 9, at: (60_000.0, 100_000.0), hp: 0.6, in_cc: true, is_xayah: false };
        assert_eq!(rakan_decide(&rme(true, true, false), &[foe1], &[cc_ally], &[], RakanWant::W(Some(1))), Some(RakanCall::PressE("E rescue CC'd or low-HP ally")));

        // 队友在起跳前身后 70k（位置 30k），W 向前跳 40k 到 140k -> 落地后相距 110k > 普通 90k -> 不可达，取消硬冲！
        let behind_70k = RakanAlly { id: 9, at: (30_000.0, 100_000.0), hp: 0.9, in_cc: false, is_xayah: false };
        assert!(matches!(
            rakan_decide(&rme(true, true, false), &[foe1, foe2], &[behind_70k], &[], RakanWant::W(Some(1))),
            Some(RakanCall::BackOff(..))
        ));

        // 同样位置（落地后 110k），霞在场但洛身上没有 `league_xayah_duo` 标记 -> 仍按普通 90k 不可达，取消硬冲！
        let xayah_behind = RakanAlly { is_xayah: true, ..behind_70k };
        assert!(matches!(
            rakan_decide(&rme(true, true, false), &[foe1, foe2], &[xayah_behind], &[], RakanWant::W(Some(1))),
            Some(RakanCall::BackOff(..))
        ));

        // 洛身上实际持有有效 `league_xayah_duo` 标记且队友是霞（130k）且 E 就绪 -> 允许安全进场！
        let mut duo_me = rme(true, true, false);
        duo_me.xayah_duo = true;
        assert_eq!(rakan_decide(&duo_me, &[foe1, foe2], &[xayah_behind], &[], RakanWant::W(Some(1))), None);

        // 两名敌人同时覆盖落点（140k）与距落点 25k 的队友（115k）-> 威胁同样为 2，绝不当作安全退路！
        let trapped_ally = RakanAlly { id: 9, at: (115_000.0, 100_000.0), hp: 0.9, in_cc: false, is_xayah: false };
        let cover1 = RakanFoe { id: 1, at: (130_000.0, 100_000.0), r: 3_000.0, hp: 0.8, charm_left: 0 };
        let cover2 = RakanFoe { id: 2, at: (132_000.0, 105_000.0), r: 3_000.0, hp: 0.8, charm_left: 0 };
        assert!(!rakan_has_return_from(cover1.at, &rme(true, true, false), &[cover1, cover2], &[trapped_ally], &[]));
        assert!(matches!(
            rakan_decide(&rme(true, true, false), &[cover1, cover2], &[trapped_ally], &[], RakanWant::W(Some(1))),
            Some(RakanCall::BackOff(..))
        ));

        // 三轮审查回归：落点附近 10k 有同样被敌人包围的队友 A，70k 外有安全队友 B ->
        // 实际 E 的 25k 档会优先选中 A 而飞不到 B，因此绝不能因为 B 安全就放行进场！
        let near_trapped_a = RakanAlly { id: 10, at: (130_000.0, 100_000.0), hp: 0.9, in_cc: false, is_xayah: false };
        let far_safe_b = RakanAlly { id: 11, at: (70_000.0, 100_000.0), hp: 0.9, in_cc: false, is_xayah: false };
        assert!(!rakan_has_return_from(foe1.at, &rme(true, true, false), &[foe1, foe2], &[near_trapped_a, far_safe_b], &[]));
        assert!(matches!(
            rakan_decide(&rme(true, true, false), &[foe1, foe2], &[near_trapped_a, far_safe_b], &[], RakanWant::W(Some(1))),
            Some(RakanCall::BackOff(..))
        ));
        // 落地后（在 140k、W 已冷却）若近处 10k 仍有被围队友 A，即使 70k 外有安全队友 B：
        // - 基础 AI 未按 E 时保持原操作（不主动按 E）；
        // - 基础 AI 试图按 E 时必须主动返回 BackOff 替换掉会飞向被围队友 A 的危险 E！
        let mut landed = rme(true, false, false);
        landed.at = foe1.at;
        landed.hp = 0.55;
        assert_eq!(rakan_decide(&landed, &[foe1, foe2], &[near_trapped_a, far_safe_b], &[], RakanWant::Other), None);
        assert_eq!(
            rakan_decide(&landed, &[foe1, foe2], &[near_trapped_a, far_safe_b], &[], RakanWant::E),
            Some(RakanCall::BackOff(far_safe_b.at, "veto base E: actual first-tier E target is unsafe"))
        );
        // 第五轮复审回归：独自被围且无任何可选队友（候选池为空）时，保留基础 AI 的 E 自盾（绝不拦成原地停步）！
        assert_eq!(rakan_decide(&landed, &[foe1, foe2], &[], &[], RakanWant::E), None);
        // 若没有近处被围的 A、只剩 70k 外安全队友 B（落入 90k 档）-> 进场前允许，落地后 E 真正撤向 B！
        assert!(rakan_has_return_from(foe1.at, &rme(true, true, false), &[foe1, foe2], &[far_safe_b], &[]));
        assert_eq!(rakan_decide(&rme(true, true, false), &[foe1, foe2], &[far_safe_b], &[], RakanWant::W(Some(1))), None);
        assert_eq!(
            rakan_decide(&landed, &[foe1, foe2], &[far_safe_b], &[], RakanWant::Other),
            Some(RakanCall::PressE("E disengage back to reachable ally after engage"))
        );

        // 队友很近（落地后 80k <= 90k），但 E 正在冷却 -> 绝不能当成退路，取消深冲！
        let close_ally = RakanAlly { id: 9, at: (60_000.0, 100_000.0), hp: 0.9, in_cc: false, is_xayah: false };
        assert!(matches!(
            rakan_decide(&rme(false, true, false), &[foe1, foe2], &[close_ally], &[], RakanWant::W(Some(1))),
            Some(RakanCall::BackOff(..))
        ));

        // R active with fresh charm (60 ticks) -> delay W; charm down to 25 ticks -> chain W!
        let fresh_charm = RakanFoe { charm_left: 60, ..foe1 };
        assert!(matches!(rakan_decide(&rme(true, true, true), &[fresh_charm], &[], &[], RakanWant::W(Some(1))), Some(RakanCall::BackOff(..))));
        let chain_charm = RakanFoe { charm_left: 25, ..foe1 };
        assert_eq!(rakan_decide(&rme(true, true, true), &[chain_charm], &[], &[], RakanWant::Other), Some(RakanCall::PressW(1, "R charm -> W knockup seamless chain")));

        // After W engage (w_ready=false) surrounded by enemies with safe ally behind -> E disengage!
        let close_foe = RakanFoe { id: 1, at: (115_000.0, 100_000.0), r: 3_000.0, hp: 0.8, charm_left: 0 };
        let safe_ally = RakanAlly { id: 9, at: (50_000.0, 100_000.0), hp: 0.9, in_cc: false, is_xayah: false };
        let mut after_w = rme(true, false, false);
        after_w.hp = 0.55;
        assert_eq!(rakan_decide(&after_w, &[close_foe], &[safe_ally], &[], RakanWant::Other), Some(RakanCall::PressE("E disengage back to reachable ally after engage")));
    }

    #[test]
    fn xerath_locks_q_onto_e_stunned_and_avoids_minion_blocked_e() {
        let me = XerathMe { at: (100_000.0, 100_000.0), r: 3_000.0, hp: 0.9, q_ready: true, e_ready: true, r_channeling: false };
        let stunned = XerathFoe { id: 1, at: (170_000.0, 100_000.0), r: 3_000.0, hp: 0.7, e_stunned: true, stun_left: 90 };
        let other = XerathFoe { id: 2, at: (150_000.0, 130_000.0), r: 3_000.0, hp: 0.5, e_stunned: false, stun_left: 0 };
        // E stunned #1 -> follow Q squarely onto #1 even though #2 is lower HP
        assert!(matches!(xerath_decide(&me, &[other, stunned], &[], XerathWant::Other), Some(XerathCall::PressQ(1, _))));

        // Minion blocks E to #1, #2 is unblocked -> retarget E to #2
        let unstunned1 = XerathFoe { e_stunned: false, stun_left: 0, ..stunned };
        let minion = ((135_000.0, 100_000.0), 2_500.0);
        assert!(matches!(xerath_decide(&me, &[unstunned1, other], &[minion], XerathWant::E(Some(1))), Some(XerathCall::PressE(2, _))));

        // Only #1 and blocked by minion -> switch to penetrating Q
        assert!(matches!(xerath_decide(&me, &[unstunned1], &[minion], XerathWant::E(Some(1))), Some(XerathCall::PressQ(1, _))));

        // Channeling R -> never interrupt
        let chan = XerathMe { r_channeling: true, ..me };
        assert_eq!(xerath_decide(&chan, &[stunned], &[], XerathWant::Other), None);
    }

    #[test]
    fn morgana_chains_safe_close_q_to_r_keeps_tether_and_preserves_e_rescue() {
        let me = MorganaMe { at: (100_000.0, 100_000.0), r: 3_000.0, hp: 0.85, e_ready: true, r_ready: true, has_shield: false, r_haste: false };
        let close_bound = MorganaFoe { id: 1, at: (132_000.0, 100_000.0), r: 3_000.0, hp: 0.7, bind_left: 160, chained: false };
        let far_bound = MorganaFoe { id: 2, at: (170_000.0, 100_000.0), r: 3_000.0, hp: 0.7, bind_left: 160, chained: false };
        let ally = MorganaAlly { id: 9, at: (70_000.0, 100_000.0), hp: 0.8, in_cc: false };

        // Close Q bind inside R range & safe -> immediate R
        assert!(matches!(morgana_decide(&me, &[close_bound], &[ally], &[], MorganaWant::Other), Some(MorganaCall::PressR(1, _))));
        // Max-range Q bind outside R range -> do not force R
        assert_eq!(morgana_decide(&me, &[far_bound], &[ally], &[], MorganaWant::Other), None);
        // CC'd ally takes priority -> E Black Shield rescue first
        let cc_ally = MorganaAlly { in_cc: true, ..ally };
        assert!(matches!(morgana_decide(&me, &[close_bound], &[cc_ally], &[], MorganaWant::Other), Some(MorganaCall::PressE(1, _))));

        // During R tether when victim drifts near break edge (68k) -> step closer to maintain chain
        let tethering = MorganaMe { r_haste: true, r_ready: false, has_shield: true, e_ready: false, ..me };
        let drifting = MorganaFoe { id: 1, at: (168_000.0, 100_000.0), r: 3_000.0, hp: 0.6, bind_left: 0, chained: true };
        assert!(matches!(morgana_decide(&tethering, &[drifting], &[ally], &[], MorganaWant::Other), Some(MorganaCall::KeepTether(..))));
    }

    #[test]
    fn ashe_delays_premature_q_pops_q_on_close_stun_and_never_tower_dives() {
        let me = AsheMe { at: (100_000.0, 100_000.0), r: 3_000.0, hp: 0.9, q_ready: true, w_ready: true, q_active: false, any_unit_in_aa: false };
        let far_stunned = AsheFoe { id: 1, at: (168_000.0, 100_000.0), r: 3_000.0, hp: 0.7, stun_left: 90, frosted: false };
        let close_stunned = AsheFoe { id: 2, at: (145_000.0, 100_000.0), r: 3_000.0, hp: 0.7, stun_left: 90, frosted: false };

        // Far R hit (68k > AA range 66k): AI wants Q -> cast W instead of wasting Q duration!
        assert!(matches!(ashe_decide(&me, &[far_stunned], &[], AsheWant::Q), Some(AsheCall::PressW(1, _))));
        // Close R hit (45k <= AA range 66k): pop Q immediately!
        assert!(matches!(ashe_decide(&me, &[close_stunned], &[], AsheWant::Other), Some(AsheCall::PressQ(_))));
        // Trying to walk under enemy tower (tower at 180k, dest 120k is within 75k) -> stop / cast W, never tower dive!
        let tower = (180_000.0, 100_000.0);
        assert!(matches!(ashe_decide(&me, &[far_stunned], &[tower], AsheWant::Move((120_000.0, 100_000.0))), Some(AsheCall::PressW(1, _))));
        let me_no_w = AsheMe { w_ready: false, ..me };
        assert_eq!(ashe_decide(&me_no_w, &[far_stunned], &[tower], AsheWant::Move((120_000.0, 100_000.0))), Some(AsheCall::Step(me.at, "stop at tower edge instead of diving to chase R arrow")));
    }
}
