//! 波比主动反击模块（第三层反击连招）：
//!
//! 1. **反应式开启 W「坚定风采」**（由被动 `league_poppy:steadfast` 每 tick 调用 [`should_open_w`]）：
//!    - 扩展包副本不再在普攻/放技能时对普通走过来的敌人白交 15 秒 W 冷却；
//!    - 只有在视野内出现非不可阻挡的敌方英雄在 `W_R` 光环内突进（`W_REACT_INSIDE = 1` tick 即开，
//!      防止短跳漏网，如卡莉丝塔/亚索），或在 `W_R + W_ANTICIPATE` 外沿朝波比/身边队友冲刺
//!      （`W_REACT_APPROACH = 2` tick 职业级反应延迟）时精准开启 W，且同帧即可执行打断；
//!    - 兜底：波比自身低于 `W_EMERGENCY_HP`（35%）且敌人已贴脸（`<= W_EMERGENCY_R`）时开启 W 吃 40% 移速自保。
//! 2. **反击 AI 钩子 `league_poppy:counter`**（`PRIORITY = 125`）：
//!    - **断突进反手壁咚（`BLOCK -> E`）**：敌方刚被 W 击飞缚地（身上带 `league_poppy_w_block`），
//!      且背后有墙（复用 [`super::wall_travel`] 真墙判定），立刻按 `Skill2`（E）壁咚 1.75 秒；
//!    - **断突进原地补 Q（`BLOCK -> Q`）**：被 W 断下但背后无墙（或 E 在冷却），趁其被击飞/缚地无法走位
//!      在 `Q_RANGE` 内立刻砸 Q 吃满两段伤害；
//!    - **保排反推（`PEEL -> E`）**：敌方正突进或贴脸切我方脆皮/残血队友（HP < 65%），仅当 E 能撞墙
//!      或推离该队友（绝不把刺客反手推进自家后排脸上！）时按 E 反推救人。

use counter_rules::{
    can_cast, dist, entity_pos, has_buff, head, hp_share, slot_ready, unit, who, PressOutcome,
    Presses, Pt, Threat, ThreatRadar, COUNTER_PRIORITY, DEFAULT_REACT_TICKS,
};
use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{
    counted, grid_now, wlog, E_KB_SPEED, E_KB_T, E_RANGE, Grid, ID, Q_RANGE, W_R,
    wall_travel,
};

pub const HERO: &str = "league_poppy";
pub const PRIORITY: i32 = COUNTER_PRIORITY;
/// 已经在 W 光环内突进：1 tick 即开 W，确保短距快跳（卡莉丝塔/亚索 E）不漏网。
pub const W_REACT_INSIDE: usize = 1;
/// 在 W 光环外沿朝波比/队友冲刺：职业选手级 2 tick 反应延迟。
pub const W_REACT_APPROACH: usize = DEFAULT_REACT_TICKS;
/// W 外沿预判缓冲距离（大地图随 `sk()` 缩放）：鳄鱼 E 在 48000 处起手冲来时提前半拍开圈迎撞。
pub const W_ANTICIPATE: usize = 18_000;
/// 残血开 W 吃 40% 移速兜底线与贴脸半径。
pub const W_EMERGENCY_HP: f64 = 0.35;
pub const W_EMERGENCY_R: f64 = 26_000.0;
/// 保护队友时关注的队友血线与贴脸距离。
pub const ALLY_WATCH_R: f64 = 55_000.0;
pub const ALLY_DASH_HP: f64 = 0.65;
pub const ALLY_DIVE_HP: f64 = 0.55;
pub const ALLY_DIVE_R: f64 = 26_000.0;

pub const W_BLOCK_BUFF: &str = "league_poppy_w_block";

/// 触发反应式开 W 的原因（用于日志）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OpenWReason {
    /// 敌方在光环内或正朝波比突进。
    DashOnSelf(Threat),
    /// 敌方正朝波比光环边缘的队友突进。
    DashOnAlly { threat: Threat, ally_id: usize },
    /// 波比自身残血贴脸，开 W 吃移速与防追击屏障。
    LowHpEscape { foe_id: usize, dist: f64 },
}

/// 友方英雄简照（纯数据，便于单元测试）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AllyInfo {
    pub id: usize,
    pub at: Pt,
    pub hp_share: f64,
}

/// 视野内敌方英雄简照（AI 反击判断用）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoeInfo {
    pub id: usize,
    pub at: Pt,
    pub radius: f64,
    pub hp_share: f64,
    pub w_blocked: bool,
    pub cc_immune: bool,
}

