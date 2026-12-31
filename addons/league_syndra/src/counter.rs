//! 辛德拉主动反击 AI 钩子（`league_syndra:counter`，第三层反击连招）：
//!
//! 1. **瞬发 E-Q 反推打断突进**（如鳄鱼 E 贴脸、剑姬 Q、卡蜜尔 E、卡莉丝塔跳等）：
//!    - 被动 `league_syndra:grab` 与本钩子共用 [`counter_rules::ThreatRadar`]，以职业选手级反应延迟
//!      （`REACT_TICKS = 2` tick ≈ 33 ms）确认朝辛德拉突进（或已压入 `PEEL_DANGER` 贴脸圈）的
//!      非不可阻挡敌方英雄。
//!    - 被动在 E 未进入冷却（`league_syndra_e_cd` 不在）时挂出 4 tick 的 `league_syndra_rush_e`；
//!      本钩子看到 `rush_e` 与威胁立即按 `Skill`（Q 槽 -> 触发副本的瞬发 E-Q：第 1 tick 直接打出
//!      E 击退中断突进，同时 2 tick 瞬落 Q 法球并在第 5 tick 推出 `e_go` 接 1.25 秒眩晕）；若 Q
//!      在冷却而 W 槽就绪，则按 `Skill2` 触发瞬发 E 反推。
//!    - 与普通 E 共享完整的 840 tick `e_cd`，零额外伤害/冷却，不反击 `cc_immune` 不可阻挡大招，
//!      不透视野/隐身。
//! 2. **留技能纪律（Hold Discipline）**：
//!    - 当 E 就绪且 `HOLD_THREAT_R`（65000）内有未被硬控的敌方英雄正在威胁辛德拉时，若引擎默认
//!      AI 企图把 Q / W 交在小兵或野怪身上（会把宝贵的 14 秒 E 冷却白白打掉），将其改写为普攻清兵
//!      或走位拉扯；对敌方英雄的正常消耗/对拼完全放行。

use counter_rules::{
    can_cast, has_buff, head, slot_ready, who, PressOutcome, Presses, Pt, Threat, ThreatKind,
    ThreatRadar, COUNTER_PRIORITY, DEFAULT_REACT_TICKS,
};
use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{wlog, ID};

pub const HERO: &str = "league_syndra";
pub const PRIORITY: i32 = COUNTER_PRIORITY;
/// 职业选手级反应延迟（tick）。
pub const REACT_TICKS: usize = DEFAULT_REACT_TICKS;
/// E 击退扇形长度（与 `build_syndra.P['e_len']` 一致，`make_override.py` 核对）。
pub const E_LEN: usize = 70_000;
/// Q 施法射程（与 `build_syndra.P['q_range']` 一致，`make_override.py` 核对）。
pub const Q_RANGE: usize = 80_000;
/// 贴脸危险半径（应对闪现贴脸、慢速近身突进等，大地图随 `sk()` 缩放）。
pub const PEEL_DANGER: f64 = 32_000.0;
/// 留技能纪律警戒半径：有敌方英雄在此距离内威胁时不把 E 浪费在小兵身上（大地图随 `sk()` 缩放）。
pub const HOLD_THREAT_R: f64 = 65_000.0;
/// 被动挂出的瞬发 E-Q 标记（4 tick，只在威胁确认且 E 就绪时点亮）。
pub const RUSH_E_BUFF: &str = "league_syndra_rush_e";
pub const E_CD_BUFF: &str = "league_syndra_e_cd";
pub const RUSH_E_TICKS: usize = 4;

/// 这一 tick 辛德拉自身的关键状态（纯数据，便于单元测试）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeState {
    pub at: Pt,
    pub q_ready: bool,
    pub w_ready: bool,
    pub e_ready: bool,
    pub rush_armed: bool,
}

/// 引擎默认 AI 本帧打算做什么（仅提取留技能纪律所需字段）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BaseAction {
    pub is_skill_or_w: bool,
    pub target_id: Option<usize>,
    pub target_is_champion: bool,
}

/// 本钩子做出的反击/留技能决策。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CounterDecision {
    /// 按 Q 槽触发瞬发 E-Q（立即击退 + 瞬球眩晕）。
    FastEq(Threat),
    /// Q 冷却时按 W 槽触发瞬发 E 反推。
    FastE(Threat),
    /// 拦截默认 AI 对小兵/野怪的 Q/W，改用普攻或走位以保留 E 应对身边威胁。
    HoldCast { target_id: Option<usize> },
}

/// 被动与 AI 共用的威胁筛选：优先抓朝辛德拉突进的敌方（`E_LEN` 内、满足 `REACT_TICKS`），
/// 其次抓已经压入 `PEEL_DANGER` 贴脸圈的敌方；均排除不可阻挡（`cc_immune`）。
pub fn rush_target(radar: &ThreatRadar, here: Pt) -> Option<Threat> {
    if let Some(t) = radar.incoming_dashes(here, sk(E_LEN as f64), REACT_TICKS, false).into_iter().next() {
        return Some(t);
    }
    radar.face_dives(here, sk(PEEL_DANGER), false).into_iter().next()
}

