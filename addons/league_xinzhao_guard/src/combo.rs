//! 赵信连招逻辑（Codex P2-18）：E 后对同一目标打满三重爪击击飞 → 击飞接 W 直刺 → R 优先保留集火目标不被扫走。
//!
//! - 技能一（E）突进并挂 `league_xinzhao_q_1`（普攻三下依次 `q_1 -> q_2 -> q_3`，第三下击飞）；
//! - 技能二（W）横扫+直刺；大招（R）给**施放目标**挂 `league_xinzhao_r_hold`（免疫击退）并把周围**其他**敌人全扫飞。
//! - **连招优化**：
//!   1. **锁定集火目标打完 Q3**：携带 `q_1..q_3` 且集火目标仍在普攻范围内时，把普攻锁在同一目标身上不乱切人，稳出第三击击飞；
//!   2. **击飞接 W**：集火目标被击飞（`Airborne`）且 W 就绪 → 立刻朝该目标按 W 保证直刺命中；
//!   3. **R 保留集火目标**：AI 准备放 R 时，若原目标不是当前集火目标（会把残血/标记目标扫走救死扶伤），把 R 施放目标改到
//!      当前集火目标身上（给集火目标挂 `r_hold` 留在身边，只把旁人扫开）；同时完整保留远程保命提前开 R 的场景。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{head, tally, wlog, ID, Q_FLAGS};

pub const HERO: &str = "league_xinzhao";
pub const PRIORITY: i32 = 110;
pub const R_CHAL: &str = "league_xinzhao_r_chal";

pub const AA_RANGE: f64 = 26_000.0;
pub const W_RANGE: f64 = 60_000.0;
pub const R_RANGE: f64 = 30_000.0;
pub const AWAY: f64 = 10_000.0;

pub type Pt = (f64, f64);

