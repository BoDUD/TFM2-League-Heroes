//! 乐芙兰连招逻辑（Codex P1-01）：
//!
//! 1. **决定 Q 命中后自动 W 是否执行（被动侧 `hold_auto_w`）**：
//!    主包 Q 的 `Delayed(24)` 只要看到 `league_leblanc_q_champ` 且 `!league_leblanc_w_cd` 就会自动踩 W 并把
//!    `last_q` 改写成 `last_w`，导致大招总是复制 W 而非 Q，且落点危险或目标已离开时仍会强行突进。
//!    本模块在自动 W 触发前判定：
//!    - **安全退路**：目标已阵亡/离开 W 射程、落点在敌方塔下且不够斩杀/自身血量不健康、自身残血（< 35%）、
//!      或落点明显以少打多 → 移除 `league_leblanc_q_champ`，取消自动 W（保留 W 冷却与 `last_q`）。
//!    - **单体爆发 `Q -> RQ -> W`**：R 已就绪且未达到密集团战 RW 条件（落点附近 < 2 名安全敌方英雄），
//!      且被 Q 标记的目标存活且在 R 射程内 → 暂缓自动 W（移除 `q_champ`），保留 `last_q` 交给下方 AI 钩子
//!      先接 RQ 再补 W 引爆。
//!    - **密集团战 `Q -> W -> RW` 或安全短换血 `Q -> W -> 回位`**：落点安全时放行自动 W。
//! 2. **AI 钩子 `league_lowhp:leblanc_combo`**：
//!    - `last_q` + R 就绪 + 敌人带 `q_mark` → 先按 **R (RQ)** 打单体爆发；
//!    - 敌人带 `rq_mark` + W 就绪 + 落点安全 → 接 **W** 引爆 RQ 魔印；
//!    - `last_w` + R 就绪 + 落点安全且能砸中 ≥ 2 名敌方英雄 → 按 **R (RW)** 打团战爆发；
//!    - `last_e` + R 就绪 + 锁链仍连着（`e_tie`/`e_held`）且目标剩余控制 ≤ 25 tick → 按 **R (RE)** 续控；
//!    - 锁链已断（`last_e` 但无 `e_tie`/`e_held`）或 `last_w` 单独冲塔送死时，拦截 AI 的无效 R。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{head, wlog};

pub const HERO: &str = "league_leblanc";
pub const PRIORITY: i32 = 110;

pub const Q_CHAMP: &str = "league_leblanc_q_champ";
pub const Q_MARK: &str = "league_leblanc_q_mark";
pub const RQ_MARK: &str = "league_leblanc_rq_mark";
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foe {
    pub id: usize,
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub q_mark: bool,
    pub rq_mark: bool,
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

/// 评估踩到 `spot`（攻击目标 `target`）是否安全。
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
    // 明显以少打多（至少多 2 名敌人）且不是残血收割时不强行踩脸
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
        return AutoW::CancelUnsafe;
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
    let aa_reach = 52_500.0;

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

    // 2. RQ 已挂上印记 -> W 安全跟进引爆 RQ 印记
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
            // 若已在准备回位且血量偏低，不放弃撤离去贪二次踩
            if !(me.ret_live && me.hp < 0.55) {
                return Some(Action::PressR(id, "W->RW clustered teamfight"));
            }
        }
    }

    // 4. 留人/反打：last_e + 锁链仍连着 -> 视剩余控制时间接 RE 续控
    if me.r_ready && me.last_e && me.e_active {
        if let Some(t) = foes
            .iter()
            .filter(|f| dist(me.at, f.at) <= e_reach + me.r + f.r && f.cc_left <= RE_CHAIN_LEFT)
            .min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at)))
        {
            return Some(Action::PressR(t.id, "E->RE chain tether"));
        }
    }

    // 5. 拦截明显错误的 AI 大招：E 链已断却复制 E，或 last_w 单体冲危险落点
    if want_r {
        if me.last_e && !me.e_active {
            let fallback = foes
                .iter()
                .filter(|f| dist(me.at, f.at) <= aa_reach + me.r + f.r)
                .min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at)))
                .map(|f| f.id);
            return Some(Action::VetoR(fallback, "RE veto: tether already broken"));
        }
        if me.last_w {
            let target = want_r_target
                .and_then(|id| foes.iter().find(|f| f.id == id))
                .or_else(|| foes.iter().min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at))));
            if let Some(t) = target {
                if !w_landing_safe(me, t, foes, allies, towers) {
                    let fallback = foes
                        .iter()
                        .filter(|f| dist(me.at, f.at) <= aa_reach + me.r + f.r)
                        .min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at)))
                        .map(|f| f.id);
                    return Some(Action::VetoR(fallback, "RW veto: unsafe landing spot"));
                }
            }
        }
    }

    None
}