/// 纯决策函数：先判断是否需要瞬发 E-Q / 瞬发 E 反制，否则检查是否需要留技能纪律。
pub fn decide(me: &MeState, radar: &ThreatRadar, base: BaseAction) -> Option<CounterDecision> {
    if me.e_ready && me.rush_armed {
        if let Some(t) = rush_target(radar, me.at) {
            if me.q_ready {
                return Some(CounterDecision::FastEq(t));
            }
            if me.w_ready {
                return Some(CounterDecision::FastE(t));
            }
        }
    }
    if me.e_ready
        && base.is_skill_or_w
        && !base.target_is_champion
        && radar.live_threat_within(me.at, sk(HOLD_THREAT_R))
    {
        return Some(CounterDecision::HoldCast { target_id: base.target_id });
    }
    None
}

#[derive(Clone, Default)]
pub struct CounterAi {
    radar: ThreatRadar,
    recalling: bool,
    presses: Presses,
}

impl StablePlayerAi for CounterAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:counter")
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
        let player = ctx.player_id();
        let tick = ctx.tick();

        // 无论本帧是否能出手，都先推进雷达，避免断帧丢失突进初速度
        let (decision, my_id, line) = {
            let sim = ctx.sim()?;
            let me = sim.get_player(player)?.champion()?;
            let team = me.team();
            self.radar.update_from_sim(&sim, team, true);
            if self.recalling || self.presses.is_backing_off(tick) || !can_cast(&me) {
                return None;
            }
            let here = counter_rules::entity_pos(&me);
            let state = MeState {
                at: here,
                q_ready: slot_ready(&me, SkillSlotV1::Skill),
                w_ready: slot_ready(&me, SkillSlotV1::Skill2),
                e_ready: !has_buff(&me, E_CD_BUFF),
                rush_armed: has_buff(&me, RUSH_E_BUFF),
            };
            let base_action = match base {
                Some(b)
                    if b.kind == InputKindV1::Skill.code() || b.kind == InputKindV1::Skill2.code() =>
                {
                    let tid = (InputTargetKindV1::from_code(b.target.kind)
                        == Some(InputTargetKindV1::Target))
                    .then_some(b.target.target_id);
                    let is_champ = tid.is_some_and(|id| {
                        sim.get_entity(id).is_some_and(|e| e.is_champion())
                    });
                    BaseAction { is_skill_or_w: true, target_id: tid, target_is_champion: is_champ }
                }
                _ => BaseAction::default(),
            };
            let decision = decide(&state, &self.radar, base_action)?;
            let my_id = me.id();
            let line = match decision {
                CounterDecision::FastEq(t) => {
                    let why = match t.kind {
                        ThreatKind::IncomingDash => {
                            format!("incoming dash {:.0}/t (walk {:.0}, {}t)", t.step, t.walk, t.seen_ticks)
                        }
                        _ => format!("face dive dist {:.0}", t.dist),
                    };
                    format!(
                        "{} COUNTER FAST-EQ on {} (dist {:.0}, {why})",
                        head(&sim, my_id),
                        who(&sim, t.foe_id),
                        t.dist
                    )
                }
                CounterDecision::FastE(t) => format!(
                    "{} COUNTER FAST-E (W-slot) on {} (dist {:.0}, step {:.0}/t)",
                    head(&sim, my_id),
                    who(&sim, t.foe_id),
                    t.dist,
                    t.step
                ),
                CounterDecision::HoldCast { target_id } => format!(
                    "{} HOLD E: suppressed minion skill on {:?} while enemy threatens within {:.0}",
                    head(&sim, my_id),
                    target_id,
                    sk(HOLD_THREAT_R)
                ),
            };
            (decision, my_id, line)
        };

        match decision {
            CounterDecision::FastEq(t) => {
                let inp = InputV1::action(InputKindV1::Skill, InputTargetV1::target(t.foe_id));
                if !ctx.is_valid_input(&inp) {
                    return None;
                }
                match self.presses.record("syndra_fast_eq", tick) {
                    PressOutcome::First => {
                        wlog(&line);
                        counter_rules::log_event("syndra_fast_eq", &line);
                        Some(inp)
                    }
                    PressOutcome::Retry(_) => Some(inp),
                    PressOutcome::Backoff { first, tries } => {
                        let msg = format!(
                            "{line}: pressed {tries} ticks since t={first} not taken (#{my_id}), backing off"
                        );
                        wlog(&msg);
                        counter_rules::log_event("syndra_backoff", &msg);
                        None
                    }
                }
            }
            CounterDecision::FastE(t) => {
                let inp = InputV1::action(InputKindV1::Skill2, InputTargetV1::target(t.foe_id));
                if !ctx.is_valid_input(&inp) {
                    return None;
                }
                match self.presses.record("syndra_fast_e", tick) {
                    PressOutcome::First => {
                        wlog(&line);
                        counter_rules::log_event("syndra_fast_e", &line);
                        Some(inp)
                    }
                    PressOutcome::Retry(_) => Some(inp),
                    PressOutcome::Backoff { first, tries } => {
                        let msg = format!(
                            "{line}: pressed {tries} ticks since t={first} not taken (#{my_id}), backing off"
                        );
                        wlog(&msg);
                        counter_rules::log_event("syndra_backoff", &msg);
                        None
                    }
                }
            }
            CounterDecision::HoldCast { target_id } => {
                if let Some(tid) = target_id {
                    let aa = InputV1::action(InputKindV1::Attack, InputTargetV1::target(tid));
                    if ctx.is_valid_input(&aa) {
                        counter_rules::log_event("syndra_hold_e", &line);
                        return Some(aa);
                    }
                }
                if let Some(kite) = ctx.run_away_without_skill_input() {
                    if ctx.is_valid_input(&kite) {
                        counter_rules::log_event("syndra_hold_e", &line);
                        return Some(kite);
                    }
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use counter_rules::FoeSample;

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

    fn me_ready() -> MeState {
        MeState { at: (0.0, 0.0), q_ready: true, w_ready: true, e_ready: true, rush_armed: true }
    }

    #[test]
    fn renekton_e_triggers_fast_eq_after_reaction_delay() {
        let mut radar = ThreatRadar::default();
        // 鳄鱼从 56000 处起手 E（4000/tick）冲向辛德拉
        radar.update(100, &[sample(10, (56_000.0, 0.0))]);
        radar.update(101, &[sample(10, (52_000.0, 0.0))]);
        // 1 tick 尚在职业级反应延迟内
        assert_eq!(decide(&me_ready(), &radar, BaseAction::default()), None);

        // 2 tick 确认突进 -> 瞬发 E-Q
        radar.update(102, &[sample(10, (48_000.0, 0.0))]);
        let d = decide(&me_ready(), &radar, BaseAction::default());
        assert!(matches!(d, Some(CounterDecision::FastEq(t)) if t.foe_id == 10));
    }

    #[test]
    fn falls_back_to_fast_e_on_w_slot_when_q_on_cd() {
        let mut radar = ThreatRadar::default();
        radar.update(10, &[sample(5, (50_000.0, 0.0))]);
        radar.update(11, &[sample(5, (46_000.0, 0.0))]);
        radar.update(12, &[sample(5, (42_000.0, 0.0))]);
        let me = MeState { q_ready: false, ..me_ready() };
        let d = decide(&me, &radar, BaseAction::default());
        assert!(matches!(d, Some(CounterDecision::FastE(t)) if t.foe_id == 5));
    }

    #[test]
    fn never_fires_fast_eq_on_unstoppable_or_when_e_on_cd_or_unarmed() {
        let mut radar = ThreatRadar::default();
        radar.update(10, &[FoeSample { cc_immune: true, ..sample(7, (45_000.0, 0.0)) }]);
        radar.update(11, &[FoeSample { cc_immune: true, ..sample(7, (41_000.0, 0.0)) }]);
        radar.update(12, &[FoeSample { cc_immune: true, ..sample(7, (37_000.0, 0.0)) }]);
        assert_eq!(decide(&me_ready(), &radar, BaseAction::default()), None);

        // 非不可阻挡但 E 在冷却或被动未挂 rush_e
        radar.update(20, &[sample(8, (45_000.0, 0.0))]);
        radar.update(21, &[sample(8, (41_000.0, 0.0))]);
        radar.update(22, &[sample(8, (37_000.0, 0.0))]);
        assert_eq!(decide(&MeState { e_ready: false, ..me_ready() }, &radar, BaseAction::default()), None);
        assert_eq!(decide(&MeState { rush_armed: false, ..me_ready() }, &radar, BaseAction::default()), None);
    }

    #[test]
    fn hold_discipline_blocks_minion_cast_when_diver_threatens_but_allows_champion_poke() {
        let mut radar = ThreatRadar::default();
        // 鳄鱼在 55000 处虎视眈眈（未突进也未贴脸）
        radar.update(50, &[sample(2, (55_000.0, 0.0))]);
        radar.update(51, &[sample(2, (54_500.0, 0.0))]);
        let me = MeState { rush_armed: false, ..me_ready() };
        // 默认 AI 想对小兵放技能 -> 拦截留 E
        let on_minion = BaseAction { is_skill_or_w: true, target_id: Some(99), target_is_champion: false };
        assert_eq!(decide(&me, &radar, on_minion), Some(CounterDecision::HoldCast { target_id: Some(99) }));
        // 默认 AI 想对英雄放技能 -> 放行消耗
        let on_champ = BaseAction { is_skill_or_w: true, target_id: Some(2), target_is_champion: true };
        assert_eq!(decide(&me, &radar, on_champ), None);
        // E 已经在冷却 -> 放行清兵
        let e_down = MeState { e_ready: false, rush_armed: false, ..me_ready() };
        assert_eq!(decide(&e_down, &radar, on_minion), None);
    }
}
