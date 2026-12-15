//! 卢锡安连招逻辑（Codex P1-04）：让双枪被动（`ls_1` / `ls_2`）在下一轮技能与 R 之前及时打出。
//!
//! - 技能一（Q）挂 `league_lucian_ls_1`，技能二（E+W 合并）挂 `ls_1` + `ls_2`（两次双枪），R 引导会锁定普攻 180 tick。
//! - 若身上已有 `ls_1` 或 `ls_2`，且敌方英雄在普攻射程内（`55_000` + 半径），而 AI 试图立刻连续按 Q / E / R：
//!   先改为普攻消耗当前双枪（打出 `Q -> A -> E+W -> A -> A` 节奏），避免层数覆盖或白白延迟。
//! - **退出与保命条件**：
//!   - 敌人贴脸突进（≤ `30_000`）或自身残血（< 35%）时，立刻放行 E（技能二）后撤拉扯；
//!   - 射程内已无敌方英雄（敌人跑出普攻范围）时，立刻放行 R（大招）远程扫射或 E 追击。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{counted, head, wlog, FORM, ID};

pub const PRIORITY: i32 = 110;

pub const LS_1: &str = "league_lucian_ls_1";
pub const LS_2: &str = "league_lucian_ls_2";

pub const AA_RANGE: f64 = 55_000.0;
pub const Q_RANGE: f64 = 70_000.0;
pub const E_DANGER_R: f64 = 30_000.0;
pub const FLEE_HP: f64 = 0.35;
pub const AA_SOON: usize = 20;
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
    pub champion: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub ls_stacks: usize,
    pub aa_cd: usize,
    pub q_ready: bool,
    pub r_channeling: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Q(Option<usize>),
    E(Option<usize>),
    R(Option<usize>),
    Attack(Option<usize>),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    WeaveAttack(usize, &'static str),
    PressQ(usize, &'static str),
}

fn in_aa(me: &Me, f: &Foe) -> bool {
    dist(me.at, f.at) <= AA_RANGE + me.r + f.r
}

fn best_aa_target(me: &Me, foes: &[Foe], prefer: Option<usize>) -> Option<usize> {
    if let Some(id) = prefer {
        if foes.iter().any(|f| f.id == id && in_aa(me, f)) {
            return Some(id);
        }
    }
    foes.iter()
        .filter(|f| f.champion && in_aa(me, f))
        .min_by(|a, b| a.hp.total_cmp(&b.hp))
        .or_else(|| foes.iter().filter(|f| in_aa(me, f)).min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at))))
        .map(|f| f.id)
}

