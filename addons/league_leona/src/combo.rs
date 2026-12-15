//! 蕾欧娜连招逻辑（Codex P1-07 + PR #903 审查修复）：
//!
//! - 技能二（E）弹道 `league_leona_e_seek` 命中首名敌方英雄时，副本挂载原生效果 `league_leona:e_hit` 写入短时按施法者隔离标记
//!   `league_leona_ehit:{caster}`（45 tick），避免把视觉特效名 `league_leona_e_root` 误当状态读取，也避免与队友禁锢混淆；
//! - **保后排优先**：若友方残血英雄（< 45%）身边有敌方英雄突脸且 Q 就绪 → 优先用 Q 晕住突进者保人；
//! - **E 命中锁定 Q**：落地后把 Q 严格锁定在实际被本蕾欧娜 E 命中的英雄身上（剩余禁锢 ≤ 18 tick 时衔接，避免重叠），
//!   前排挡 E 且另有敌人被队友禁锢时，Q 仍准确跟随实际拦截者；
//! - **Q 接 R 无缝预放**：对已被 Q 眩晕且带日光的目标，在剩余眩晕 ≤ `R_PRECAST_MAX`（52 tick）时预放 R（精确对齐 50 tick 落地）；
//! - **远程多人开团**：远处有 ≥ 2 名敌方英雄聚团且队友在附近时，允许 R 远距离开团。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{counted, head, wlog, ID, MARK};

pub const PRIORITY: i32 = 110;
/// `league_leona:e_hit` 写在被 E 实际撞中的敌方英雄身上的按施法者隔离标记：`league_leona_ehit:{caster}`。
pub const E_HIT_PREFIX: &str = "league_leona_ehit:";
pub const E_HIT_TICKS: usize = 45;

pub const Q_RANGE: f64 = 26_000.0;
pub const R_RANGE: f64 = 80_000.0;
pub const R_CORE_R: f64 = 16_000.0;
pub const PEEL_ALLY_HP: f64 = 0.45;
pub const PEEL_THREAT_R: f64 = 32_000.0;
/// Q 眩晕 60 tick，R 起手 12 + 延时 38 = 50 tick：剩余控制 ≤ 52 tick 时预放 R 几乎零重叠。
pub const R_PRECAST_MAX: u64 = 52;
pub const R_OVERLAP_WAIT: u64 = 56;
pub const E_CHAIN_Q_LEFT: u64 = 18;
pub const TEAM_FOLLOW_R: f64 = 75_000.0;
pub const AWAY: f64 = 10_000.0;

pub type Pt = (f64, f64);

pub fn dist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

pub fn e_hit_name(caster: usize) -> String {
    format!("{E_HIT_PREFIX}{caster}")
}