/// 波比本帧是否应该反应式开启 W（调用方已确认活着、未受硬控、W 不在冷却且未开启）。
pub fn should_open_w(
    radar: &ThreatRadar,
    her: Pt,
    her_hp: f64,
    allies: &[AllyInfo],
) -> Option<OpenWReason> {
    let aura_r = sk(W_R as f64);
    let approach_r = sk((W_R + W_ANTICIPATE) as f64);
    // 1. 敌方在光环内突进，或正从光环外沿朝波比突进
    if let Some(t) = radar
        .aura_dashes(her, aura_r, approach_r, W_REACT_INSIDE, W_REACT_APPROACH, false)
        .into_iter()
        .next()
    {
        return Some(OpenWReason::DashOnSelf(t));
    }
    // 2. 敌方正突进向波比光环附近的队友（预测落点将进入波比 W 圈附近）
    for ally in allies {
        if dist(her, ally.at) > aura_r + sk(12_000.0) {
            continue;
        }
        if let Some(t) = radar
            .incoming_dashes(ally.at, approach_r, W_REACT_APPROACH, false)
            .into_iter()
            .find(|t| {
                let next_at = (t.at.0 + t.vel.0, t.at.1 + t.vel.1);
                dist(her, t.at) <= approach_r + t.radius
                    || dist(her, next_at) <= aura_r + t.radius + sk(8_000.0)
            })
        {
            return Some(OpenWReason::DashOnAlly { threat: t, ally_id: ally.id });
        }
    }
    // 3. 残血被贴脸自保
    if her_hp < W_EMERGENCY_HP {
        if let Some(t) = radar.face_dives(her, sk(W_EMERGENCY_R), true).into_iter().next() {
            return Some(OpenWReason::LowHpEscape { foe_id: t.foe_id, dist: t.dist });
        }
    }
    None
}

/// 波比反击 AI 的场景快照。
pub struct Scene<'a> {
    pub her: Pt,
    pub q_ready: bool,
    pub e_ready: bool,
    pub foes: &'a [FoeInfo],
    pub allies: &'a [AllyInfo],
}

/// 波比反击 AI 本帧要按的技能。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PoppyAction {
    /// W 断下突进后顺势 E 壁咚。
    WallSlamE { foe_id: usize, wall_dist: f64 },
    /// W 断下突进后趁击飞/缚地原地砸 Q。
    BlockedQ { foe_id: usize, at: Pt },
    /// 用 E 把切入队友的突进/贴脸敌人撞墙或推离队友。
    PeelE { foe_id: usize, ally_id: usize, wall_slam: bool },
}

/// 从波比位置 `her` 用 E 推 `foe`，是否撞墙，以及是否推离 `ally`（绝不把敌人推到队友脸上）。
fn eval_e_push(grid: Option<&Grid>, her: Pt, foe: &FoeInfo, ally: Option<Pt>) -> (Option<f64>, bool) {
    let Some(dir) = unit((foe.at.0 - her.0, foe.at.1 - her.1)) else {
        return (None, false);
    };
    let reach = (sk(E_KB_SPEED) * E_KB_T) as f64;
    let wall = grid.and_then(|g| wall_travel(g, foe.at, dir, reach, foe.radius));
    let away_from_ally = match ally {
        Some(a) => match unit((foe.at.0 - a.0, foe.at.1 - a.1)) {
            // 推的方向与「队友 -> 敌人」夹角小于约 95° 即不往队友身上推
            Some(from_ally) => dir.0 * from_ally.0 + dir.1 * from_ally.1 >= -0.10,
            // 敌人已经和队友重合：任何推都能拉开身位
            None => true,
        },
        None => true,
    };
    (wall, away_from_ally)
}

