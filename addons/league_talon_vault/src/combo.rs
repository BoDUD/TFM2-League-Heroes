//! 泰隆连招逻辑（Codex P1-08）：三层伤口（`WOUND_MAX = 3`）后稳稳补到触发流血的关键普攻。
//!
//! - 技能命中叠 `league_talon_vault_w`（最多 3 层），普攻命中 3 层目标触发 `league_talon_vault:edge` 流血爆发；
//! - **三层伤口必补普攻**：
//!   - 射程内有携带 3 层伤口且未在流血的敌方英雄、且处于安全环境（非残血逃命、非顶塔送死、未严重以少打多）时，
//!     直接锁定该目标普攻（阻止中途乱切目标或白交技能漏掉流血收尾）；
//!   - 目标带 3 层伤口但略超出近战普攻范围（`23_000..40_000`）且 Q（技能二）就绪且安全 → 用 Q 贴身立刻接普攻；
//! - **按当前叠层决定补 R 还是直接 A**：
//!   - 目标已 3 层伤口 → 不在普攻可触发流血前乱按 R 浪费时机（残血隐身脱战除外）；
//!   - 目标 2 层伤口且 R 就绪且安全 → 可直接 R 叠满 3 层再补普攻；
//! - **保命退路**：自身残血（< 30%）或被重围（敌人比友军多 ≥ 2）且目标并非一刀斩杀时，保留原有撤离判断不强求补刀。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{head, tally, wlog, BLEED, ID, WOUND, WOUND_MAX};

pub const HERO: &str = "league_talon";
pub const PRIORITY: i32 = 110;

