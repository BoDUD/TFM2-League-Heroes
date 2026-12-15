//! 韦鲁斯连招逻辑（Codex P1-06）：把满层枯萎交给能命中的引爆技能，减少空层浪费。
//!
//! - R 命中首个敌方英雄后立刻叠满 3 层枯萎并禁锢 2 秒，随后向附近传染并同样叠满 3 层。
//! - **优先锁定满层/高枯萎目标**：
//!   - 比较 Q 蓄力 + 飞行耗时（约 `45 + d / 6500` tick）与目标剩余禁锢时间：来得及命中且 Q 就绪 → 用 **Q** 引爆；
//!     若 Q 在冷却、或目标剩余控制较短不够 Q 蓄力 → 用 **E** 立刻引爆（避免 Q/E 互相抢层）。
//! - **防止第二发引爆技能无理由打空层**：
//!   - 若 AI 对 0 层目标释放 Q 或 E，但射程内有另一名 ≥ 2 层枯萎（如 R 扩散目标）的英雄 → 改瞄高枯萎目标；
//!   - 若目标在普攻射程内、0 层枯萎、且并非残血斩杀（≤ 25% 血）或重伤压低血线（E 打 ≤ 35% 血），优先普攻重新叠层再引爆。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{counted, head, on_screen, wlog, BUFFS, ID, R_BIND};

pub const HERO: &str = "league_varus";
pub const PRIORITY: i32 = 110;

