//! 乐芙兰连招逻辑（Codex P1-01 + PR #903 审查修复）：
//!
//! 1. **按真实命中记录魔印目标（`lb_q_hit` / `lb_rq_hit`）**：
//!    主包 Q 与 RQ 通过 `AddCasterBuff` 将 `league_leblanc_q_mark` / `league_leblanc_rq_mark` 写在施法者自己身上。
//!    本模块在副本 Q / RQ 命中节点挂入原生效果 `league_lowhp:lb_q_hit` 与 `league_lowhp:lb_rq_hit`，向实际命中的
//!    敌方英雄写入按施法者隔离的短时标记 `league_leblanc_qm:{caster}` / `league_leblanc_rqm:{caster}`（210 tick），
//!    并给乐芙兰挂上 `league_leblanc_qt` 表示已建立目标关联；当施法者身上的 `q_mark` / `rq_mark` 被引爆或过期时，
//!    目标判定立即失效。若关联信息缺失（`!q_tracked`），绝不无条件取消原本安全的自动 W。
//! 2. **自动 W 门控（被动侧 `gate_auto_w`）**：
//!    - 原目标阵亡/离开 W 射程、落点在敌方塔下且不达斩杀、自身残血（< 35%）或明显以少打多 → 移除 `q_champ` 取消自动 W；
//!    - R 就绪且 `last_q` 仍在、单体目标在 R 射程内且非密集团战 RW → 暂缓自动 W，保留 `last_q` 交由 AI 钩子打 `Q → RQ → W`；
//!    - R 冷却或安全团战 `Q → W → RW` → 放行自动 W。
//! 3. **AI 钩子 `league_lowhp:leblanc_combo`**：
//!    - `last_q` + R 就绪 + 敌人带本施法者 Q 魔印 → 先按 **R (RQ)**；
//!    - 敌人带本施法者 RQ 魔印 + W 就绪 + 落点安全 → 接 **W** 引爆同一目标；
//!    - `last_w` + R 就绪 + 落点安全且能砸中 ≥ 2 名敌方英雄 → 按 **R (RW)**；
//!    - `last_e` + R 就绪 + 锁链仍连着且剩余控制 ≤ 25 tick → 按 **R (RE)**；
//!    - 锁链已断或 `last_w` 单独冲危险落点时，用有效普攻或安全站位/后撤移动替换原 R 指令，绝不放行 `None`。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{head, wlog, ID};

pub const HERO: &str = "league_leblanc";
pub const PRIORITY: i32 = 110;

pub const Q_CHAMP: &str = "league_leblanc_q_champ";
pub const Q_MARK: &str = "league_leblanc_q_mark";
pub const RQ_MARK: &str = "league_leblanc_rq_mark";
pub const Q_MARK_PREFIX: &str = "league_leblanc_qm:";
pub const RQ_MARK_PREFIX: &str = "league_leblanc_rqm:";
pub const E_TETHER_PREFIX: &str = "league_leblanc_et:";
pub const E_ROOT_PREFIX: &str = "league_leblanc_er:";
pub const Q_TRACKED: &str = "league_leblanc_qt";
pub const MARK_TICKS: usize = 210;
pub const E_TETHER_TICKS: usize = 94;
pub const E_ROOT_TICKS: usize = 90;
pub const W_CD: &str = "league_leblanc_w_cd";
pub const LAST_Q: &str = "league_leblanc_last_q";
pub const LAST_W: &str = "league_leblanc_last_w";
pub const LAST_E: &str = "league_leblanc_last_e";
pub const E_TIE: &str = "league_leblanc_e_tie";
pub const E_HELD: &str = "league_leblanc_e_held";
pub const RET_LIVE: &str = "league_leblanc_ret_live";

pub const Q_RANGE: f64 = 70_000.0;
pub const W_RANGE: f64 = 60_000.0;
pub const R_RANGE: f64 = 70_000.0;
pub const E_RANGE: f64 = 60_000.0;
pub const AA_RANGE: f64 = 52_500.0;
pub const W_BLAST_R: f64 = 24_000.0;
pub const TOWER_REACH: f64 = 75_000.0;
pub const CROWD_R: f64 = 55_000.0;
pub const AWAY: f64 = 10_000.0;

pub const SAFE_W_HP: f64 = 0.35;
pub const TOWER_W_HP: f64 = 0.65;
pub const TOWER_KILL_HP: f64 = 0.25;
pub const RW_HP: f64 = 0.45;
pub const RE_CHAIN_LEFT: u64 = 25;

pub type Pt = (f64, f64);

pub fn dist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

pub fn q_mark_for(caster: usize) -> String {
    format!("{Q_MARK_PREFIX}{caster}")
}

pub fn rq_mark_for(caster: usize) -> String {
    format!("{RQ_MARK_PREFIX}{caster}")
}

pub fn e_tether_for(caster: usize) -> String {
    format!("{E_TETHER_PREFIX}{caster}")
}

