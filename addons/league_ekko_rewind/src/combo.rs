//! 艾克连招逻辑（Codex P2-12）：先 Q 减速再交 E+W（`skill2`）进场，确保双方留在 W 时间球成形圈内触发眩晕，
//! 同时绝不阻拦 R 紧急撤离（`UltAi` 优先级 100 优先执行）。
//!
//! - 技能二（`skill2`）在 `!league_ekko_w_cd` 时同时扔出 W 时间球（1.5 秒 = 90 tick 成形）并 E 突进。
//! - 若 AI 想在目标尚未减速、Q（技能一）就绪、W 也未进冷却时直接交 `skill2` 进场 → 先扔 **Q** 减速留人，
//!   随后再 E+W 进圈引爆控制；若目标已带减速（`league_ekko_q_slow` / 任意减速）或残血收割（≤ 30%）则直接放行 E+W。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{head, wlog, HERO, ID};

pub const PRIORITY: i32 = 110;
pub const W_CD: &str = "league_ekko_w_cd";
pub const Z_SLOW: &str = "league_ekko_z_slow";

pub const Q_RANGE: f64 = 55_000.0;
pub const KILL_HP: f64 = 0.30;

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
    pub slowed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub q_ready: bool,
    pub w_ready: bool,
}

/// AI 想直接按 E+W（`skill2`）时：若 W 即将随 E 扔出且 Q 就绪、目标未减速且非残血斩杀，先 Q 减速留人。
pub fn should_q_before_ew(me: &Me, target: &Foe) -> bool {
    me.q_ready
        && me.w_ready
        && me.hp >= 0.35
        && !target.slowed
        && target.hp > KILL_HP
        && dist(me.at, target.at) <= sk(Q_RANGE) + me.r + target.r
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

#[derive(Clone, Default)]
pub struct EkkoCombo {
    recalling: bool,
    logs: usize,
}

impl StablePlayerAi for EkkoCombo {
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
        let b = base?;
        // 绝不干扰 R 撤离（UltAi 已按优先级 100 跑过）
        if InputKindV1::from_code(b.kind) != Some(InputKindV1::Skill2) {
            return None;
        }
        let tid = (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target)).then_some(b.target.target_id)?;
        let player = ctx.player_id();
        let (target_pt, my_at, line) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            let id = e.id();
            if !e.is_alive()
                || (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| STOP.iter().any(|k| k.code() == c.kind)))
            {
                return None;
            }
            let u = sim.get_entity(tid)?;
            if !u.is_alive() || !u.is_champion() || u.team() == e.team() || !u.is_targetable() || !sim.is_visible(e.team(), tid) {
                return None;
            }
            let (hp, max) = e.hp();
            let (x, y) = e.pos();
            let (ux, uy) = u.pos();
            let (uhp, umax) = u.hp();
            let slowed = (0..u.buff_count())
                .filter_map(|i| u.buff_at(i))
                .any(|bf| bf.move_speed_mult < 0 || bf.name() == Z_SLOW);
            let m = Me {
                at: (x as f64, y as f64),
                r: e.radius() as f64,
                hp: if max > 0 { hp as f64 / max as f64 } else { 1.0 },
                q_ready: ready(&e, SkillSlotV1::Skill),
                w_ready: !e.any_buff(|bf| bf.name() == W_CD),
            };
            let f = Foe {
                id: tid,
                at: (ux as f64, uy as f64),
                r: u.radius() as f64,
                hp: if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 },
                slowed,
            };
            if !should_q_before_ew(&m, &f) {
                return None;
            }
            (f.at, m.at, head(&sim, id))
        };
        let cands = [
            InputV1::action(InputKindV1::Skill, InputTargetV1::target(tid)),
            InputV1::action(InputKindV1::Skill, InputTargetV1::dir((target_pt.0 - my_at.0) as i64, (target_pt.1 - my_at.1) as i64)),
            InputV1::action(InputKindV1::Skill, InputTargetV1::pos(target_pt.0.max(0.0) as u64, target_pt.1.max(0.0) as u64)),
        ];
        let input = cands.into_iter().find(|inp| ctx.is_valid_input(inp))?;
        self.logs += 1;
        if self.logs <= 40 || self.logs % 100 == 0 {
            wlog(format!("{line} EKKO COMBO #{}: Q slow before E+W on #{tid}", self.logs));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn casts_q_slow_before_ew_when_unslowed_and_healthy() {
        let m = Me { at: (100_000.0, 100_000.0), r: 3_000.0, hp: 0.85, q_ready: true, w_ready: true };
        let f = Foe { id: 1, at: (140_000.0, 100_000.0), r: 3_000.0, hp: 0.8, slowed: false };
        assert!(should_q_before_ew(&m, &f));
        // Already slowed -> let E+W go immediately
        assert!(!should_q_before_ew(&m, &Foe { slowed: true, ..f }));
        // Low HP execute -> let E+W go immediately
        assert!(!should_q_before_ew(&m, &Foe { hp: 0.25, ..f }));
        // W already on CD -> normal E dash
        assert!(!should_q_before_ew(&Me { w_ready: false, ..m }, &f));
    }
}