pub fn dist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foe {
    pub id: usize,
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub airborne: bool,
    pub challenged: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub at: Pt,
    pub r: f64,
    pub q_stage: usize,
    pub w_ready: bool,
    pub r_ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Attack(Option<usize>),
    W(Option<usize>),
    R(Option<usize>),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    FocusAttack(usize, &'static str),
    PressW(usize, &'static str),
    RetargetR(usize, &'static str),
}

pub fn pick_focus<'a>(me: &Me, foes: &'a [Foe], last_focus: Option<usize>) -> Option<&'a Foe> {
    // 1. 已被赵信自己的 R 挑战标记的优先；
    // 2. 紧接着保留已建立的有效集火焦点（绝不被队友击飞的另一名敌人抢走焦点，防止 R 把原本集火的 A 扫走）；
    // 3. 无既有焦点时，再考虑被击飞的目标或近战内残血目标。
    if let Some(f) = foes.iter().find(|f| f.challenged) {
        return Some(f);
    }
    if let Some(fid) = last_focus {
        if let Some(f) = foes.iter().find(|f| f.id == fid && dist(me.at, f.at) <= sk(W_RANGE) + me.r + f.r) {
            return Some(f);
        }
    }
    if let Some(f) = foes.iter().find(|f| f.airborne && dist(me.at, f.at) <= sk(W_RANGE) + me.r + f.r) {
        return Some(f);
    }
    foes.iter()
        .filter(|f| dist(me.at, f.at) <= AA_RANGE + 8_000.0 + me.r + f.r)
        .min_by(|a, b| a.hp.total_cmp(&b.hp))
}

/// 根据 E 突进目标或 Q1 第一击建立/维护本轮集火焦点：
/// - 新一轮 E 施放（`want_e.is_some()`）时必然重置旧焦点：若 E 点的是敌方英雄则锁定该英雄；
///   若 E 借小兵/野怪进场（非英雄），则清空上一轮残留焦点，允许本轮首次有效英雄普攻建立新焦点；
/// - 三段 Q 结束后（`q_stage == 0`），仅当旧焦点正处于击飞或 R 挑战中才保留（供收尾 W/R），否则清空防止带入下一轮；
/// - 同一轮 Q1-Q3 期间稳定保留当前有效焦点，绝不被队友击飞的其他敌人抢走。
pub fn update_focus(current: Option<usize>, q_stage: usize, want_e: Option<usize>, want_aa: Option<usize>, foes: &[Foe]) -> Option<usize> {
    if let Some(et) = want_e {
        return foes.iter().any(|f| f.id == et).then_some(et);
    }
    let alive = current.and_then(|fid| foes.iter().find(|f| f.id == fid));
    if let Some(f) = alive {
        if q_stage > 0 || f.airborne || f.challenged {
            return Some(f.id);
        }
        return None;
    }
    if q_stage > 0 {
        if let Some(at) = want_aa {
            if foes.iter().any(|f| f.id == at) {
                return Some(at);
            }
        }
    }
    None
}

pub fn decide(me: &Me, foes: &[Foe], last_focus: Option<usize>, want: Want) -> Option<Call> {
    let focus = pick_focus(me, foes, last_focus)?;
    let d = dist(me.at, focus.at);

    // 1. AI 想开 R 时：把 R 的施放目标对准集火目标，让 R 的 r_hold 保住集火目标不被扫走！
    if let Want::R(tid) = want {
        if tid != Some(focus.id) && d <= sk(R_RANGE) + me.r + focus.r {
            return Some(Call::RetargetR(focus.id, "aim R at focus target so others are swept away, not focus"));
        }
        return None;
    }

    // 2. 第三击刚击飞集火目标 -> 立刻接 W 直刺（必中！）
    if focus.airborne && me.w_ready && d <= sk(W_RANGE) + me.r + focus.r {
        if !matches!(want, Want::W(Some(id)) if id == focus.id) {
            return Some(Call::PressW(focus.id, "Q3 knockup -> guaranteed W thrust on focus target"));
        }
        return None;
    }

    // 3. 三重爪击（q_1..q_3）激活期间，若 AI 想转火别人而集火目标就在普攻射程内 -> 锁死同一目标打出 Q3 击飞
    if me.q_stage > 0 && d <= AA_RANGE + me.r + focus.r {
        if let Want::Attack(Some(tid)) = want {
            if tid != focus.id {
                return Some(Call::FocusAttack(focus.id, "keep Q1-Q3 stacks on same focus target"));
            }
        }
    }

    None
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

fn ready(e: &StableEntity<'_, '_>, slot: SkillSlotV1) -> bool {
    e.cooldown(slot).is_some_and(|c| c.unlocked && (c.remaining == 0 || c.charges > 0))
}

fn q_stage(e: &StableEntity<'_, '_>) -> usize {
    (0..e.buff_count())
        .filter_map(|i| e.buff_at(i))
        .filter_map(|b| Q_FLAGS.iter().position(|n| b.name() == *n))
        .map(|k| k + 1)
        .max()
        .unwrap_or(0)
}

fn walking_away(base: Option<InputV1>, me: Pt, to: Pt) -> bool {
    base.is_some_and(|b| {
        b.kind == InputKindV1::Move.code() && dist((b.x as f64, b.y as f64), to) > dist(me, to) + AWAY
    })
}

#[derive(Clone, Default)]
pub struct XinZhaoCombo {
    recalling: bool,
    focus: Option<usize>,
    last_q_stage: usize,
    e_focus_until: usize,
}

impl StablePlayerAi for XinZhaoCombo {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:combo")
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
        let target_of = |b: InputV1| {
            (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target)).then_some(b.target.target_id)
        };
        let want_e = base.filter(|b| b.kind == InputKindV1::Skill.code()).and_then(target_of);
        let want_aa = base.filter(|b| b.kind == InputKindV1::Attack.code()).and_then(target_of);
        let want = match base.and_then(|b| InputKindV1::from_code(b.kind).map(|k| (k, b))) {
            Some((InputKindV1::Attack, b)) => Want::Attack(target_of(b)),
            Some((InputKindV1::Skill2, b)) => Want::W(target_of(b)),
            Some((InputKindV1::Ult, b)) => Want::R(target_of(b)),
            _ => Want::Other,
        };
        let player = ctx.player_id();
        let (call, line, do_log) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            let id = e.id();
            if !e.is_alive() {
                self.focus = None;
                self.last_q_stage = 0;
                self.e_focus_until = 0;
                return None;
            }
            if (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| STOP.iter().any(|k| k.code() == c.kind))) {
                return None;
            }
            let (x, y) = e.pos();
            let team = e.team();
            let m = Me {
                at: (x as f64, y as f64),
                r: e.radius() as f64,
                q_stage: q_stage(&e),
                w_ready: ready(&e, SkillSlotV1::Skill2),
                r_ready: ready(&e, SkillSlotV1::Ult),
            };
            let mut foes = Vec::new();
            for i in 0..sim.entity_count() {
                let Some(u) = sim.entity_at(i) else { continue };
                if u.team() == team || !u.is_alive() || !u.is_champion() || !u.is_targetable() || !sim.is_visible(team, u.id()) {
                    continue;
                }
                let (ux, uy) = u.pos();
                let (uhp, umax) = u.hp();
                let airborne = (0..u.cc_count()).any(|k| u.cc_at(k).is_some_and(|c| c.kind == CcKindV1::Airborne.code()));
                foes.push(Foe {
                    id: u.id(),
                    at: (ux as f64, uy as f64),
                    r: u.radius() as f64,
                    hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                    airborne,
                    challenged: u.any_buff(|b| b.name() == R_CHAL),
                });
            }
            let tick = sim.tick();
            if want_e.is_some() {
                // 新一轮 E 施放（冲刺约 16 tick）：给 30 tick 过渡窗保留对英雄的 E 焦点，若点的是小兵则立刻清掉旧焦点
                self.e_focus_until = tick + 30;
            } else if m.q_stage == 1 && self.last_q_stage != 1 && tick > self.e_focus_until {
                // 未观测到 E 按键但新挂起 Q1，清掉上一轮残留焦点让本轮首击建立新焦点
                self.focus = None;
            }
            self.last_q_stage = m.q_stage;
            // E 冲刺过渡窗内等效保留焦点，结束后按 q_stage 与击飞/挑战状态维护
            let effective_stage = if tick <= self.e_focus_until { m.q_stage.max(1) } else { m.q_stage };
            self.focus = update_focus(self.focus, effective_stage, want_e, want_aa, &foes);
            let c = decide(&m, &foes, self.focus, want)?;
            let tid = match c {
                Call::FocusAttack(t, _) | Call::PressW(t, _) | Call::RetargetR(t, _) => t,
            };
            if !matches!(c, Call::RetargetR(..)) {
                if foes.iter().find(|f| f.id == tid).is_some_and(|f| walking_away(base, m.at, f.at)) {
                    return None;
                }
            }
            self.focus = Some(tid);
            (c, head(&sim, id), tally(&sim, "combo"))
        };
        let (input, why) = match call {
            Call::FocusAttack(t, why) => (InputV1::action(InputKindV1::Attack, InputTargetV1::target(t)), why),
            Call::PressW(t, why) => (InputV1::action(InputKindV1::Skill2, InputTargetV1::target(t)), why),
            Call::RetargetR(t, why) => (InputV1::action(InputKindV1::Ult, InputTargetV1::target(t)), why),
        };
        if !ctx.is_valid_input(&input) {
            return None;
        }
        if let Some(k) = do_log {
            wlog(format!("{line} XIN ZHAO COMBO #{k}: {why}"));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focuses_q3_chains_w_on_knockup_and_keeps_focus_target_inside_r() {
        let m = Me { at: (100_000.0, 100_000.0), r: 3_000.0, q_stage: 2, w_ready: true, r_ready: true };
        let focus = Foe { id: 1, at: (118_000.0, 100_000.0), r: 3_000.0, hp: 0.4, airborne: false, challenged: false };
        let tank = Foe { id: 2, at: (115_000.0, 100_000.0), r: 3_000.0, hp: 0.9, airborne: false, challenged: false };
        // Keep Q1-Q3 on #1 instead of switching to #2
        assert_eq!(decide(&m, &[focus, tank], Some(1), Want::Attack(Some(2))), Some(Call::FocusAttack(1, "keep Q1-Q3 stacks on same focus target")));
        // If AI tries to R #2 (which would knock #1 away!), retarget R onto #1!
        assert_eq!(decide(&m, &[focus, tank], Some(1), Want::R(Some(2))), Some(Call::RetargetR(1, "aim R at focus target so others are swept away, not focus")));
        // Once Q3 knocks up #1 -> immediate W thrust!
        let knocked = Foe { airborne: true, ..focus };
        assert_eq!(decide(&m, &[knocked, tank], Some(1), Want::Other), Some(Call::PressW(1, "Q3 knockup -> guaranteed W thrust on focus target")));

        // 审查回归场景：A (#1) 通过 Q1 普攻建立焦点（未触发任何改写），队友击飞 B (#2) ->
        // 绝不被 B 的击飞抢走焦点！R 必须保住 A，W 不得转向 B！
        let b_ally_knocked = Foe { airborne: true, ..tank };
        let established = update_focus(None, 1, None, Some(1), &[focus, b_ally_knocked]);
        assert_eq!(established, Some(1), "Q1 natural attack establishes focus on A");
        assert_eq!(
            decide(&m, &[focus, b_ally_knocked], established, Want::R(Some(2))),
            Some(Call::RetargetR(1, "aim R at focus target so others are swept away, not focus"))
        );
        assert_eq!(
            decide(&m, &[focus, b_ally_knocked], established, Want::Other),
            None,
            "ally knockup on B must not hijack W away from focused A"
        );

        // 二次审查跨轮回归：上一轮焦点 A (#1) 仍可见、Q3 已结束 -> 下一轮 E 借小兵 (#99) 进场 ->
        // 旧焦点 A 必须被重置，基础 AI 对 B (#2) 打第一下时绝不强行切回 A！
        let after_q_end = update_focus(Some(1), 0, None, None, &[focus, tank]);
        assert_eq!(after_q_end, None, "stale focus clears after Q cycle finishes");
        let after_minion_e = update_focus(Some(1), 1, Some(99), None, &[focus, tank]);
        assert_eq!(after_minion_e, None, "E onto minion #99 resets previous cycle focus #1");
        let new_cycle_focus = update_focus(after_minion_e, 1, None, Some(2), &[focus, tank]);
        assert_eq!(new_cycle_focus, Some(2), "first AA on B establishes new cycle focus #2");
        assert_eq!(
            decide(&Me { q_stage: 1, ..m }, &[focus, tank], new_cycle_focus, Want::Attack(Some(2))),
            None,
            "must not pull B's Q1 attack back to stale previous-cycle target A"
        );
    }
}