pub fn e_root_for(caster: usize) -> String {
    format!("{E_ROOT_PREFIX}{caster}")
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foe {
    pub id: usize,
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub q_mark: bool,
    pub rq_mark: bool,
    /// 本施法者 E 锁链正在牵引该目标（尚未触发二段禁锢）。
    pub e_tethered: bool,
    /// 本施法者 E 锁链已二段禁锢该目标（`Bind 90` 正在生效）。
    pub e_rooted: bool,
    pub cc_left: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub q_ready: bool,
    pub w_ready: bool,
    pub r_ready: bool,
    pub last_q: bool,
    pub last_w: bool,
    pub last_e: bool,
    pub e_active: bool,
    pub ret_live: bool,
    /// `lb_q_hit` 是否已将本次 Q 命中绑定到具体敌方英雄 ID。
    pub q_tracked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoW {
    Allow,
    CancelUnsafe,
    HoldForRq,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    PressR(usize, &'static str),
    PressW(usize, &'static str),
    VetoR(Option<usize>, &'static str),
}

fn under_tower(p: Pt, towers: &[Pt]) -> bool {
    towers.iter().any(|&t| dist(t, p) <= TOWER_REACH)
}

fn count_near(p: Pt, pts: &[Pt], r: f64) -> usize {
    pts.iter().filter(|&&q| dist(p, q) <= r).count()
}

/// 评估踩到 `target` 位置是否安全。
pub fn w_landing_safe(me: &Me, target: &Foe, foes: &[Foe], allies: &[Pt], towers: &[Pt]) -> bool {
    if me.hp < SAFE_W_HP {
        return false;
    }
    if under_tower(target.at, towers) && !(target.hp <= TOWER_KILL_HP && me.hp >= TOWER_W_HP) {
        return false;
    }
    let crowd_r = sk(CROWD_R);
    let enemies_at = foes.iter().filter(|f| dist(target.at, f.at) <= crowd_r).count();
    let allies_at = 1 + count_near(target.at, allies, crowd_r);
    if enemies_at >= allies_at + 2 && target.hp > TOWER_KILL_HP {
        return false;
    }
    true
}

/// 落点能否安全砸中多名敌方英雄（适合 `Q -> W -> RW`）。
pub fn cluster_rw_target(me: &Me, foes: &[Foe], allies: &[Pt], towers: &[Pt]) -> Option<usize> {
    if me.hp < RW_HP {
        return None;
    }
    let reach = sk(R_RANGE);
    let blast = sk(W_BLAST_R);
    foes.iter()
        .filter(|f| dist(me.at, f.at) <= reach + me.r + f.r)
        .filter(|f| w_landing_safe(me, f, foes, allies, towers))
        .map(|f| {
            let hits = foes.iter().filter(|g| dist(f.at, g.at) <= blast + g.r).count();
            (f.id, hits, f.q_mark || f.rq_mark, f.hp)
        })
        .filter(|&(_, hits, _, _)| hits >= 2)
        .max_by(|a, b| a.1.cmp(&b.1).then(a.2.cmp(&b.2)).then(b.3.total_cmp(&a.3)))
        .map(|(id, _, _, _)| id)
}

/// 被动在 `Delayed(24)` 触发自动 W 前的判定：放行、因不安全取消、或为 `Q -> RQ -> W` 暂缓自动 W。
pub fn decide_auto_w(me: &Me, foes: &[Foe], allies: &[Pt], towers: &[Pt]) -> AutoW {
    let w_reach = sk(W_RANGE);
    let r_reach = sk(R_RANGE);
    let q_victim = foes
        .iter()
        .filter(|f| f.q_mark)
        .min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at)));
    let Some(target) = q_victim else {
        // 已追踪到 Q 命中目标但该目标已死/消失 -> 取消自动 W，避免跳向无关单位；
        // 若关联信息本身缺失（未触发 lb_q_hit），除非自身残血否则保留原有自动 W。
        return if me.q_tracked || me.hp < SAFE_W_HP {
            AutoW::CancelUnsafe
        } else {
            AutoW::Allow
        };
    };
    if dist(me.at, target.at) > w_reach + me.r + target.r {
        return AutoW::CancelUnsafe;
    }
    if !w_landing_safe(me, target, foes, allies, towers) {
        return AutoW::CancelUnsafe;
    }
    // 密集团战可打 Q -> W -> RW 时放行自动 W；否则 R 就绪且目标在 R 射程内时先留给 Q -> RQ -> W 单体爆发
    if me.r_ready && me.last_q && dist(me.at, target.at) <= r_reach + me.r + target.r {
        if cluster_rw_target(me, foes, allies, towers).is_none() {
            return AutoW::HoldForRq;
        }
    }
    AutoW::Allow
}

/// AI 钩子的连招决策。
pub fn decide(me: &Me, foes: &[Foe], allies: &[Pt], towers: &[Pt], want_r: bool, want_r_target: Option<usize>) -> Option<Action> {
    let r_reach = sk(R_RANGE);
    let w_reach = sk(W_RANGE);
    let e_reach = sk(E_RANGE);

    // 1. 单体爆发：Q 已命中且 last_q 还在 -> 立刻 RQ 引爆 Q 印记并挂 RQ 印记
    if me.r_ready && me.last_q {
        if let Some(t) = foes
            .iter()
            .filter(|f| f.q_mark && dist(me.at, f.at) <= r_reach + me.r + f.r)
            .min_by(|a, b| a.hp.total_cmp(&b.hp))
        {
            return Some(Action::PressR(t.id, "Q->RQ single-target burst"));
        }
    }

    // 2. RQ 已挂上印记 -> W 安全跟进引爆同一目标的 RQ 印记
    if me.w_ready {
        if let Some(t) = foes
            .iter()
            .filter(|f| f.rq_mark && dist(me.at, f.at) <= w_reach + me.r + f.r)
            .filter(|f| w_landing_safe(me, f, foes, allies, towers))
            .min_by(|a, b| a.hp.total_cmp(&b.hp))
        {
            return Some(Action::PressW(t.id, "RQ->W detonate mimic mark"));
        }
    }

    // 3. 密集团战：last_w + R 就绪且落点安全可命中 >=2 名英雄 -> RW
    if me.r_ready && me.last_w {
        if let Some(id) = cluster_rw_target(me, foes, allies, towers) {
            if !(me.ret_live && me.hp < 0.55) {
                return Some(Action::PressR(id, "W->RW clustered teamfight"));
            }
        }
    }

    // 4. 留人/反打：仅对**本施法者 E 实际禁锢的目标**在其禁锢即将结束（0 < cc_left <= RE_CHAIN_LEFT）时接 RE 续控；
    //    一段牵引中（cc_left == 0）绝不提前交 RE，也绝不误选旁人！
    if me.r_ready && me.last_e {
        if let Some(t) = foes
            .iter()
            .filter(|f| f.e_rooted && f.cc_left > 0 && f.cc_left <= RE_CHAIN_LEFT && dist(me.at, f.at) <= e_reach + me.r + f.r)
            .min_by_key(|f| f.cc_left)
        {
            return Some(Action::PressR(t.id, "E->RE chain tether"));
        }
    }

    // 5. 拦截明显错误的 AI 大招：
    //    - E 链已断却复制 E；
    //    - E 仍在一段牵引中（尚未触发禁锢）或二段禁锢尚余 > RE_CHAIN_LEFT tick（此时基础 AI 按 R 会误选旁人或重叠控制，
    //      必须主动返回 VetoR 替换指令，绝不能返回 None 放行原 R）；
    //    - last_w 单体冲危险落点。
    if want_r {
        if me.last_e {
            let e_chain_live = me.e_active || foes.iter().any(|f| f.e_rooted && f.cc_left > 0);
            let e_victim_in_aa = foes
                .iter()
                .filter(|f| (f.e_tethered || f.e_rooted) && dist(me.at, f.at) <= AA_RANGE + me.r + f.r)
                .min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at)))
                .map(|f| f.id);
            if !e_chain_live {
                let fallback = e_victim_in_aa.or_else(|| {
                    foes.iter()
                        .filter(|f| dist(me.at, f.at) <= AA_RANGE + me.r + f.r)
                        .min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at)))
                        .map(|f| f.id)
                });
                return Some(Action::VetoR(fallback, "RE veto: tether already broken"));
            }
            // 持链/禁锢等待期：仅当被链目标自己在普攻射程内时平 A 它；若被链目标在射程外，
            // 即使附近有旁人 B 也不转火（保持原地等链落地，绝不误打旁人）。
            let why = if foes.iter().any(|f| f.e_rooted && f.cc_left > RE_CHAIN_LEFT) {
                "RE wait: delay R to avoid overlapping E root"
            } else {
                "RE wait: hold R while E tether has not rooted yet"
            };
            return Some(Action::VetoR(e_victim_in_aa, why));
        }
        if me.last_w {
            let target = want_r_target
                .and_then(|id| foes.iter().find(|f| f.id == id))
                .or_else(|| foes.iter().min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at))));
            if let Some(t) = target {
                if !w_landing_safe(me, t, foes, allies, towers) {
                    let fallback = foes
                        .iter()
                        .filter(|f| dist(me.at, f.at) <= AA_RANGE + me.r + f.r)
                        .min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at)))
                        .map(|f| f.id);
                    return Some(Action::VetoR(fallback, "RW veto: unsafe landing spot"));
                }
            }
        }
    }

    None
}