/// 纯决策函数：优先处理刚被 W 断下的敌人（壁咚 E -> 原地 Q），再处理保排反推 E。
pub fn decide(scene: &Scene<'_>, radar: &ThreatRadar, grid: Option<&Grid>) -> Option<PoppyAction> {
    let e_range = sk(E_RANGE as f64);
    let q_range = sk(Q_RANGE as f64);

    // 1. W 刚断下的目标：有墙先壁咚 E
    if scene.e_ready {
        let mut best_wall: Option<(f64, usize, f64)> = None;
        for f in scene.foes.iter().filter(|f| f.w_blocked && !f.cc_immune) {
            let d = dist(scene.her, f.at);
            if d > e_range + f.radius {
                continue;
            }
            let (wall, _) = eval_e_push(grid, scene.her, f, None);
            if let Some(len) = wall {
                if best_wall.is_none_or(|(bd, _, _)| d < bd) {
                    best_wall = Some((d, f.id, len));
                }
            }
        }
        if let Some((_, foe_id, wall_dist)) = best_wall {
            return Some(PoppyAction::WallSlamE { foe_id, wall_dist });
        }
    }

    // 2. W 刚断下的目标：趁击飞/缚地无法躲避砸 Q
    if scene.q_ready {
        if let Some(f) = scene
            .foes
            .iter()
            .filter(|f| f.w_blocked && dist(scene.her, f.at) <= q_range + f.radius)
            .min_by(|a, b| dist(scene.her, a.at).total_cmp(&dist(scene.her, b.at)))
        {
            return Some(PoppyAction::BlockedQ { foe_id: f.id, at: f.at });
        }
    }

    // 3. 保排反推 E：敌方正冲向或贴脸切脆弱队友，且 E 能壁咚或将其推离队友
    if scene.e_ready {
        let watch_r = sk(ALLY_WATCH_R);
        let dive_r = sk(ALLY_DIVE_R);
        let mut allies: Vec<&AllyInfo> = scene
            .allies
            .iter()
            .filter(|a| a.hp_share < ALLY_DASH_HP && dist(scene.her, a.at) <= watch_r)
            .collect();
        allies.sort_by(|a, b| a.hp_share.total_cmp(&b.hp_share).then_with(|| a.id.cmp(&b.id)));

        for ally in allies {
            // 先找正朝该队友突进的敌方
            let mut threat_ids: Vec<usize> = radar
                .incoming_dashes(ally.at, e_range, W_REACT_APPROACH, false)
                .into_iter()
                .map(|t| t.foe_id)
                .collect();
            // 队友更危急时，贴脸切人的近战也保排
            if ally.hp_share < ALLY_DIVE_HP {
                for t in radar.face_dives(ally.at, dive_r, false) {
                    if !threat_ids.contains(&t.foe_id) {
                        threat_ids.push(t.foe_id);
                    }
                }
            }
            for foe_id in threat_ids {
                let Some(f) = scene.foes.iter().find(|f| f.id == foe_id && !f.cc_immune) else {
                    continue;
                };
                if dist(scene.her, f.at) > e_range + f.radius {
                    continue;
                }
                let (wall, away) = eval_e_push(grid, scene.her, f, Some(ally.at));
                if wall.is_some() || away {
                    return Some(PoppyAction::PeelE {
                        foe_id: f.id,
                        ally_id: ally.id,
                        wall_slam: wall.is_some(),
                    });
                }
            }
        }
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

        let (input, kind, line, my_id) = {
            let sim = ctx.sim()?;
            let me = sim.get_player(player)?.champion()?;
            let team = me.team();
            self.radar.update_from_sim(&sim, team, true);
            if self.recalling || self.presses.is_backing_off(tick) || !can_cast(&me) {
                return None;
            }
            let my_id = me.id();
            let her = entity_pos(&me);
            let q_ready = slot_ready(&me, SkillSlotV1::Skill);
            let e_ready = slot_ready(&me, SkillSlotV1::Skill2);
            if !q_ready && !e_ready {
                return None;
            }
            let mut foes = Vec::new();
            let mut allies = Vec::new();
            for i in 0..sim.champion_count() {
                let id = sim.champion_id_at(i);
                if id == my_id {
                    continue;
                }
                let Some(e) = sim.get_entity(id) else { continue };
                if !e.is_alive() {
                    continue;
                }
                if e.team() == team {
                    allies.push(AllyInfo { id, at: entity_pos(&e), hp_share: hp_share(e.hp()) });
                } else if e.is_targetable() && sim.is_visible(team, id) {
                    foes.push(FoeInfo {
                        id,
                        at: entity_pos(&e),
                        radius: e.radius() as f64,
                        hp_share: hp_share(e.hp()),
                        w_blocked: has_buff(&e, W_BLOCK_BUFF),
                        cc_immune: counter_rules::cc_immune(&e),
                    });
                }
            }
            if foes.is_empty() {
                return None;
            }
            let grid = grid_now(&sim).map(|(g, _)| g);
            let scene = Scene { her, q_ready, e_ready, foes: &foes, allies: &allies };
            let action = decide(&scene, &self.radar, grid)?;
            match action {
                PoppyAction::WallSlamE { foe_id, wall_dist } => (
                    InputV1::action(InputKindV1::Skill2, InputTargetV1::target(foe_id)),
                    "poppy_block_e",
                    format!(
                        "{} COUNTER BLOCK->E wall-slam {} (wall {:.0} behind)",
                        head(&sim, my_id),
                        who(&sim, foe_id),
                        wall_dist
                    ),
                    my_id,
                ),
                PoppyAction::BlockedQ { foe_id, at } => (
                    InputV1::action(
                        InputKindV1::Skill,
                        InputTargetV1::pos(at.0.round().max(0.0) as u64, at.1.round().max(0.0) as u64),
                    ),
                    "poppy_block_q",
                    format!("{} COUNTER BLOCK->Q grounded {}", head(&sim, my_id), who(&sim, foe_id)),
                    my_id,
                ),
                PoppyAction::PeelE { foe_id, ally_id, wall_slam } => (
                    InputV1::action(InputKindV1::Skill2, InputTargetV1::target(foe_id)),
                    "poppy_peel_e",
                    format!(
                        "{} COUNTER PEEL->E {} off ally {}{}",
                        head(&sim, my_id),
                        who(&sim, foe_id),
                        who(&sim, ally_id),
                        if wall_slam { " (into wall)" } else { "" }
                    ),
                    my_id,
                ),
            }
        };

        if !ctx.is_valid_input(&input) {
            return None;
        }
        match self.presses.record(kind, tick) {
            PressOutcome::First => {
                if let Some(k) = counted(kind) {
                    wlog(format!("{line} #{k}"));
                }
                counter_rules::log_event(kind, &line);
                Some(input)
            }
            PressOutcome::Retry(_) => Some(input),
            PressOutcome::Backoff { first, tries } => {
                let msg = format!(
                    "{line}: pressed {tries} ticks since t={first} not taken (#{my_id}), backing off"
                );
                if let Some(k) = counted("counter_backoff") {
                    wlog(format!("{msg} #{k}"));
                }
                counter_rules::log_event("poppy_backoff", &msg);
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

    #[test]
    fn reactive_w_ignores_walking_tank_and_opens_for_dash() {
        let mut radar = ThreatRadar::default();
        let poppy = (0.0, 0.0);
        // 普通坦克走近到 25000（步长 1000 <= 走路移速）-> 绝不白交 W
        radar.update(10, &[sample(1, (26_000.0, 0.0))]);
        radar.update(11, &[sample(1, (25_000.0, 0.0))]);
        radar.update(12, &[sample(1, (24_000.0, 0.0))]);
        assert_eq!(should_open_w(&radar, poppy, 0.9, &[]), None);

        // 卡莉丝塔在光环内（25000）横跳 2000 且带 league_dashing -> 1 tick 立刻开 W
        radar.update(20, &[FoeSample { dashing_marked: true, ..sample(2, (25_000.0, 0.0)) }]);
        radar.update(21, &[FoeSample { dashing_marked: true, ..sample(2, (25_000.0, 2_000.0)) }]);
        assert!(matches!(should_open_w(&radar, poppy, 0.9, &[]), Some(OpenWReason::DashOnSelf(t)) if t.foe_id == 2));
    }

    #[test]
    fn reactive_w_anticipates_renekton_e_and_skips_unstoppable_malphite() {
        let mut radar = ThreatRadar::default();
        let poppy = (0.0, 0.0);
        // 不可阻挡的墨菲特 R（cc_immune=true）冲过来 -> 不白交 W
        radar.update(30, &[FoeSample { cc_immune: true, ..sample(3, (48_000.0, 0.0)) }]);
        radar.update(31, &[FoeSample { cc_immune: true, ..sample(3, (44_000.0, 0.0)) }]);
        radar.update(32, &[FoeSample { cc_immune: true, ..sample(3, (40_000.0, 0.0)) }]);
        assert_eq!(should_open_w(&radar, poppy, 0.9, &[]), None);

        // 鳄鱼 E 从 48000 冲向波比 -> 2 tick 确认后提前开圈
        radar.update(40, &[sample(4, (48_000.0, 0.0))]);
        radar.update(41, &[sample(4, (44_000.0, 0.0))]);
        assert_eq!(should_open_w(&radar, poppy, 0.9, &[]), None);
        radar.update(42, &[sample(4, (40_000.0, 0.0))]);
        assert!(matches!(should_open_w(&radar, poppy, 0.9, &[]), Some(OpenWReason::DashOnSelf(t)) if t.foe_id == 4));
    }

    #[test]
    fn reactive_w_opens_for_dash_toward_nearby_ally_and_low_hp_emergency() {
        let mut radar = ThreatRadar::default();
        let poppy = (0.0, 0.0);
        let ally = AllyInfo { id: 9, at: (0.0, 30_000.0), hp_share: 0.5 };
        // 敌方从 (32000, 30000) 朝 (0, 30000) 的队友突进
        radar.update(60, &[sample(5, (36_000.0, 30_000.0))]);
        radar.update(61, &[sample(5, (32_000.0, 30_000.0))]);
        radar.update(62, &[sample(5, (28_000.0, 30_000.0))]);
        assert!(matches!(
            should_open_w(&radar, poppy, 0.8, &[ally]),
            Some(OpenWReason::DashOnAlly { ally_id: 9, .. }) | Some(OpenWReason::DashOnSelf(_))
        ));

        // 残血（25%）被近战贴脸（15000） -> 兜底开 W 吃移速逃生
        let mut r2 = ThreatRadar::default();
        r2.update(70, &[sample(6, (16_000.0, 0.0))]);
        r2.update(71, &[sample(6, (15_000.0, 0.0))]);
        assert!(matches!(should_open_w(&r2, poppy, 0.25, &[]), Some(OpenWReason::LowHpEscape { foe_id: 6, .. })));
    }

    #[test]
    fn w_blocked_target_near_wall_gets_wall_slam_e_else_grounded_q() {
        let grids = Grid::builtin();
        let g = &grids[0];
        let radar = ThreatRadar::default();
        // 左边地图边缘附近：波比在 (60000, 480000)，被 W 断下的敌人在 (40000, 480000)，背后是左边界墙
        let foe_wall = FoeInfo {
            id: 10,
            at: (40_000.0, 480_000.0),
            radius: 6_000.0,
            hp_share: 0.7,
            w_blocked: true,
            cc_immune: false,
        };
        let scene = Scene { her: (60_000.0, 480_000.0), q_ready: true, e_ready: true, foes: &[foe_wall], allies: &[] };
        assert!(matches!(decide(&scene, &radar, Some(g)), Some(PoppyAction::WallSlamE { foe_id: 10, .. })));

        // 开阔河道中路无墙 -> 不盲目乱推，优先砸 Q
        let foe_open = FoeInfo { at: (480_000.0, 480_000.0), ..foe_wall };
        let scene_open =
            Scene { her: (460_000.0, 480_000.0), q_ready: true, e_ready: true, foes: &[foe_open], allies: &[] };
        assert!(matches!(decide(&scene_open, &radar, Some(g)), Some(PoppyAction::BlockedQ { foe_id: 10, .. })));
    }

    #[test]
    fn peel_e_pushes_diver_away_from_ally_and_never_into_ally() {
        let grids = Grid::builtin();
        let g = &grids[0];
        let ally = AllyInfo { id: 2, at: (480_000.0, 480_000.0), hp_share: 0.40 };
        let mut radar = ThreatRadar::default();
        // 鳄鱼在 (500000, 480000) 朝左边的队友突进
        radar.update(1, &[sample(8, (508_000.0, 480_000.0))]);
        radar.update(2, &[sample(8, (504_000.0, 480_000.0))]);
        radar.update(3, &[sample(8, (500_000.0, 480_000.0))]);
        let foe = FoeInfo { id: 8, at: (500_000.0, 480_000.0), radius: 6_000.0, hp_share: 0.8, w_blocked: false, cc_immune: false };

        // 波比站在队友这一侧 (485000, 480000) -> E 向右推离队友：放行！
        let good = Scene { her: (485_000.0, 480_000.0), q_ready: false, e_ready: true, foes: &[foe], allies: &[ally] };
        assert_eq!(decide(&good, &radar, Some(g)), Some(PoppyAction::PeelE { foe_id: 8, ally_id: 2, wall_slam: false }));

        // 波比站在鳄鱼身后 (520000, 480000) 且前方无墙 -> E 会把鳄鱼推进队友脸上：拒绝！
        let bad = Scene { her: (520_000.0, 480_000.0), q_ready: false, e_ready: true, foes: &[foe], allies: &[ally] };
        assert_eq!(decide(&bad, &radar, Some(g)), None);
    }
}