pub fn decide(me: &Me, foes: &[Foe], want: Want) -> Option<Call> {
    if me.r_channeling {
        return None;
    }

    // 1. 已有双枪层数时：先打出强化双枪，再交下一个技能（避免 Q/E 覆盖或 R 锁普攻浪费层数）
    if me.ls_stacks > 0 && me.aa_cd <= AA_SOON {
        let diver_close = foes.iter().any(|f| f.champion && dist(me.at, f.at) <= sk(E_DANGER_R) + me.r + f.r);
        match want {
            Want::Q(t) => {
                if let Some(id) = best_aa_target(me, foes, t) {
                    return Some(Call::WeaveAttack(id, "spend Lightslinger AA before Q"));
                }
            }
            Want::E(t) => {
                // 敌人贴脸突进或自身残血：立刻放行 E 后撤保命，绝不为补 A 推迟后撤
                if me.hp < FLEE_HP || diver_close {
                    return None;
                }
                if let Some(id) = best_aa_target(me, foes, t) {
                    return Some(Call::WeaveAttack(id, "spend Lightslinger AA before E+W"));
                }
            }
            Want::R(t) => {
                // 只有射程内还有敌方英雄时才先打完双枪；目标已跑出普攻范围则直接放行 R
                let champ_in_aa = foes
                    .iter()
                    .filter(|f| f.champion && in_aa(me, f))
                    .min_by(|a, b| a.hp.total_cmp(&b.hp))
                    .map(|f| f.id);
                if let Some(id) = t.filter(|&id| foes.iter().any(|f| f.id == id && f.champion && in_aa(me, f))).or(champ_in_aa) {
                    return Some(Call::WeaveAttack(id, "spend Lightslinger AA before R channel"));
                }
            }
            Want::Attack(_) | Want::Other => {}
        }
    }

    // 2. 没有双枪层数、AI 在平 A 且 Q 就绪 -> 先 Q 起手触发 `Q -> A -> E+W -> A -> A`
    if me.ls_stacks == 0 && me.q_ready {
        if let Want::Attack(t) = want {
            let q_reach = sk(Q_RANGE);
            if let Some(f) = t
                .and_then(|id| foes.iter().find(|f| f.id == id && f.champion && dist(me.at, f.at) <= q_reach + me.r + f.r))
            {
                return Some(Call::PressQ(f.id, "open with Q for Lightslinger weave"));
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

fn ready(e: &StableEntity<'_, '_>, slot: SkillSlotV1) -> bool {
    e.cooldown(slot).is_some_and(|c| c.unlocked && (c.remaining == 0 || c.charges > 0))
}

fn walking_away(base: Option<InputV1>, me: Pt, to: Pt) -> bool {
    base.is_some_and(|b| {
        b.kind == InputKindV1::Move.code() && dist((b.x as f64, b.y as f64), to) > dist(me, to) + AWAY
    })
}

#[derive(Clone, Default)]
pub struct LucianCombo {
    recalling: bool,
}

impl StablePlayerAi for LucianCombo {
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
        init.champion_name == ID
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
            Some((InputKindV1::Skill, b)) => Want::Q(target_of(b)),
            Some((InputKindV1::Skill2, b)) => Want::E(target_of(b)),
            Some((InputKindV1::Ult, b)) => Want::R(target_of(b)),
            Some((InputKindV1::Attack, b)) => Want::Attack(target_of(b)),
            _ => Want::Other,
        };

        let player = ctx.player_id();
        let (call, line) = {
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
            let ls_stacks = usize::from(e.any_buff(|b| b.name() == LS_1)) + usize::from(e.any_buff(|b| b.name() == LS_2));
            let aa_cd = e.cooldown(SkillSlotV1::Attack).map_or(0, |c| c.remaining);
            let m = Me {
                at: (x as f64, y as f64),
                r: e.radius() as f64,
                hp: if max > 0 { hp as f64 / max as f64 } else { 1.0 },
                ls_stacks,
                aa_cd,
                q_ready: ready(&e, SkillSlotV1::Skill),
                r_channeling: e.any_buff(|b| b.name() == FORM),
            };
            let mut foes = Vec::new();
            for i in 0..sim.entity_count() {
                let Some(u) = sim.entity_at(i) else { continue };
                if u.team() == team || !u.is_alive() || u.is_tower() || !u.is_targetable() || !sim.is_visible(team, u.id()) {
                    continue;
                }
                let (ux, uy) = u.pos();
                let (uhp, umax) = u.hp();
                foes.push(Foe {
                    id: u.id(),
                    at: (ux as f64, uy as f64),
                    r: u.radius() as f64,
                    hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                    champion: u.is_champion(),
                });
            }
            let c = decide(&m, &foes, want)?;
            if let Call::PressQ(t, _) = c {
                if foes.iter().find(|f| f.id == t).is_some_and(|f| walking_away(base, m.at, f.at)) {
                    return None;
                }
            }
            (c, head(&sim, id))
        };

        let (input, why) = match call {
            Call::WeaveAttack(t, why) => (InputV1::action(InputKindV1::Attack, InputTargetV1::target(t)), why),
            Call::PressQ(t, why) => (InputV1::action(InputKindV1::Skill, InputTargetV1::target(t)), why),
        };
        if !ctx.is_valid_input(&input) {
            return None;
        }
        if let Some(k) = counted("combo") {
            wlog(format!("{line} LUCIAN COMBO #{k}: {why}"));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me(ls: usize) -> Me {
        Me { at: (100_000.0, 100_000.0), r: 3_000.0, hp: 0.9, ls_stacks: ls, aa_cd: 0, q_ready: true, r_channeling: false }
    }

    fn champ(id: usize, x: f64, hp: f64) -> Foe {
        Foe { id, at: (x, 100_000.0), r: 3_000.0, hp, champion: true }
    }

    #[test]
    fn weaves_lightslinger_before_next_spell_or_r() {
        let f = champ(1, 145_000.0, 0.8);
        // Has ls_1 stack -> veto Q/E/R into AA
        assert_eq!(decide(&me(1), &[f], Want::E(Some(1))), Some(Call::WeaveAttack(1, "spend Lightslinger AA before E+W")));
        assert_eq!(decide(&me(2), &[f], Want::Q(Some(1))), Some(Call::WeaveAttack(1, "spend Lightslinger AA before Q")));
        assert_eq!(decide(&me(1), &[f], Want::R(Some(1))), Some(Call::WeaveAttack(1, "spend Lightslinger AA before R channel")));
    }

    #[test]
    fn preserves_emergency_e_disengage_and_out_of_range_r() {
        // Enemy diver in melee -> NEVER delay E disengage!
        let diver = champ(1, 120_000.0, 0.8);
        assert_eq!(decide(&me(1), &[diver], Want::E(Some(1))), None);
        // Target left AA range -> allow R directly!
        let far = champ(1, 175_000.0, 0.4);
        assert_eq!(decide(&me(1), &[far], Want::R(Some(1))), None);
    }
}