/// 将决策转换为最终合法输入。`VetoR` 必须给出有效替代输入（普攻 / 安全后撤 / 原地停步），绝不返回 `None` 放行危险 R。
pub fn resolve_output(
    act: Action,
    my_at: Pt,
    retreat_pt: Pt,
    mut is_valid: impl FnMut(&InputV1) -> bool,
) -> Option<(InputV1, &'static str)> {
    match act {
        Action::PressR(t, why) => {
            let inp = InputV1::action(InputKindV1::Ult, InputTargetV1::target(t));
            is_valid(&inp).then_some((inp, why))
        }
        Action::PressW(t, why) => {
            let inp = InputV1::action(InputKindV1::Skill2, InputTargetV1::target(t));
            is_valid(&inp).then_some((inp, why))
        }
        Action::VetoR(fallback, why) => {
            if let Some(t) = fallback {
                let atk = InputV1::action(InputKindV1::Attack, InputTargetV1::target(t));
                if is_valid(&atk) {
                    return Some((atk, why));
                }
            }
            let retreat = InputV1::move_to(retreat_pt.0.max(0.0) as u64, retreat_pt.1.max(0.0) as u64);
            if is_valid(&retreat) {
                return Some((retreat, why));
            }
            let stand = InputV1::move_to(my_at.0.max(0.0) as u64, my_at.1.max(0.0) as u64);
            is_valid(&stand).then_some((stand, why))
        }
    }
}

