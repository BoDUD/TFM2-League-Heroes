//! 薇古丝连招逻辑（Codex P2-21）：优先兑现敌方英雄身上的暮气标记（`league_vex_g_mark`），并保留贴脸自保恐惧。
//!
//! - E（技能二）与敌方突进给目标挂上 `league_vex_g_mark`，普攻、Q（技能一）和近身 W 均可引爆并缩短终焉恐惧冷却 25%；
//! - **贴脸自保优先**：敌方英雄贴脸（≤ `28_000`）且终焉恐惧已就绪（`!league_vex_p_wait`）或自身血量 < 45% 时，
//!   优先就近普攻/触发 W 自保恐惧，不去贪远处暮气目标；
//! - **优先兑现暮气**：射程内有携带暮气标记的敌方英雄时，把普攻或 Q 精准对准该暮气目标引爆；
//! - **E → Q 衔接**：AI 想对未挂暮气的敌方英雄放 Q、且 E 就绪且目标在 E 射程内时，先交 E 挂暮气+减速，随后 Q 立刻引爆。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{head, logged, vx, wlog, ID};

pub const PRIORITY: i32 = 110;
pub const AA_RANGE: f64 = 55_000.0;
pub const Q_RANGE: f64 = 80_000.0;
pub const E_RANGE: f64 = 70_000.0;
pub const W_PEEL_R: f64 = 28_000.0;
pub const LOW_PEEL_HP: f64 = 0.45;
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
    pub gloom: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub q_ready: bool,
    pub e_ready: bool,
    pub doom_ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Attack(Option<usize>),
    Q(Option<usize>),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    PopGloomAttack(usize, &'static str),
    PopGloomQ(usize, &'static str),
    CastEFirst(usize, &'static str),
}

pub fn decide(me: &Me, foes: &[Foe], want: Want) -> Option<Call> {
    // 1. 被贴脸时保留近身 W/恐惧自保，绝不为了贪远处暮气放弃自保
    let melee_diver = foes
        .iter()
        .find(|f| dist(me.at, f.at) <= sk(W_PEEL_R) + me.r + f.r);
    if let Some(diver) = melee_diver {
        if me.doom_ready || me.hp < LOW_PEEL_HP {
            if let Want::Attack(tid) = want {
                if tid != Some(diver.id) {
                    return Some(Call::PopGloomAttack(diver.id, "self-peel: melee AA/W fear on diver"));
                }
            }
            return None;
        }
    }

    // 2. 优先兑现携带暮气标记的敌方英雄（普攻或 Q）
    let q_reach = sk(Q_RANGE);
    let e_reach = sk(E_RANGE);
    match want {
        Want::Attack(tid) => {
            if tid.is_some_and(|id| foes.iter().any(|f| f.id == id && f.gloom)) {
                return None;
            }
            if let Some(marked) = foes
                .iter()
                .filter(|f| f.gloom && dist(me.at, f.at) <= AA_RANGE + me.r + f.r)
                .min_by(|a, b| a.hp.total_cmp(&b.hp))
            {
                return Some(Call::PopGloomAttack(marked.id, "redirect AA to detonate Gloom mark"));
            }
        }
        Want::Q(tid) => {
            if tid.is_some_and(|id| foes.iter().any(|f| f.id == id && f.gloom)) {
                return None;
            }
            if let Some(marked) = foes
                .iter()
                .filter(|f| f.gloom && dist(me.at, f.at) <= q_reach + me.r + f.r)
                .min_by(|a, b| a.hp.total_cmp(&b.hp))
            {
                return Some(Call::PopGloomQ(marked.id, "redirect Q to detonate Gloom mark"));
            }
            // 无暮气目标、E 也好了且目标在 E 射程内 -> 先 E 挂暮气再 Q 引爆
            if me.e_ready {
                if let Some(t) = tid.and_then(|id| foes.iter().find(|f| f.id == id)) {
                    if !t.gloom && t.hp > 0.25 && dist(me.at, t.at) <= e_reach + me.r + t.r {
                        return Some(Call::CastEFirst(t.id, "E before Q to apply and detonate Gloom"));
                    }
                }
            }
        }
        Want::Other => {
            if me.q_ready {
                if let Some(marked) = foes
                    .iter()
                    .filter(|f| f.gloom && dist(me.at, f.at) <= q_reach + me.r + f.r)
                    .min_by(|a, b| a.hp.total_cmp(&b.hp))
                {
                    return Some(Call::PopGloomQ(marked.id, "Gloom marked -> Q detonate"));
                }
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

fn walking_away(base: Option<InputV1>, me: Pt, to: Pt) -> bool {
    base.is_some_and(|b| {
        b.kind == InputKindV1::Move.code() && dist((b.x as f64, b.y as f64), to) > dist(me, to) + AWAY
    })
}

#[derive(Clone, Default)]
pub struct VexCombo {
    recalling: bool,
    n: usize,
}

impl StablePlayerAi for VexCombo {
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
        if self.recalling || base.is_some_and(|b| b.kind == InputKindV1::Ult.code()) {
            return None;
        }
        let target_of = |b: InputV1| {
            (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target)).then_some(b.target.target_id)
        };
        let want = match base.and_then(|b| InputKindV1::from_code(b.kind).map(|k| (k, b))) {
            Some((InputKindV1::Attack, b)) => Want::Attack(target_of(b)),
            Some((InputKindV1::Skill, b)) => Want::Q(target_of(b)),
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
            let p_wait = vx("p_wait");
            let g_mark = vx("g_mark");
            let m = Me {
                at: (x as f64, y as f64),
                r: e.radius() as f64,
                hp: if max > 0 { hp as f64 / max as f64 } else { 1.0 },
                q_ready: ready(&e, SkillSlotV1::Skill),
                e_ready: ready(&e, SkillSlotV1::Skill2),
                doom_ready: !e.any_buff(|bf| bf.name() == p_wait),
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
                    gloom: u.any_buff(|bf| bf.name() == g_mark),
                });
            }
            let c = decide(&m, &foes, want)?;
            let tid = match c {
                Call::PopGloomAttack(t, _) | Call::PopGloomQ(t, _) | Call::CastEFirst(t, _) => t,
            };
            if matches!(c, Call::PopGloomQ(..) | Call::CastEFirst(..)) {
                if foes.iter().find(|f| f.id == tid).is_some_and(|f| walking_away(base, m.at, f.at)) {
                    return None;
                }
            }
            (c, head(&sim, id))
        };
        let (input, why) = match call {
            Call::PopGloomAttack(t, why) => (InputV1::action(InputKindV1::Attack, InputTargetV1::target(t)), why),
            Call::PopGloomQ(t, why) => (InputV1::action(InputKindV1::Skill, InputTargetV1::target(t)), why),
            Call::CastEFirst(t, why) => (InputV1::action(InputKindV1::Skill2, InputTargetV1::target(t)), why),
        };
        if !ctx.is_valid_input(&input) {
            return None;
        }
        self.n += 1;
        if logged(self.n) {
            wlog(format!("{line} VEX COMBO #{}: {why}", self.n));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detonates_gloom_mark_prefers_e_before_q_and_keeps_melee_peel() {
        let m = Me { at: (100_000.0, 100_000.0), r: 3_000.0, hp: 0.8, q_ready: true, e_ready: true, doom_ready: false };
        let clean = Foe { id: 1, at: (145_000.0, 100_000.0), r: 3_000.0, hp: 0.8, gloom: false };
        let gloom = Foe { id: 2, at: (150_000.0, 100_000.0), r: 3_000.0, hp: 0.8, gloom: true };
        // Redirect AA & Q onto Gloom-marked champion
        assert_eq!(decide(&m, &[clean, gloom], Want::Attack(Some(1))), Some(Call::PopGloomAttack(2, "redirect AA to detonate Gloom mark")));
        assert_eq!(decide(&m, &[clean, gloom], Want::Q(Some(1))), Some(Call::PopGloomQ(2, "redirect Q to detonate Gloom mark")));
        // Unmarked target + E ready -> E before Q
        assert_eq!(decide(&m, &[clean], Want::Q(Some(1))), Some(Call::CastEFirst(1, "E before Q to apply and detonate Gloom")));
        // Diver in melee with Doom fear ready -> self-peel diver first!
        let diver = Foe { id: 3, at: (120_000.0, 100_000.0), r: 3_000.0, hp: 0.9, gloom: false };
        let m_doom = Me { doom_ready: true, ..m };
        assert_eq!(decide(&m_doom, &[diver, gloom], Want::Attack(Some(2))), Some(Call::PopGloomAttack(3, "self-peel: melee AA/W fear on diver")));
    }
}