pub const AA_RANGE: f64 = 57_500.0;
pub const Q_RANGE: f64 = 95_000.0;
pub const E_RANGE: f64 = 90_000.0;
pub const Q_CHARGE_TICKS: usize = 45;
pub const Q_SPEED: f64 = 6_500.0;
pub const EXECUTE_HP: f64 = 0.25;
pub const GW_HP: f64 = 0.35;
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
    pub stacks: usize,
    pub root_left: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub at: Pt,
    pub r: f64,
    pub q_ready: bool,
    pub e_ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Q(Option<usize>),
    E(Option<usize>),
    Attack(Option<usize>),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    PressQ(usize, &'static str),
    PressE(usize, &'static str),
    StackWithAttack(usize, &'static str),
}

pub fn q_arrival_ticks(d: f64) -> usize {
    let speed = sk(Q_SPEED).max(1.0);
    Q_CHARGE_TICKS + (d / speed).ceil() as usize
}

pub fn decide(me: &Me, foes: &[Foe], want: Want) -> Option<Call> {
    let q_reach = sk(Q_RANGE);
    let e_reach = sk(E_RANGE);

    // 1. 寻找 3 层枯萎的敌方英雄（优先被 R 禁锢者，再按血量低）
    let full = foes
        .iter()
        .filter(|f| f.stacks >= 3 && dist(me.at, f.at) <= q_reach.max(e_reach) + me.r + f.r)
        .max_by(|a, b| {
            (a.root_left > 0)
                .cmp(&(b.root_left > 0))
                .then(b.hp.total_cmp(&a.hp))
        });

    if let Some(t) = full {
        let d = dist(me.at, t.at);
        let q_in = me.q_ready && d <= q_reach + me.r + t.r;
        let e_in = me.e_ready && d <= e_reach + me.r + t.r;
        let q_fits_root = t.root_left == 0 || t.root_left >= q_arrival_ticks(d);

        // 来得及吃满蓄力 Q 就用 Q；否则（或 Q 在冷却）立刻用 E 引爆
        if q_in && q_fits_root {
            if !matches!(want, Want::Q(Some(id)) if id == t.id) {
                return Some(Call::PressQ(t.id, "detonate 3-stack Blight with Q"));
            }
            return None;
        }
        if e_in {
            if !matches!(want, Want::E(Some(id)) if id == t.id) {
                return Some(Call::PressE(t.id, "detonate 3-stack Blight with fast E"));
            }
            return None;
        }
    }

    // 2. AI 想放 Q/E 打 0 层目标：若场上另有 >=2 层目标（例如 R 扩散目标）则转火；否则在普攻范围内先 A 叠层
    match want {
        Want::Q(tid) => {
            if let Some(stacked) = foes
                .iter()
                .filter(|f| f.stacks >= 2 && dist(me.at, f.at) <= q_reach + me.r + f.r)
                .max_by_key(|f| (f.stacks, f.root_left > 0))
            {
                if tid != Some(stacked.id) {
                    return Some(Call::PressQ(stacked.id, "redirect Q onto stacked Blight target"));
                }
            }
            if let Some(t) = tid.and_then(|id| foes.iter().find(|f| f.id == id)) {
                if t.stacks == 0 && t.hp > EXECUTE_HP && dist(me.at, t.at) <= AA_RANGE + me.r + t.r {
                    return Some(Call::StackWithAttack(t.id, "hold Q on 0-stack in-range foe -> stack Blight first"));
                }
            }
        }
        Want::E(tid) => {
            if let Some(stacked) = foes
                .iter()
                .filter(|f| f.stacks >= 2 && dist(me.at, f.at) <= e_reach + me.r + f.r)
                .max_by_key(|f| (f.stacks, f.root_left > 0))
            {
                if tid != Some(stacked.id) {
                    return Some(Call::PressE(stacked.id, "redirect E onto stacked Blight target"));
                }
            }
            if let Some(t) = tid.and_then(|id| foes.iter().find(|f| f.id == id)) {
                if t.stacks == 0 && t.hp > GW_HP && dist(me.at, t.at) <= AA_RANGE + me.r + t.r {
                    return Some(Call::StackWithAttack(t.id, "hold E on 0-stack in-range foe -> stack Blight first"));
                }
            }
        }
        _ => {}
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

fn ready(e: &StableEntity<'_, '_>, slot: SkillSlotV1) -> bool {
    e.cooldown(slot).is_some_and(|c| c.unlocked && (c.remaining == 0 || c.charges > 0))
}

fn blight_on(e: &StableEntity<'_, '_>) -> usize {
    (0..e.buff_count())
        .filter_map(|i| e.buff_at(i))
        .filter_map(|b| BUFFS.iter().position(|n| b.name() == *n))
        .map(|k| k + 1)
        .max()
        .unwrap_or(0)
}

fn root_left(e: &StableEntity<'_, '_>) -> usize {
    let bind_buff = (0..e.buff_count())
        .filter_map(|i| e.buff_at(i))
        .filter(|b| b.name() == R_BIND)
        .map(|b| b.duration_tick)
        .max()
        .unwrap_or(0);
    let cc = (0..e.cc_count())
        .filter_map(|i| e.cc_at(i))
        .filter(|c| c.kind == CcKindV1::Bind.code() || c.kind == CcKindV1::Stun.code())
        .map(|c| c.tick as usize)
        .max()
        .unwrap_or(0);
    bind_buff.max(cc)
}

fn walking_away(base: Option<InputV1>, me: Pt, to: Pt) -> bool {
    base.is_some_and(|b| {
        b.kind == InputKindV1::Move.code() && dist((b.x as f64, b.y as f64), to) > dist(me, to) + AWAY
    })
}

#[derive(Clone, Default)]
pub struct VarusCombo {
    recalling: bool,
}

impl StablePlayerAi for VarusCombo {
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
        if self.recalling || base.is_some_and(|b| b.kind == InputKindV1::Ult.code()) {
            return None;
        }
        let target_of = |b: InputV1| {
            (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target)).then_some(b.target.target_id)
        };
        let want = match base.and_then(|b| InputKindV1::from_code(b.kind).map(|k| (k, b))) {
            Some((InputKindV1::Skill, b)) => Want::Q(target_of(b)),
            Some((InputKindV1::Skill2, b)) => Want::E(target_of(b)),
            Some((InputKindV1::Attack, b)) => Want::Attack(target_of(b)),
            _ => Want::Other,
        };
        let player = ctx.player_id();
        let (call, target_pt, my_at, line, shown) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            let id = e.id();
            if !e.is_alive()
                || (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| STOP.iter().any(|k| k.code() == c.kind)))
            {
                return None;
            }
            let (x, y) = e.pos();
            let my_at = (x as f64, y as f64);
            let team = e.team();
            let m = Me {
                at: my_at,
                r: e.radius() as f64,
                q_ready: ready(&e, SkillSlotV1::Skill),
                e_ready: ready(&e, SkillSlotV1::Skill2),
            };
            let mut foes = Vec::new();
            for i in 0..sim.entity_count() {
                let Some(u) = sim.entity_at(i) else { continue };
                if u.team() == team || !u.is_alive() || !u.is_champion() || !u.is_targetable() || !sim.is_visible(team, u.id()) {
                    continue;
                }
                let (ux, uy) = u.pos();
                let (uhp, umax) = u.hp();
                foes.push(Foe {
                    id: u.id(),
                    at: (ux as f64, uy as f64),
                    r: u.radius() as f64,
                    hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                    stacks: blight_on(&u),
                    root_left: root_left(&u),
                });
            }
            let c = decide(&m, &foes, want)?;
            let tid = match c {
                Call::PressQ(t, _) | Call::PressE(t, _) | Call::StackWithAttack(t, _) => t,
            };
            let tp = foes.iter().find(|f| f.id == tid).map(|f| f.at)?;
            if walking_away(base, my_at, tp) {
                return None;
            }
            (c, tp, my_at, head(&sim, id), on_screen(&sim))
        };

        let (cands, why): (Vec<InputV1>, &'static str) = match call {
            Call::StackWithAttack(t, why) => (vec![InputV1::action(InputKindV1::Attack, InputTargetV1::target(t))], why),
            Call::PressQ(t, why) => (
                vec![
                    InputV1::action(InputKindV1::Skill, InputTargetV1::target(t)),
                    InputV1::action(InputKindV1::Skill, InputTargetV1::dir((target_pt.0 - my_at.0) as i64, (target_pt.1 - my_at.1) as i64)),
                    InputV1::action(InputKindV1::Skill, InputTargetV1::pos(target_pt.0.max(0.0) as u64, target_pt.1.max(0.0) as u64)),
                ],
                why,
            ),
            Call::PressE(t, why) => (
                vec![
                    InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(target_pt.0.max(0.0) as u64, target_pt.1.max(0.0) as u64)),
                    InputV1::action(InputKindV1::Skill2, InputTargetV1::target(t)),
                ],
                why,
            ),
        };
        let input = cands.into_iter().find(|inp| ctx.is_valid_input(inp))?;
        if let Some(k) = counted(shown) {
            wlog(format!("{line} VARUS COMBO #{k}: {why}"));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me(q: bool, e: bool) -> Me {
        Me { at: (100_000.0, 100_000.0), r: 3_000.0, q_ready: q, e_ready: e }
    }

    fn foe(id: usize, x: f64, hp: f64, stacks: usize, root_left: usize) -> Foe {
        Foe { id, at: (x, 100_000.0), r: 3_000.0, hp, stacks, root_left }
    }

    #[test]
    fn picks_q_when_root_covers_charge_and_fast_e_when_root_ending() {
        // Primary R target with 100 ticks root left -> Q arrives in ~53 ticks -> Q detonates!
        let f_long = foe(1, 150_000.0, 0.8, 3, 100);
        assert_eq!(decide(&me(true, true), &[f_long], Want::Attack(Some(1))), Some(Call::PressQ(1, "detonate 3-stack Blight with Q")));
        // Root only 30 ticks left (< Q arrival ~53) -> use fast E so it doesn't miss!
        let f_short = foe(1, 150_000.0, 0.8, 3, 30);
        assert_eq!(decide(&me(true, true), &[f_short], Want::Attack(Some(1))), Some(Call::PressE(1, "detonate 3-stack Blight with fast E")));
    }

    #[test]
    fn redirects_to_spread_target_and_avoids_zero_stack_dump() {
        let zero = foe(1, 140_000.0, 0.8, 0, 0);
        let spread = foe(2, 170_000.0, 0.8, 3, 75);
        assert_eq!(decide(&me(true, true), &[zero, spread], Want::E(Some(1))), Some(Call::PressQ(2, "detonate 3-stack Blight with Q")));
        // Single 0-stack healthy foe inside AA range -> weave AA to build Blight instead of wasting E
        assert_eq!(decide(&me(false, true), &[zero], Want::E(Some(1))), Some(Call::StackWithAttack(1, "hold E on 0-stack in-range foe -> stack Blight first")));
        // Low HP execute (20%) still allows Q/E immediately
        let exec = foe(1, 140_000.0, 0.2, 0, 0);
        assert_eq!(decide(&me(true, true), &[exec], Want::Q(Some(1))), None);
    }
}