/// 施法者与敌方英雄身上的真实 buff 名称 -> 判断该敌人是否持有本施法者有效的 Q / RQ 魔印。
pub fn has_caster_mark(caster: usize, caster_has_mark: bool, enemy_buffs: &[&str], is_rq: bool) -> bool {
    if !caster_has_mark {
        return false;
    }
    let tag = if is_rq { rq_mark_for(caster) } else { q_mark_for(caster) };
    enemy_buffs.iter().any(|&n| n == tag)
}

// ===================== 运行时：原生命中标记 + 被动门控 + AI 钩子 =====================

fn record_mark_hit(sim: &mut StableSim<'_>, caster: usize, input: InputTargetV1, is_rq: bool) {
    if InputTargetKindV1::from_code(input.kind) != Some(InputTargetKindV1::Target) {
        return;
    }
    let target = input.target_id;
    let Some(my_team) = sim.get_entity(caster).filter(|e| e.is_alive()).map(|e| e.team()) else {
        return;
    };
    let tag = if is_rq { rq_mark_for(caster) } else { q_mark_for(caster) };
    // 先清掉此前其他敌人身上残留的同类魔印，确保不会因为前一个目标残留而错认目标
    let prev: Vec<usize> = (0..sim.entity_count())
        .filter_map(|i| sim.entity_at(i))
        .filter(|u| u.team() != my_team && u.any_buff(|b| b.name() == tag))
        .map(|u| u.id())
        .collect();
    for id in prev {
        sim.entity_remove_buff(id, &tag);
    }
    let is_enemy_champ = sim
        .get_entity(target)
        .is_some_and(|u| u.is_alive() && u.is_champion() && u.team() != my_team);
    if is_enemy_champ {
        sim.add_buff(target, &BuffV1::timed(&tag, MARK_TICKS));
        if !is_rq {
            sim.entity_remove_buff(caster, Q_TRACKED);
            sim.add_buff(caster, &BuffV1::timed(Q_TRACKED, MARK_TICKS));
        }
    } else if !is_rq {
        sim.entity_remove_buff(caster, Q_TRACKED);
    }
}

/// 施法者与敌方英雄身上的真实 buff 名称 -> 判断该敌人是否被本施法者 E 牵引或 E 禁锢。
pub fn has_caster_e_state(caster: usize, caster_e_held: bool, enemy_buffs: &[&str]) -> (bool, bool) {
    let et = e_tether_for(caster);
    let er = e_root_for(caster);
    (caster_e_held && enemy_buffs.iter().any(|&n| n == et), enemy_buffs.iter().any(|&n| n == er))
}

fn record_e_phase(sim: &mut StableSim<'_>, caster: usize, input: InputTargetV1, is_root: bool) {
    if InputTargetKindV1::from_code(input.kind) != Some(InputTargetKindV1::Target) {
        return;
    }
    let target = input.target_id;
    let Some(my_team) = sim.get_entity(caster).filter(|e| e.is_alive()).map(|e| e.team()) else {
        return;
    };
    let et = e_tether_for(caster);
    let er = e_root_for(caster);
    let clear_tag = if is_root { &er } else { &et };
    let prev: Vec<usize> = (0..sim.entity_count())
        .filter_map(|i| sim.entity_at(i))
        .filter(|u| u.team() != my_team && (u.any_buff(|b| b.name() == clear_tag) || (is_root && u.any_buff(|b| b.name() == et))))
        .map(|u| u.id())
        .collect();
    for id in prev {
        sim.entity_remove_buff(id, clear_tag);
        if is_root {
            sim.entity_remove_buff(id, &et);
        }
    }
    if sim
        .get_entity(target)
        .is_some_and(|u| u.is_alive() && u.is_champion() && u.team() != my_team)
    {
        if is_root {
            sim.add_buff(target, &BuffV1::timed(&er, E_ROOT_TICKS));
        } else {
            sim.add_buff(target, &BuffV1::timed(&et, E_TETHER_TICKS));
        }
    }
}

struct EHitFx;
impl StableEffectType for EHitFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        record_e_phase(sim, caster, input, false);
    }
}

struct ERootFx;
impl StableEffectType for ERootFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        record_e_phase(sim, caster, input, true);
    }
}

struct QHitFx;
impl StableEffectType for QHitFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        record_mark_hit(sim, caster, input, false);
    }
}