/// 敌方英雄身上的真实 buff 列表 -> 是否被**这位蕾欧娜**的 E 实际命中。
pub fn is_e_victim_of(caster: usize, enemy_buffs: &[&str]) -> bool {
    let tag = e_hit_name(caster);
    enemy_buffs.iter().any(|&n| n == tag)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foe {
    pub id: usize,
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub e_rooted: bool,
    pub sunlight: bool,
    pub stun_left: u64,
    pub bind_left: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ally {
    pub at: Pt,
    pub hp: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub at: Pt,
    pub r: f64,
    pub q_ready: bool,
    pub r_ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Q(Option<usize>),
    R(Option<usize>),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Call {
    PressQ(usize, &'static str),
    PressR(usize, Pt, &'static str),
    DelayR(usize, &'static str),
}

pub fn decide(me: &Me, foes: &[Foe], allies: &[Ally], want: Want) -> Option<Call> {
    let q_reach = sk(Q_RANGE);
    let r_reach = sk(R_RANGE);
    let r_core = sk(R_CORE_R);

    // 1. 队友急需保护：优先留/交 Q 晕住贴在残血队友身边的敌人
    if me.q_ready {
        let peel_threat = foes
            .iter()
            .filter(|f| dist(me.at, f.at) <= q_reach + me.r + f.r)
            .filter_map(|f| {
                let d_ally = allies
                    .iter()
                    .filter(|a| a.hp < PEEL_ALLY_HP && dist(a.at, f.at) <= sk(PEEL_THREAT_R))
                    .map(|a| dist(a.at, f.at))
                    .min_by(f64::total_cmp)?;
                Some((f, d_ally))
            })
            .min_by(|(a, da), (b, db)| a.stun_left.cmp(&b.stun_left).then_with(|| da.total_cmp(db)))
            .map(|(f, _)| f);
        if let Some(d) = peel_threat {
            if !matches!(want, Want::Q(Some(id)) if id == d.id) {
                return Some(Call::PressQ(d.id, "defensive Q peel for low-HP ally"));
            }
            return None;
        }
    }

    // 2. E 实际命中锁人 -> 落地 Q 严格跟进 E 实际撞到的目标（不受队友禁锢或多人混战干扰）
    if me.q_ready {
        if let Some(e_victim) = foes
            .iter()
            .filter(|f| f.e_rooted && dist(me.at, f.at) <= q_reach + me.r + f.r)
            .min_by_key(|f| f.bind_left)
        {
            if e_victim.bind_left <= E_CHAIN_Q_LEFT {
                if !matches!(want, Want::Q(Some(id)) if id == e_victim.id) {
                    return Some(Call::PressQ(e_victim.id, "E->Q lock onto E-rooted target"));
                }
                return None;
            }
        }
    }

    // 3. Q 眩晕结束前预放 R 接控（零重叠链控）
    if me.r_ready {
        if let Some(stunned) = foes
            .iter()
            .filter(|f| f.sunlight && f.stun_left > 0 && dist(me.at, f.at) <= r_reach + me.r + f.r)
            .min_by_key(|f| f.stun_left)
        {
            if stunned.stun_left <= R_PRECAST_MAX {
                if !matches!(want, Want::R(Some(id)) if id == stunned.id) {
                    return Some(Call::PressR(stunned.id, stunned.at, "Q->R precast chain stun"));
                }
                return None;
            }
            if matches!(want, Want::R(_)) && stunned.stun_left >= R_OVERLAP_WAIT {
                let cluster = foes.iter().filter(|g| dist(stunned.at, g.at) <= r_core + g.r).count();
                if cluster < 2 && dist(me.at, stunned.at) <= 25_000.0 + me.r + stunned.r {
                    return Some(Call::DelayR(stunned.id, "delay R slightly to avoid overlapping Q stun"));
                }
            }
        }

        // 4. 远距离多人聚团开团（队友在附近可跟进）
        let team_near = allies.iter().any(|a| dist(me.at, a.at) <= sk(TEAM_FOLLOW_R));
        if team_near {
            if let Some((best, _count)) = foes
                .iter()
                .filter(|f| dist(me.at, f.at) <= r_reach + me.r + f.r)
                .map(|f| (f, foes.iter().filter(|g| dist(f.at, g.at) <= r_core + g.r).count()))
                .filter(|&(_, n)| n >= 2)
                .max_by_key(|&(_, n)| n)
            {
                if !matches!(want, Want::R(_)) {
                    return Some(Call::PressR(best.id, best.at, "R multi-target cluster engage"));
                }
            }
        }
    }

    None
}

// ===================== 运行时：E 实际命中原生效果 + AI 钩子 =====================

struct EHitFx;

impl StableEffectType for EHitFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        if InputTargetKindV1::from_code(input.kind) != Some(InputTargetKindV1::Target) {
            return;
        }
        let target = input.target_id;
        let Some(my_team) = sim.get_entity(caster).filter(|e| e.is_alive()).map(|e| e.team()) else {
            return;
        };
        let tag = e_hit_name(caster);
        // 清掉这位蕾欧娜此前挂在别的敌人身上的旧 E 标记
        let prev: Vec<usize> = (0..sim.entity_count())
            .filter_map(|i| sim.entity_at(i))
            .filter(|u| u.team() != my_team && u.any_buff(|b| b.name() == tag))
            .map(|u| u.id())
            .collect();
        for id in prev {
            sim.entity_remove_buff(id, &tag);
        }
        if sim
            .get_entity(target)
            .is_some_and(|u| u.is_alive() && u.is_champion() && u.team() != my_team)
        {
            sim.add_buff(target, &BuffV1::timed(&tag, E_HIT_TICKS));
        }
    }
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

fn cc_kind_left(e: &StableEntity<'_, '_>, kind: CcKindV1) -> u64 {
    (0..e.cc_count())
        .filter_map(|i| e.cc_at(i))
        .filter(|c| c.kind == kind.code())
        .map(|c| c.tick)
        .max()
        .unwrap_or(0)
}

fn walking_away(base: Option<InputV1>, me: Pt, to: Pt) -> bool {
    base.is_some_and(|b| {
        b.kind == InputKindV1::Move.code() && dist((b.x as f64, b.y as f64), to) > dist(me, to) + AWAY
    })
}

#[derive(Clone, Default)]
pub struct LeonaCombo {
    recalling: bool,
}

impl StablePlayerAi for LeonaCombo {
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
            Some((InputKindV1::Ult, b)) => Want::R(target_of(b)),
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
            let (x, y) = e.pos();
            let team = e.team();
            let my_ehit = e_hit_name(id);
            let m = Me {
                at: (x as f64, y as f64),
                r: e.radius() as f64,
                q_ready: ready(&e, SkillSlotV1::Skill),
                r_ready: ready(&e, SkillSlotV1::Ult),
            };
            let (mut foes, mut allies) = (Vec::new(), Vec::new());
            for i in 0..sim.entity_count() {
                let Some(u) = sim.entity_at(i) else { continue };
                if !u.is_alive() || !u.is_champion() {
                    continue;
                }
                let (ux, uy) = u.pos();
                let (uhp, umax) = u.hp();
                let hp = if umax > 0 { uhp as f64 / umax as f64 } else { 1.0 };
                if u.team() == team {
                    if u.id() != id {
                        allies.push(Ally { at: (ux as f64, uy as f64), hp });
                    }
                    continue;
                }
                if !u.is_targetable() || !sim.is_visible(team, u.id()) {
                    continue;
                }
                let e_rooted = u.any_buff(|b| b.name() == my_ehit);
                let sunlight = u.any_buff(|b| b.name() == MARK);
                foes.push(Foe {
                    id: u.id(),
                    at: (ux as f64, uy as f64),
                    r: u.radius() as f64,
                    hp,
                    e_rooted,
                    sunlight,
                    stun_left: cc_kind_left(&u, CcKindV1::Stun),
                    bind_left: cc_kind_left(&u, CcKindV1::Bind),
                });
            }
            let c = decide(&m, &foes, &allies, want)?;
            if let Call::PressR(_, p, _) = c {
                if walking_away(base, m.at, p) {
                    return None;
                }
            }
            (c, head(&sim, id))
        };

        let (cands, why): (Vec<InputV1>, &'static str) = match call {
            Call::PressQ(t, why) => (vec![InputV1::action(InputKindV1::Skill, InputTargetV1::target(t))], why),
            Call::DelayR(t, why) => (vec![InputV1::action(InputKindV1::Attack, InputTargetV1::target(t))], why),
            Call::PressR(t, p, why) => (
                vec![
                    InputV1::action(InputKindV1::Ult, InputTargetV1::pos(p.0.max(0.0) as u64, p.1.max(0.0) as u64)),
                    InputV1::action(InputKindV1::Ult, InputTargetV1::target(t)),
                ],
                why,
            ),
        };
        let input = cands.into_iter().find(|inp| ctx.is_valid_input(inp))?;
        if let Some(k) = counted("combo") {
            wlog(format!("{line} LEONA COMBO #{k}: {why}"));
        }
        Some(input)
    }
}

pub fn register(module: &mut StableMod) {
    module.add_native_effect(format!("{ID}:e_hit"), EHitFx);
    module.add_player_input_ai(LeonaCombo::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me(q: bool, r: bool) -> Me {
        Me { at: (100_000.0, 100_000.0), r: 3_000.0, q_ready: q, r_ready: r }
    }

    #[test]
    fn e_locks_q_onto_actual_interceptor_ignoring_ally_bind_and_other_casters() {
        let leona_id = 5;
        let other_leona = 9;
        let my_tag = e_hit_name(leona_id);
        let other_tag = e_hit_name(other_leona);
        // 前排 #1 挡下我方蕾欧娜的 E（写入 league_leona_ehit:5），另一名敌人 #2 被队友禁锢（只有 Bind、无 e_hit 标记），
        // #3 带着另一名施法者的标记 -> Q 必须锁定实际拦截者 #1！
        let front_buf = [my_tag.as_str(), MARK];
        let ally_bound_buf = [MARK];
        let other_caster_buf = [other_tag.as_str()];
        let front = Foe {
            id: 1,
            at: (118_000.0, 100_000.0),
            r: 3_000.0,
            hp: 0.9,
            e_rooted: is_e_victim_of(leona_id, &front_buf),
            sunlight: true,
            stun_left: 0,
            bind_left: 12,
        };
        let ally_bound = Foe {
            id: 2,
            at: (116_000.0, 100_000.0),
            r: 3_000.0,
            hp: 0.3,
            e_rooted: is_e_victim_of(leona_id, &ally_bound_buf),
            sunlight: true,
            stun_left: 0,
            bind_left: 10,
        };
        let other_hit = Foe {
            id: 3,
            at: (117_000.0, 100_000.0),
            r: 3_000.0,
            hp: 0.4,
            e_rooted: is_e_victim_of(leona_id, &other_caster_buf),
            sunlight: false,
            stun_left: 0,
            bind_left: 10,
        };
        assert!(front.e_rooted && !ally_bound.e_rooted && !other_hit.e_rooted);
        assert_eq!(
            decide(&me(true, true), &[ally_bound, other_hit, front], &[], Want::Q(Some(2))),
            Some(Call::PressQ(1, "E->Q lock onto E-rooted target"))
        );

        // Q 眩晕刚起手 58 tick -> 先延迟 R 避免控制重叠；剩余 <= 52 tick -> 预放 R 无缝接控
        let q_fresh = Foe { e_rooted: false, bind_left: 0, stun_left: 58, ..front };
        assert_eq!(decide(&me(false, true), &[q_fresh], &[], Want::R(Some(1))), Some(Call::DelayR(1, "delay R slightly to avoid overlapping Q stun")));
        let q_ending = Foe { stun_left: 48, ..q_fresh };
        assert_eq!(decide(&me(false, true), &[q_ending], &[], Want::Other), Some(Call::PressR(1, q_ending.at, "Q->R precast chain stun")));

        // 确认 override 已将 league_leona:e_hit 挂进 E 弹道，且标记长度合法
        assert!(include_str!("../override/league_leona.data_champion").contains("\"effect_ref\": \"league_leona:e_hit\""));
        assert!(e_hit_name(999_999).len() <= BUFF_NAME_CAP);
    }

    #[test]
    fn peels_for_low_hp_ally_before_chasing_e_target() {
        let diver = Foe { id: 2, at: (104_000.0, 100_000.0), r: 3_000.0, hp: 0.8, e_rooted: false, sunlight: false, stun_left: 0, bind_left: 0 };
        let e_target = Foe { id: 1, at: (124_000.0, 100_000.0), r: 3_000.0, hp: 0.7, e_rooted: true, sunlight: true, stun_left: 0, bind_left: 10 };
        let low_ally = Ally { at: (86_000.0, 100_000.0), hp: 0.30 };
        assert_eq!(decide(&me(true, true), &[e_target, diver], &[low_ally], Want::Q(Some(1))), Some(Call::PressQ(2, "defensive Q peel for low-HP ally")));
    }
}