pub const AA_RANGE: f64 = 23_000.0;
pub const Q_RANGE: f64 = 40_000.0;
pub const R_RANGE: f64 = 30_000.0;
pub const SAFE_HP: f64 = 0.30;
pub const TOWER_SAFE_HP: f64 = 0.55;
pub const KILL_HP: f64 = 0.25;
pub const TOWER_REACH: f64 = 75_000.0;
pub const CROWD_R: f64 = 55_000.0;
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
    pub wounds: usize,
    pub bleeding: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub q_ready: bool,
    pub r_ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Attack(Option<usize>),
    R,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    ProcBleedAttack(usize, &'static str),
    GapCloseQ(usize, &'static str),
    FinishStackR(usize, &'static str),
}

fn safe_to_proc(me: &Me, target: &Foe, foes: &[Foe], allies: &[Pt], towers: &[Pt]) -> bool {
    if me.hp < SAFE_HP && target.hp > KILL_HP {
        return false;
    }
    let under_tower = towers.iter().any(|&t| dist(t, target.at) <= TOWER_REACH);
    if under_tower && me.hp < TOWER_SAFE_HP && target.hp > KILL_HP {
        return false;
    }
    let cr = sk(CROWD_R);
    let enemies_near = foes.iter().filter(|f| dist(target.at, f.at) <= cr).count();
    let allies_near = 1 + allies.iter().filter(|&&a| dist(target.at, a) <= cr).count();
    if enemies_near >= allies_near + 2 && me.hp < 0.50 && target.hp > KILL_HP {
        return false;
    }
    true
}

pub fn decide(me: &Me, foes: &[Foe], allies: &[Pt], towers: &[Pt], want: Want) -> Option<Call> {
    // 残血隐身逃生时的 R 不阻拦
    if matches!(want, Want::R) && me.hp < SAFE_HP {
        return None;
    }

    // 1. 已有 3 层伤口且未流血的目标 -> 优先稳稳补到这一刀普攻（不切目标、不先浪费技能）
    let ready_proc = foes
        .iter()
        .filter(|f| f.wounds >= WOUND_MAX && !f.bleeding)
        .min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at)));

    if let Some(t) = ready_proc {
        if safe_to_proc(me, t, foes, allies, towers) {
            let d = dist(me.at, t.at);
            if d <= AA_RANGE + me.r + t.r {
                if !matches!(want, Want::Attack(Some(id)) if id == t.id) {
                    return Some(Call::ProcBleedAttack(t.id, "3 wounds -> lock bleed-proc AA on same target"));
                }
                return None;
            }
            if me.q_ready && d <= sk(Q_RANGE) + me.r + t.r {
                return Some(Call::GapCloseQ(t.id, "3 wounds just out of AA -> Q gap-close to proc bleed"));
            }
        }
    }

    // 2. 目标 2 层伤口且在 R 射程内、R 就绪且安全 -> 补 R 叠满 3 层伤口
    if me.r_ready && !matches!(want, Want::R) {
        if let Some(two) = foes
            .iter()
            .filter(|f| f.wounds == WOUND_MAX - 1 && !f.bleeding && dist(me.at, f.at) <= sk(R_RANGE) + me.r + f.r)
            .filter(|f| safe_to_proc(me, f, foes, allies, towers))
            .min_by(|a, b| a.hp.total_cmp(&b.hp))
        {
            return Some(Call::FinishStackR(two.id, "2 wounds in melee -> R to reach 3-wound bleed"));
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

fn ready(e: &StableEntity<'_, '_>, slot: SkillSlotV1) -> bool {
    e.cooldown(slot).is_some_and(|c| c.unlocked && (c.remaining == 0 || c.charges > 0))
}

pub fn wound_stacks(e: &StableEntity<'_, '_>) -> usize {
    (0..e.buff_count()).filter_map(|i| e.buff_at(i)).filter(|b| b.name() == WOUND).count()
}

pub fn is_bleeding(e: &StableEntity<'_, '_>) -> bool {
    e.any_buff(|b| b.name() == BLEED)
}

/// 翻墙被动侧判断：泰隆血量不低于 `e_low` 且近身就有 3 层伤口待普攻触发流血时，暂缓非紧急被围翻墙。
pub fn has_melee_three_wound_proc(sim: &StableSim<'_>, _me: usize, team: usize, here: Pt) -> bool {
    let reach = AA_RANGE + 8_000.0;
    (0..sim.entity_count()).filter_map(|i| sim.entity_at(i)).any(|u| {
        if u.team() == team || !u.is_champion() || !u.is_alive() || !u.is_targetable() || !sim.is_visible(team, u.id()) {
            return false;
        }
        let (x, y) = u.pos();
        dist(here, (x as f64, y as f64)) <= reach && wound_stacks(&u) >= WOUND_MAX && !is_bleeding(&u)
    })
}

fn walking_away(base: Option<InputV1>, me: Pt, to: Pt) -> bool {
    base.is_some_and(|b| {
        b.kind == InputKindV1::Move.code() && dist((b.x as f64, b.y as f64), to) > dist(me, to) + AWAY
    })
}

#[derive(Clone, Default)]
pub struct TalonCombo {
    recalling: bool,
}

impl StablePlayerAi for TalonCombo {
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
        let want = match base.and_then(|b| InputKindV1::from_code(b.kind).map(|k| (k, b))) {
            Some((InputKindV1::Attack, b)) => {
                let t = (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target)).then_some(b.target.target_id);
                Want::Attack(t)
            }
            Some((InputKindV1::Ult, _)) => Want::R,
            _ => Want::Other,
        };
        let player = ctx.player_id();
        let (call, line, do_log) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            let id = e.id();
            if !e.is_alive()
                || (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| STOP.iter().any(|k| k.code() == c.kind)))
            {
                return None;
            }
            let (hp, max) = e.hp();
            let (x, y) = e.pos();
            let team = e.team();
            let m = Me {
                at: (x as f64, y as f64),
                r: e.radius() as f64,
                hp: if max > 0 { hp as f64 / max as f64 } else { 1.0 },
                q_ready: ready(&e, SkillSlotV1::Skill2),
                r_ready: ready(&e, SkillSlotV1::Ult),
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
                        wounds: wound_stacks(&u),
                        bleeding: is_bleeding(&u),
                    });
                }
            }
            let c = decide(&m, &foes, &allies, &towers, want)?;
            let tid = match c {
                Call::ProcBleedAttack(t, _) | Call::GapCloseQ(t, _) | Call::FinishStackR(t, _) => t,
            };
            if foes.iter().find(|f| f.id == tid).is_some_and(|f| walking_away(base, m.at, f.at)) {
                return None;
            }
            (c, head(&sim, id), tally(&sim, "combo"))
        };
        let (input, why) = match call {
            Call::ProcBleedAttack(t, why) => (InputV1::action(InputKindV1::Attack, InputTargetV1::target(t)), why),
            Call::GapCloseQ(t, why) => (InputV1::action(InputKindV1::Skill2, InputTargetV1::target(t)), why),
            Call::FinishStackR(t, why) => (InputV1::action(InputKindV1::Ult, InputTargetV1::target(t)), why),
        };
        if !ctx.is_valid_input(&input) {
            return None;
        }
        if let Some(k) = do_log {
            wlog(format!("{line} TALON COMBO #{k}: {why}"));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me(hp: f64) -> Me {
        Me { at: (100_000.0, 100_000.0), r: 3_000.0, hp, q_ready: true, r_ready: true }
    }

    fn foe(id: usize, x: f64, hp: f64, wounds: usize) -> Foe {
        Foe { id, at: (x, 100_000.0), r: 3_000.0, hp, wounds, bleeding: false }
    }

    #[test]
    fn locks_aa_on_three_wound_target_instead_of_switching_or_wasting_r() {
        let marked = foe(1, 118_000.0, 0.6, 3);
        let other = foe(2, 115_000.0, 0.8, 0);
        // AI tries to hit #2 or press R -> force bleed-proc AA on #1
        assert_eq!(decide(&me(0.8), &[marked, other], &[], &[], Want::Attack(Some(2))), Some(Call::ProcBleedAttack(1, "3 wounds -> lock bleed-proc AA on same target")));
        assert_eq!(decide(&me(0.8), &[marked, other], &[], &[], Want::R), Some(Call::ProcBleedAttack(1, "3 wounds -> lock bleed-proc AA on same target")));
    }

    #[test]
    fn respects_low_hp_escape_and_gap_closes_q_when_slightly_far() {
        let marked = foe(1, 132_000.0, 0.6, 3);
        assert_eq!(decide(&me(0.8), &[marked], &[], &[], Want::Other), Some(Call::GapCloseQ(1, "3 wounds just out of AA -> Q gap-close to proc bleed")));
        // Low HP (< 30%) against healthy target -> do NOT force reckless proc or block stealth R escape
        assert_eq!(decide(&me(0.20), &[marked], &[], &[], Want::R), None);
        assert_eq!(decide(&me(0.20), &[marked], &[], &[], Want::Other), None);
    }
}