struct RqHitFx;
impl StableEffectType for RqHitFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        record_mark_hit(sim, caster, input, true);
    }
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

fn has_buff(e: &StableEntity<'_, '_>, name: &str) -> bool {
    e.any_buff(|b| b.name() == name)
}

fn ready(e: &StableEntity<'_, '_>, slot: SkillSlotV1) -> bool {
    e.cooldown(slot).is_some_and(|c| c.unlocked && (c.remaining == 0 || c.charges > 0))
}

fn cc_left(e: &StableEntity<'_, '_>) -> u64 {
    (0..e.cc_count())
        .filter_map(|i| e.cc_at(i))
        .filter(|c| HARD_CC.iter().any(|k| k.code() == c.kind))
        .map(|c| c.tick)
        .max()
        .unwrap_or(0)
}

fn snapshot(sim: &StableSim<'_>, me: usize) -> Option<(Me, Vec<Foe>, Vec<Pt>, Vec<Pt>)> {
    let e = sim.get_entity(me)?;
    if !e.is_alive() {
        return None;
    }
    let (hp, max) = e.hp();
    let (x, y) = e.pos();
    let team = e.team();
    let w_cd = has_buff(&e, W_CD);
    let caster_q_mark = has_buff(&e, Q_MARK);
    let caster_rq_mark = has_buff(&e, RQ_MARK);
    let caster_e_held = has_buff(&e, E_HELD);
    let q_tag = q_mark_for(me);
    let rq_tag = rq_mark_for(me);
    let et_tag = e_tether_for(me);
    let er_tag = e_root_for(me);
    let m = Me {
        at: (x as f64, y as f64),
        r: e.radius() as f64,
        hp: if max > 0 { hp as f64 / max as f64 } else { 1.0 },
        q_ready: ready(&e, SkillSlotV1::Skill),
        w_ready: !w_cd && ready(&e, SkillSlotV1::Skill2),
        r_ready: ready(&e, SkillSlotV1::Ult),
        last_q: has_buff(&e, LAST_Q),
        last_w: has_buff(&e, LAST_W),
        last_e: has_buff(&e, LAST_E),
        e_active: has_buff(&e, E_TIE) || caster_e_held,
        ret_live: has_buff(&e, RET_LIVE),
        q_tracked: has_buff(&e, Q_TRACKED),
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
            if u.is_champion() && u.id() != me {
                allies.push(pt);
            }
            continue;
        }
        if u.is_tower() {
            towers.push(pt);
        } else if u.is_champion() && u.is_targetable() && sim.is_visible(team, u.id()) {
            let (uhp, umax) = u.hp();
            let ccl = cc_left(&u);
            foes.push(Foe {
                id: u.id(),
                at: pt,
                r: u.radius() as f64,
                hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                q_mark: caster_q_mark && has_buff(&u, &q_tag),
                rq_mark: caster_rq_mark && has_buff(&u, &rq_tag),
                e_tethered: caster_e_held && has_buff(&u, &et_tag),
                e_rooted: has_buff(&u, &er_tag) && ccl > 0,
                cc_left: ccl,
            });
        }
    }
    Some((m, foes, allies, towers))
}

/// 乐芙兰被动 `on_update` 中调用：在 `Delayed(24)` 触发自动 W 前检查 `q_champ`。
pub fn gate_auto_w(sim: &mut StableSim<'_>, me: usize) {
    let has_q_champ = sim.get_entity(me).is_some_and(|e| e.is_alive() && has_buff(&e, Q_CHAMP));
    if !has_q_champ {
        return;
    }
    let Some((m, foes, allies, towers)) = snapshot(sim, me) else { return };
    match decide_auto_w(&m, &foes, &allies, &towers) {
        AutoW::Allow => {}
        AutoW::CancelUnsafe | AutoW::HoldForRq => {
            sim.entity_remove_buff(me, Q_CHAMP);
        }
    }
}

fn walking_away(base: Option<InputV1>, me: Pt, to: Pt) -> bool {
    base.is_some_and(|b| {
        b.kind == InputKindV1::Move.code() && dist((b.x as f64, b.y as f64), to) > dist(me, to) + AWAY
    })
}

#[derive(Clone, Default)]
pub struct LeBlancCombo {
    recalling: bool,
    logs: usize,
}