// ===================== 运行时 =====================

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
        e_active: has_buff(&e, E_TIE) || has_buff(&e, E_HELD),
        ret_live: has_buff(&e, RET_LIVE),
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
            foes.push(Foe {
                id: u.id(),
                at: pt,
                r: u.radius() as f64,
                hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                q_mark: has_buff(&u, Q_MARK),
                rq_mark: has_buff(&u, RQ_MARK),
                cc_left: cc_left(&u),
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
        "league_lowhp:leblanc_combo".to_string()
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
        let (act, line) = {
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
            // 进攻类操作尊重 AI 明确后撤
            if let Action::PressR(t, _) | Action::PressW(t, _) = a {
                if foes.iter().find(|f| f.id == t).is_some_and(|f| walking_away(base, m.at, f.at)) {
                    return None;
                }
            }
            (a, head(&sim, id))
        };
        let (input, why) = match act {
            Action::PressR(t, why) => (InputV1::action(InputKindV1::Ult, InputTargetV1::target(t)), why),
            Action::PressW(t, why) => (InputV1::action(InputKindV1::Skill2, InputTargetV1::target(t)), why),
            Action::VetoR(Some(t), why) => (InputV1::action(InputKindV1::Attack, InputTargetV1::target(t)), why),
            Action::VetoR(None, _) => return None,
        };
        if !ctx.is_valid_input(&input) {
            return None;
        }
        self.logs += 1;
        if self.logs <= 40 || self.logs % 100 == 0 {
            wlog(format!("{line} LEBLANC COMBO #{}: {why}", self.logs));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me() -> Me {
        Me {
            at: (100_000.0, 100_000.0),
            r: 3_000.0,
            hp: 0.9,
            q_ready: true,
            w_ready: true,
            r_ready: true,
            last_q: true,
            last_w: false,
            last_e: false,
            e_active: false,
            ret_live: false,
        }
    }

    fn foe(id: usize, x: f64, y: f64, hp: f64) -> Foe {
        Foe { id, at: (x, y), r: 3_000.0, hp, q_mark: false, rq_mark: false, cc_left: 0 }
    }

    #[test]
    fn q_holds_auto_w_for_single_target_rq_burst_and_allows_cluster_rw() {
        let mut f1 = foe(1, 140_000.0, 100_000.0, 0.7);
        f1.q_mark = true;
        // Single target + R ready -> hold auto-W so RQ copies Q!
        assert_eq!(decide_auto_w(&me(), &[f1], &[], &[]), AutoW::HoldForRq);
        // Then AI hook casts RQ on the Q-marked target
        assert_eq!(
            decide(&me(), &[f1], &[], &[], false, None),
            Some(Action::PressR(1, "Q->RQ single-target burst"))
        );

        // Two clustered champions safely outside tower -> allow auto-W for Q -> W -> RW
        let f2 = foe(2, 148_000.0, 100_000.0, 0.7);
        assert_eq!(decide_auto_w(&me(), &[f1, f2], &[(115_000.0, 100_000.0)], &[]), AutoW::Allow);
        let mut after_w = me();
        after_w.last_q = false;
        after_w.last_w = true;
        after_w.w_ready = false;
        assert_eq!(
            decide(&after_w, &[f1, f2], &[(115_000.0, 100_000.0)], &[], false, None),
            Some(Action::PressR(1, "W->RW clustered teamfight"))
        );
    }

    #[test]
    fn rq_mark_followed_by_safe_w_and_unsafe_tower_cancelled() {
        let mut f1 = foe(1, 140_000.0, 100_000.0, 0.5);
        f1.rq_mark = true;
        let mut m = me();
        m.r_ready = false;
        assert_eq!(
            decide(&m, &[f1], &[], &[], false, None),
            Some(Action::PressW(1, "RQ->W detonate mimic mark"))
        );
        // Enemy under tower at 50% HP -> cancel both auto-W and RQ->W dive
        let tower = [(160_000.0, 100_000.0)];
        let mut qf = foe(1, 140_000.0, 100_000.0, 0.5);
        qf.q_mark = true;
        assert_eq!(decide_auto_w(&m, &[qf], &[], &tower), AutoW::CancelUnsafe);
        assert_eq!(decide(&m, &[f1], &[], &tower, false, None), None);
    }

    #[test]
    fn broken_e_tether_vetoes_re_while_active_tether_chains_re() {
        let f1 = foe(1, 130_000.0, 100_000.0, 0.6);
        let mut m = me();
        m.last_q = false;
        m.last_e = true;
        m.e_active = false;
        assert!(matches!(decide(&m, &[f1], &[], &[], true, Some(1)), Some(Action::VetoR(Some(1), _))));

        m.e_active = true;
        assert_eq!(
            decide(&m, &[f1], &[], &[], false, None),
            Some(Action::PressR(1, "E->RE chain tether"))
        );
    }
}
