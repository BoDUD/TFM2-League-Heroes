//! 锐雯连招逻辑（Codex P1-05）：在技能间穿插普攻消耗符文（光速 QA），同时保住第三段 Q 击飞与 R2 斩杀。
//!
//! - 技能一（Q）三段，`league_riven_q_1` / `league_riven_q_2` 计时（4 秒内打完 Q3 击飞）；技能二（E）落地自带 W，一次叠 2 层符文；
//!   符文最多 3 层（`league_riven_rune_1..3`），每次普攻消耗 1 层。
//! - **保住 Q3 击飞**：`q_2` 生效且剩余时间 ≤ `Q3_URGENT`（45 tick）或目标正在脱离近战范围（`22_000..30_000`）时，
//!   立即按 Q3 击飞，绝不为了贪一发普攻而丢掉第三段击飞。
//! - **光速 QA 防符文溢出**：
//!   - 已有 ≥ 2 层符文且 AI 想按 E+W（会再加 2 层直接溢出）且血量健康（≥ 40%，非保命护盾）→ 先普攻消耗一层；
//!   - 已有 ≥ 1 层符文且 AI 想按 Q1/Q2/非紧急 Q3，目标在普攻范围内、普攻即将就绪 → 先普攻消耗符文再接下一段 Q；
//!   - 血量 < 40% 放行 E 护盾保命，目标超出普攻范围放行 E/Q 突进，R2（`ws_go`）照旧优先斩杀。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{head, wlog, RIVEN_GO};

pub const HERO: &str = "league_riven";
pub const PRIORITY: i32 = 110;

pub const RUNES: [&str; 3] = ["league_riven_rune_1", "league_riven_rune_2", "league_riven_rune_3"];
pub const Q1: &str = "league_riven_q_1";
pub const Q2: &str = "league_riven_q_2";