impl StablePlayerAi for LeBlancCombo {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:leblanc_combo")
    }

    fn priority(&self) -> i32 {
        PRIORITY
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name == HERO
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        self.recalling = match base {
            Some(b) => b.kind == InputKindV1::Return.code(),
            None => self.recalling,
        };
        if self.recalling {
            return None;
        }
        let want_r = base.is_some_and(|b| b.kind == InputKindV1::Ult.code());
        let want_r_target = base
            .filter(|_| want_r)
            .and_then(|b| (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target)).then_some(b.target.target_id));
        let player = ctx.player_id();
        let (act, my_at, retreat_pt, line) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            let id = e.id();
            if !e.is_alive()
                || (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| STOP.iter().any(|k| k.code() == c.kind)))
            {
                return None;
            }
            let (m, foes, allies, towers) = snapshot(&sim, id)?;
            let a = decide(&m, &foes, &allies, &towers, want_r, want_r_target)?;
            if let Action::PressR(t, _) | Action::PressW(t, _) = a {
                if foes.iter().find(|f| f.id == t).is_some_and(|f| walking_away(base, m.at, f.at)) {
                    return None;
                }
            }
            // 若正在维持 E 牵引/禁锢等待续链，原地保持距离以免往友军后撤把链拉断
            let holding_e_chain = matches!(a, Action::VetoR(..))
                && (m.e_active || foes.iter().any(|f| f.e_tethered || f.e_rooted));
            let retreat_pt = if holding_e_chain {
                m.at
            } else {
                allies
                    .iter()
                    .copied()
                    .min_by(|p, q| dist(m.at, *p).total_cmp(&dist(m.at, *q)))
                    .unwrap_or(m.at)
            };
            (a, m.at, retreat_pt, head(&sim, id))
        };
        let (input, why) = resolve_output(act, my_at, retreat_pt, |inp| ctx.is_valid_input(inp))?;
        self.logs += 1;
        if self.logs <= 40 || self.logs % 100 == 0 {
            wlog(format!("{line} LEBLANC COMBO #{}: {why}", self.logs));
        }
        Some(input)
    }
}

pub fn register(module: &mut StableMod) {
    module.add_native_effect(format!("{ID}:lb_q_hit"), QHitFx);
    module.add_native_effect(format!("{ID}:lb_rq_hit"), RqHitFx);
    module.add_native_effect(format!("{ID}:lb_e_hit"), EHitFx);
    module.add_native_effect(format!("{ID}:lb_e_root"), ERootFx);
    module.add_player_input_ai(LeBlancCombo::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 模拟真实技能写入：施法者拥有 `q_mark`/`rq_mark`，被命中的具体目标拿到 `league_leblanc_qm:{caster}`/`rqm:{caster}`。
    struct SimState {
        caster: usize,
        caster_buffs: Vec<String>,
        enemy_buffs: std::collections::HashMap<usize, Vec<String>>,
    }

    impl SimState {
        fn new(caster: usize) -> Self {
            Self { caster, caster_buffs: Vec::new(), enemy_buffs: Default::default() }
        }

        fn apply_q_hit(&mut self, victim: usize) {
            let tag = q_mark_for(self.caster);
            for bs in self.enemy_buffs.values_mut() {
                bs.retain(|b| b != &tag);
            }
            self.enemy_buffs.entry(victim).or_default().push(tag);
            for b in [Q_MARK, Q_CHAMP, LAST_Q, Q_TRACKED] {
                if !self.caster_buffs.iter().any(|x| x == b) {
                    self.caster_buffs.push(b.to_string());
                }
            }
        }

        fn apply_rq_hit(&mut self, victim: usize) {
            // RQ 引爆原 Q 魔印并挂上 RQ 魔印
            self.caster_buffs.retain(|b| b != Q_MARK && b != LAST_Q);
            let tag = rq_mark_for(self.caster);
            for bs in self.enemy_buffs.values_mut() {
                bs.retain(|b| b != &tag);
            }
            self.enemy_buffs.entry(victim).or_default().push(tag);
            self.caster_buffs.push(RQ_MARK.to_string());
        }

        fn build_me(&self, r_ready: bool, w_ready: bool) -> Me {
            let has = |n: &str| self.caster_buffs.iter().any(|b| b == n);
            Me {
                at: (100_000.0, 100_000.0),
                r: 3_000.0,
                hp: 0.9,
                q_ready: false,
                w_ready,
                r_ready,
                last_q: has(LAST_Q),
                last_w: has(LAST_W),
                last_e: has(LAST_E),
                e_active: has(E_TIE) || has(E_HELD),
                ret_live: has(RET_LIVE),
                q_tracked: has(Q_TRACKED),
            }
        }

        fn apply_e_hit(&mut self, victim: usize) {
            let tag = e_tether_for(self.caster);
            for bs in self.enemy_buffs.values_mut() {
                bs.retain(|b| b != &tag);
            }
            self.enemy_buffs.entry(victim).or_default().push(tag);
            for b in [E_HELD, LAST_E] {
                if !self.caster_buffs.iter().any(|x| x == b) {
                    self.caster_buffs.push(b.to_string());
                }
            }
        }

        fn apply_e_root(&mut self, victim: usize) {
            // 真实数据：E 触发禁锢时先移除施法者身上的 e_held，再给目标挂 Bind(90) 与 lb_e_root
            self.caster_buffs.retain(|b| b != E_HELD && b != E_TIE);
            let et = e_tether_for(self.caster);
            let er = e_root_for(self.caster);
            for bs in self.enemy_buffs.values_mut() {
                bs.retain(|b| b != &et && b != &er);
            }
            self.enemy_buffs.entry(victim).or_default().push(er);
        }

        fn build_foe(&self, id: usize, x: f64, hp: f64) -> Foe {
            self.build_foe_cc(id, x, hp, 0)
        }

        fn build_foe_cc(&self, id: usize, x: f64, hp: f64, cc_left: u64) -> Foe {
            let has_c = |n: &str| self.caster_buffs.iter().any(|b| b == n);
            let eb: Vec<&str> = self.enemy_buffs.get(&id).map_or_else(Vec::new, |v| v.iter().map(String::as_str).collect());
            let (e_tethered, e_rooted_mark) = has_caster_e_state(self.caster, has_c(E_HELD), &eb);
            Foe {
                id,
                at: (x, 100_000.0),
                r: 3_000.0,
                hp,
                q_mark: has_caster_mark(self.caster, has_c(Q_MARK), &eb, false),
                rq_mark: has_caster_mark(self.caster, has_c(RQ_MARK), &eb, true),
                e_tethered,
                e_rooted: e_rooted_mark && cc_left > 0,
                cc_left,
            }
        }
    }

    #[test]
    fn real_q_hit_keeps_auto_w_when_r_on_cd_and_chains_q_rq_w_when_r_ready() {
        let mut st = SimState::new(7);
        st.apply_q_hit(1);
        let f1 = st.build_foe(1, 140_000.0, 0.8);
        let mut f2 = st.build_foe(2, 120_000.0, 0.7);
        f2.at = (120_000.0, 145_000.0); // 站在旁边但未与 #1 聚团，也不继承魔印
        assert!(f1.q_mark && !f2.q_mark);

        // R 冷却时，安全 1v1 必须保留原有自动 W（绝不能误删 q_champ）
        assert_eq!(decide_auto_w(&st.build_me(false, true), &[f1], &[], &[]), AutoW::Allow);

        // R 就绪且未聚团时，单体先暂缓自动 W -> 接 RQ 打 #1 -> RQ 命中 #1 后 W 仍跟进同一人 #1
        let m_r = st.build_me(true, true);
        assert_eq!(decide_auto_w(&m_r, &[f1, f2], &[(105_000.0, 100_000.0)], &[]), AutoW::HoldForRq);
        let act_r = decide(&m_r, &[f1, f2], &[], &[], false, None).expect("press RQ");
        assert_eq!(act_r, Action::PressR(1, "Q->RQ single-target burst"));
        let (inp_r, _) = resolve_output(act_r, m_r.at, m_r.at, |_| true).unwrap();
        assert_eq!(inp_r.kind, InputKindV1::Ult.code());
        assert_eq!(inp_r.target.target_id, 1);

        st.apply_rq_hit(1);
        let f1_rq = st.build_foe(1, 140_000.0, 0.45);
        let mut f2_rq = st.build_foe(2, 120_000.0, 0.7);
        f2_rq.at = (120_000.0, 145_000.0);
        assert!(!f1_rq.q_mark && f1_rq.rq_mark && !f2_rq.rq_mark);
        let m_w = st.build_me(false, true);
        let act_w = decide(&m_w, &[f1_rq, f2_rq], &[(105_000.0, 100_000.0)], &[], false, None).expect("press W");
        assert_eq!(act_w, Action::PressW(1, "RQ->W detonate mimic mark"));
        let (inp_w, _) = resolve_output(act_w, m_w.at, m_w.at, |_| true).unwrap();
        assert_eq!(inp_w.kind, InputKindV1::Skill2.code());
        assert_eq!(inp_w.target.target_id, 1);
    }

    #[test]
    fn dead_q_victim_cancels_auto_w_without_transferring_mark_and_missing_tracking_does_not_break_auto_w() {
        let mut st = SimState::new(7);
        st.apply_q_hit(1);
        // 原目标 #1 已死亡，场上只剩靠近的 #2 -> 绝不把魔印转给 #2，取消自动 W
        let f2 = st.build_foe(2, 120_000.0, 0.8);
        assert!(!f2.q_mark);
        assert_eq!(decide_auto_w(&st.build_me(false, true), &[f2], &[], &[]), AutoW::CancelUnsafe);

        // 关联信息缺失（未写 q_tracked）时，不无条件取消原本安全的自动 W
        let mut untracked = st.build_me(false, true);
        untracked.q_tracked = false;
        assert_eq!(decide_auto_w(&untracked, &[f2], &[], &[]), AutoW::Allow);
    }

    #[test]
    fn veto_dangerous_rw_out_of_aa_range_emits_valid_move_instead_of_none() {
        let mut m = SimState::new(7).build_me(true, false);
        m.last_w = true;
        // 唯一敌人在普攻范围外（60_000 > 52_500）、RW 范围内且站在敌方防御塔下
        let under_tower = Foe {
            id: 1,
            at: (160_000.0, 100_000.0),
            r: 3_000.0,
            hp: 0.8,
            q_mark: false,
            rq_mark: false,
            e_tethered: false,
            e_rooted: false,
            cc_left: 0,
        };
        let towers = [(165_000.0, 100_000.0)];
        let act = decide(&m, &[under_tower], &[], &towers, true, Some(1)).expect("veto unsafe RW");
        assert_eq!(act, Action::VetoR(None, "RW veto: unsafe landing spot"));
        // 最终输出指令必须是有效的移动/停步，绝不能返回 None 让危险 R 透传执行！
        let (inp, _) = resolve_output(act, m.at, (70_000.0, 100_000.0), |_| true).expect("must emit replacement input");
        assert_eq!(inp.kind, InputKindV1::Move.code());
        assert_ne!(inp.kind, InputKindV1::Ult.code());
    }

    #[test]
    fn e_to_re_tracks_actual_chained_target_and_chains_at_root_expiry_never_bystander() {
        let mut st = SimState::new(7);
        // E 链住 40_000 外的 A (#1)，20_000 处站着旁人 B (#2)；一段牵引尚未触发禁锢（两人 cc_left == 0）
        st.apply_e_hit(1);
        let a_teth = st.build_foe_cc(1, 140_000.0, 0.8, 0);
        let b_near = st.build_foe_cc(2, 120_000.0, 0.7, 0);
        assert!(a_teth.e_tethered && !a_teth.e_rooted && !b_near.e_tethered);
        let m_teth = st.build_me(true, true);
        // 无基础 R 指令时等待；基础 AI 想对旁人 B 放 R 时必须主动拦截（绝不返回 None 放行！）
        assert_eq!(decide(&m_teth, &[a_teth, b_near], &[], &[], false, None), None);
        let veto_teth = decide(&m_teth, &[a_teth, b_near], &[], &[], true, Some(2)).expect("must veto premature RE on B");
        assert!(matches!(veto_teth, Action::VetoR(Some(1), _)));
        let (inp_teth, _) = resolve_output(veto_teth, m_teth.at, m_teth.at, |_| true).unwrap();
        assert_ne!(inp_teth.kind, InputKindV1::Ult.code());

        // E 二段触发禁锢：数据清掉 e_held、给 A (#1) 挂 90 tick 禁锢 + lb_e_root
        st.apply_e_root(1);
        let m_rooted = st.build_me(true, true);
        assert!(!m_rooted.e_active, "real kit removes e_held right as Bind(90) lands");
        // 刚禁锢还剩 70 tick -> 无基础 R 时等待；基础 AI 想提前放 R 时必须主动拦截防控制重叠！
        let a_fresh = st.build_foe_cc(1, 140_000.0, 0.7, 70);
        assert_eq!(decide(&m_rooted, &[a_fresh, b_near], &[], &[], false, None), None);
        let veto_early = decide(&m_rooted, &[a_fresh, b_near], &[], &[], true, Some(1)).expect("must hold overlapping RE at 70t");
        assert!(matches!(veto_early, Action::VetoR(Some(1), _)));
        let (inp_early, _) = resolve_output(veto_early, m_rooted.at, m_rooted.at, |_| true).unwrap();
        assert_ne!(inp_early.kind, InputKindV1::Ult.code());

        // 禁锢剩 20 tick -> 即便基础 AI 想对旁人 B 放 R，也精准改到实际被禁锢的 A (#1) 身上！
        let a_ending = st.build_foe_cc(1, 140_000.0, 0.7, 20);
        assert_eq!(
            decide(&m_rooted, &[a_ending, b_near], &[], &[], true, Some(2)),
            Some(Action::PressR(1, "E->RE chain tether"))
        );

        // 四轮复审回归：E 牵引 60_000 外的 A（超出普攻射程 58_500），旁人 B 在 20_000 处且基础 AI 想对 B 放 R ->
        // 必须原地保持（VetoR(None) -> Move(my_at)），绝不转火平 A 旁人 B！
        let mut st2 = SimState::new(7);
        st2.apply_e_hit(1);
        let a_far = st2.build_foe_cc(1, 160_000.0, 0.8, 0);
        let b_close = st2.build_foe_cc(2, 120_000.0, 0.7, 0);
        let m_far = st2.build_me(true, true);
        let hold_far = decide(&m_far, &[a_far, b_close], &[], &[], true, Some(2)).expect("must hold R while tethering far A");
        assert_eq!(hold_far, Action::VetoR(None, "RE wait: hold R while E tether has not rooted yet"));
        let (inp_far, _) = resolve_output(hold_far, m_far.at, m_far.at, |_| true).unwrap();
        assert_eq!(inp_far.kind, InputKindV1::Move.code());
    }

    #[test]
    fn override_injects_q_rq_and_e_native_mark_trackers() {
        let copy = include_str!("../override/league_leblanc.data_champion");
        assert!(copy.contains("\"effect_ref\": \"league_lowhp:lb_q_hit\""));
        assert!(copy.contains("\"effect_ref\": \"league_lowhp:lb_rq_hit\""));
        assert!(copy.contains("\"effect_ref\": \"league_lowhp:lb_e_hit\""));
        assert!(copy.contains("\"effect_ref\": \"league_lowhp:lb_e_root\""));
        assert!(q_mark_for(999_999).len() <= BUFF_NAME_CAP);
        assert!(rq_mark_for(999_999).len() <= BUFF_NAME_CAP);
        assert!(e_tether_for(999_999).len() <= BUFF_NAME_CAP);
        assert!(e_root_for(999_999).len() <= BUFF_NAME_CAP);
    }
}