pub const AA_RANGE: f64 = 25_000.0;
pub const Q_RANGE: f64 = 30_000.0;
pub const Q3_ESCAPE_DIST: f64 = 22_000.0;
pub const Q3_URGENT: usize = 45;
pub const E_SHIELD_HP: f64 = 0.40;
pub const AA_SOON: usize = 18;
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
    pub runes: usize,
    pub q2_left: Option<usize>,
    pub q_ready: bool,
    pub aa_cd: usize,
    pub ws_go: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Q(Option<usize>),
    E(Option<usize>),
    R,
    Attack(Option<usize>),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    PressQ3(usize, &'static str),
    WeaveAttack(usize, &'static str),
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
    // R / R2 斩杀期间不阻拦
    if matches!(want, Want::R) || me.ws_go {
        return None;
    }

    let q_reach = sk(Q_RANGE);

    // 1. 保住第三段 Q 击飞：q_2 快过期或目标正要脱离近战 -> 立刻交 Q3
    if let Some(left) = me.q2_left {
        if me.q_ready {
            let q3_target = foes
                .iter()
                .filter(|f| f.champion && dist(me.at, f.at) <= q_reach + me.r + f.r)
                .min_by(|a, b| a.hp.total_cmp(&b.hp));
            if let Some(t) = q3_target {
                let d = dist(me.at, t.at);
                if left <= Q3_URGENT || d >= Q3_ESCAPE_DIST + me.r + t.r {
                    if !matches!(want, Want::Q(_)) {
                        return Some(Call::PressQ3(t.id, "preserve Q3 knockup before timer/escape"));
                    }
                    return None;
                }
            }
        }
    }

    // 2. 技能间穿插普攻（防止符文满层溢出浪费伤害）
    if me.runes > 0 && me.aa_cd <= AA_SOON {
        match want {
            // E+W 一次加 2 层符文：已有 >=2 层且不需要 E 护盾保命 -> 先 A 一刀
            Want::E(t) if me.runes >= 2 && me.hp >= E_SHIELD_HP => {
                if let Some(id) = best_aa_target(me, foes, t) {
                    return Some(Call::WeaveAttack(id, "spend Rune stack before E+W (+2 stacks)"));
                }
            }
            // Q1 / Q2 / 仍有充裕时间的 Q3：有符文且目标就在普攻范围内 -> 先 A 一刀（光速 QA）
            Want::Q(t) => {
                let urgent_q3 = me.q2_left.is_some_and(|l| l <= Q3_URGENT);
                if !urgent_q3 {
                    if let Some(id) = best_aa_target(me, foes, t) {
                        return Some(Call::WeaveAttack(id, "fast-Q weave AA to spend Rune stack"));
                    }
                }
            }
            _ => {}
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

fn rune_count(e: &StableEntity<'_, '_>) -> usize {
    (0..e.buff_count())
        .filter_map(|i| e.buff_at(i))
        .filter_map(|b| RUNES.iter().position(|n| b.name() == *n))
        .map(|k| k + 1)
        .max()
        .unwrap_or(0)
}

fn buff_left(e: &StableEntity<'_, '_>, name: &str) -> Option<usize> {
    (0..e.buff_count())
        .filter_map(|i| e.buff_at(i))
        .filter(|b| b.name() == name)
        .map(|b| b.duration_tick)
        .max()
}

fn walking_away(base: Option<InputV1>, me: Pt, to: Pt) -> bool {
    base.is_some_and(|b| {
        b.kind == InputKindV1::Move.code() && dist((b.x as f64, b.y as f64), to) > dist(me, to) + AWAY
    })
}

#[derive(Clone, Default)]
pub struct RivenCombo {
    recalling: bool,
    logs: usize,
}

impl StablePlayerAi for RivenCombo {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        "league_executes:riven_combo".to_string()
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
        let want = match base.and_then(|b| InputKindV1::from_code(b.kind).map(|k| (k, b))) {
            Some((InputKindV1::Skill, b)) => Want::Q(target_of(b)),
            Some((InputKindV1::Skill2, b)) => Want::E(target_of(b)),
            Some((InputKindV1::Ult, _)) => Want::R,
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
            let m = Me {
                at: (x as f64, y as f64),
                r: e.radius() as f64,
                hp: if max > 0 { hp as f64 / max as f64 } else { 1.0 },
                runes: rune_count(&e),
                q2_left: buff_left(&e, Q2),
                q_ready: ready(&e, SkillSlotV1::Skill),
                aa_cd: e.cooldown(SkillSlotV1::Attack).map_or(0, |c| c.remaining),
                ws_go: buff_left(&e, RIVEN_GO).is_some(),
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
            if let Call::PressQ3(t, _) = c {
                if foes.iter().find(|f| f.id == t).is_some_and(|f| walking_away(base, m.at, f.at)) {
                    return None;
                }
            }
            (c, head(&sim, id))
        };
        let (input, why) = match call {
            Call::PressQ3(t, why) => (InputV1::action(InputKindV1::Skill, InputTargetV1::target(t)), why),
            Call::WeaveAttack(t, why) => (InputV1::action(InputKindV1::Attack, InputTargetV1::target(t)), why),
        };
        if !ctx.is_valid_input(&input) {
            return None;
        }
        self.logs += 1;
        if self.logs <= 40 || self.logs % 100 == 0 {
            wlog(format!("{line} RIVEN COMBO #{}: {why}", self.logs));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me(runes: usize, q2_left: Option<usize>) -> Me {
        Me { at: (100_000.0, 100_000.0), r: 3_000.0, hp: 0.85, runes, q2_left, q_ready: true, aa_cd: 0, ws_go: false }
    }

    fn champ(id: usize, x: f64, hp: f64) -> Foe {
        Foe { id, at: (x, 100_000.0), r: 3_000.0, hp, champion: true }
    }

    #[test]
    fn weaves_aa_on_runes_and_protects_q3_knockup() {
        let close = champ(1, 120_000.0, 0.8);
        // 2 runes + AI wants E (+2 would overcap) -> weave AA first
        assert_eq!(decide(&me(2, None), &[close], Want::E(Some(1))), Some(Call::WeaveAttack(1, "spend Rune stack before E+W (+2 stacks)")));
        // 1 rune + AI wants Q (plenty of Q2 time left) -> fast-Q AA weave
        assert_eq!(decide(&me(1, Some(150)), &[close], Want::Q(Some(1))), Some(Call::WeaveAttack(1, "fast-Q weave AA to spend Rune stack")));
        // Q2 almost expiring (30 ticks) -> fire Q3 immediately instead of losing knockup!
        assert_eq!(decide(&me(3, Some(30)), &[close], Want::Attack(Some(1))), Some(Call::PressQ3(1, "preserve Q3 knockup before timer/escape")));
        assert_eq!(decide(&me(3, Some(30)), &[close], Want::Q(Some(1))), None);
    }

    #[test]
    fn allows_emergency_e_shield_and_r2_execute() {
        let close = champ(1, 120_000.0, 0.8);
        let mut low = me(3, None);
        low.hp = 0.30;
        assert_eq!(decide(&low, &[close], Want::E(Some(1))), None);
        let mut exec = me(3, Some(20));
        exec.ws_go = true;
        assert_eq!(decide(&exec, &[close], Want::Attack(Some(1))), None);
    }
}
