//! 霞连招逻辑（Codex P1-03）：倒钩（Q 内置 E 收回）前先凑足穿过同一目标的第三根羽毛。
//!
//! 技能一（Q）只放出 2 根羽毛并在 `Delayed(70)` 后自动收回全部羽毛，空地起手只有 2 根、无法对同一目标触发
//! 3 羽禁锢（`league_xayah_feathers:hit`）。
//! 本钩子追踪霞近期落地羽毛的位置（来自强化普攻 `p1..p5`、Q、R），计算有多少根落地羽毛的回收直线会穿过同一名
//! 敌方英雄（距离线段 `霞 -> 羽毛` ≤ 羽毛宽度 + 目标半径）：
//! - **先铺羽**：AI 想在空地（该目标身上对齐旧羽 = 0）直接交 Q，且目标在普攻射程内、不是残血收割时：
//!   若 W（技能二）就绪先开 W 装填被动羽毛与攻速；若已有被动羽毛（`p1..p5`）则先打一发强化普攻把第 1 根羽毛铺到目标身后；
//! - **三羽对齐立刻倒钩**：一旦已有 ≥ 1 根旧羽的回收路径穿过某敌方英雄（加上 Q 的 2 根即 ≥ 3 根穿过同一人），
//!   且 Q 就绪 → 立刻朝该目标按 Q+内置 E，稳定禁锢；
//! - **保留自保与远程消耗**：目标超出普攻射程、残血（≤ 25%）或 W 冷却且无被动羽毛时放行 Q；绝不干涉 R（大招）紧急自保。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{head, wlog, ID};

pub const HERO: &str = "league_xayah";
pub const PRIORITY: i32 = 110;

pub const PASSIVE_FEATHERS: [&str; 5] = [
    "league_xayah_p1",
    "league_xayah_p2",
    "league_xayah_p3",
    "league_xayah_p4",
    "league_xayah_p5",
];
pub const W_ON: &str = "league_xayah_w_on";

pub const AA_RANGE: f64 = 57_500.0;
pub const Q_RANGE: f64 = 75_000.0;
pub const FEATHER_DROP_DIST: f64 = 68_000.0;
pub const FEATHER_WIDTH: f64 = 5_500.0;
pub const FEATHER_LIFE: usize = 360;
pub const LOW_POKE_HP: f64 = 0.25;
pub const AWAY: f64 = 10_000.0;

pub type Pt = (f64, f64);

pub fn dist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feather {
    pub at: Pt,
    pub until: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foe {
    pub id: usize,
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub q_ready: bool,
    pub w_ready: bool,
    pub w_on: bool,
    pub passive_charges: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Q,
    W,
    R,
    Attack(Option<usize>),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    PressW(&'static str),
    AttackFirst(usize, &'static str),
    PressQ(usize, &'static str),
}

/// 羽毛 `f` 飞回 `me` 的直线是否会穿过 `foe`（含羽毛半径 + 英雄半径）。
pub fn feather_hits(me: Pt, f: Pt, foe: &Foe) -> bool {
    let (dx, dy) = (f.0 - me.0, f.1 - me.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0 {
        return false;
    }
    let (ux, uy) = (dx / len, dy / len);
    let (vx, vy) = (foe.at.0 - me.0, foe.at.1 - me.1);
    let along = vx * ux + vy * uy;
    let off = (vx * uy - vy * ux).abs();
    along >= 0.0 && along <= len + foe.r && off <= sk(FEATHER_WIDTH) + foe.r
}

/// 统计有多少根落地羽毛的回收直线穿过 `foe`。
pub fn aligned_feathers(me: Pt, feathers: &[Feather], foe: &Foe) -> usize {
    feathers.iter().filter(|f| feather_hits(me, f.at, foe)).count()
}

/// 估算强化普攻穿过目标后羽毛落点（沿 `me -> target` 延伸到 `FEATHER_DROP_DIST`）。
pub fn drop_spot(me: Pt, target: Pt) -> Pt {
    let d = dist(me, target);
    if d < 1.0 {
        return target;
    }
    let far = sk(FEATHER_DROP_DIST).max(d + 8_000.0);
    (me.0 + (target.0 - me.0) * far / d, me.1 + (target.1 - me.1) * far / d)
}

pub fn decide(me: &Me, foes: &[Foe], feathers: &[Feather], want: Want) -> Option<Call> {
    // 绝不干扰 R 紧急自保
    if matches!(want, Want::R) {
        return None;
    }
    let q_reach = sk(Q_RANGE);

    // 1. 场上已有 >=1 根羽毛穿过某名敌方英雄 -> Q 放出 2 根 + E 收回 = >=3 羽稳定禁锢同一目标！
    if me.q_ready {
        if let Some((id, _)) = foes
            .iter()
            .filter(|f| dist(me.at, f.at) <= q_reach + me.r + f.r)
            .map(|f| (f.id, aligned_feathers(me.at, feathers, f)))
            .filter(|&(_, n)| n >= 1)
            .max_by_key(|&(_, n)| n)
        {
            if !matches!(want, Want::Q) {
                return Some(Call::PressQ(id, "aligned feather ready -> Q+E 3-feather root"));
            }
            return None;
        }
    }

    // 2. AI 想空地直接交 Q（没有任何敌方英雄背后有对齐旧羽）：若射程内有健康敌方英雄且可以 W/强化A 先铺羽，先铺 1 根再 Q+E
    if matches!(want, Want::Q) {
        let in_aa = foes
            .iter()
            .filter(|f| dist(me.at, f.at) <= AA_RANGE + me.r + f.r)
            .min_by(|a, b| dist(me.at, a.at).total_cmp(&dist(me.at, b.at)));
        if let Some(t) = in_aa {
            if t.hp > LOW_POKE_HP && aligned_feathers(me.at, feathers, t) == 0 {
                if me.w_ready && !me.w_on && me.passive_charges == 0 {
                    return Some(Call::PressW("setup W before Q+E to lay 3rd feather"));
                }
                if me.passive_charges > 0 {
                    return Some(Call::AttackFirst(t.id, "lay passive feather before Q+E root"));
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

fn ready(e: &StableEntity<'_, '_>, slot: SkillSlotV1) -> bool {
    e.cooldown(slot).is_some_and(|c| c.unlocked && (c.remaining == 0 || c.charges > 0))
}

fn passive_count(e: &StableEntity<'_, '_>) -> usize {
    (0..e.buff_count())
        .filter_map(|i| e.buff_at(i))
        .filter_map(|b| PASSIVE_FEATHERS.iter().position(|n| b.name() == *n))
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
pub struct XayahCombo {
    recalling: bool,
    feathers: Vec<Feather>,
    last_passive: usize,
    last_q_cd: usize,
    last_r_cd: usize,
    logs: usize,
}

impl StablePlayerAi for XayahCombo {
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
        let tick = ctx.tick();
        self.feathers.retain(|f| f.until > tick);
        let want = match base.and_then(|b| InputKindV1::from_code(b.kind)) {
            Some(InputKindV1::Skill) => Want::Q,
            Some(InputKindV1::Skill2) => Want::W,
            Some(InputKindV1::Ult) => Want::R,
            Some(InputKindV1::Attack) => {
                let t = base.and_then(|b| {
                    (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target)).then_some(b.target.target_id)
                });
                Want::Attack(t)
            }
            _ => Want::Other,
        };

        let player = ctx.player_id();
        let (call, target_pt, my_at, line) = {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            let id = e.id();
            if !e.is_alive() {
                self.feathers.clear();
                self.last_passive = 0;
                return None;
            }
            let (x, y) = e.pos();
            let my_at = (x as f64, y as f64);
            let team = e.team();
            let p_now = passive_count(&e);
            let q_cd_now = e.cooldown(SkillSlotV1::Skill).map_or(0, |c| c.remaining);
            let r_cd_now = e.cooldown(SkillSlotV1::Ult).map_or(0, |c| c.remaining);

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
                });
            }

            // 观察落地羽毛：被动羽毛数减少 1 = 打出了一发留羽普攻；Q/R 刚进入冷却（随后收回全部旧羽）
            if self.last_passive > p_now {
                if let Some(near) = foes.iter().min_by(|a, b| dist(my_at, a.at).total_cmp(&dist(my_at, b.at))) {
                    self.feathers.push(Feather { at: drop_spot(my_at, near.at), until: tick + FEATHER_LIFE });
                }
            }
            if q_cd_now > self.last_q_cd + 30 || r_cd_now > self.last_r_cd + 30 {
                // Q/R 内置 E 会在不久后把旧羽全部收回
                self.feathers.clear();
            }
            self.last_passive = p_now;
            self.last_q_cd = q_cd_now;
            self.last_r_cd = r_cd_now;

            if (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| STOP.iter().any(|k| k.code() == c.kind))) {
                return None;
            }
            let (hp, max) = e.hp();
            let m = Me {
                at: my_at,
                r: e.radius() as f64,
                hp: if max > 0 { hp as f64 / max as f64 } else { 1.0 },
                q_ready: ready(&e, SkillSlotV1::Skill),
                w_ready: ready(&e, SkillSlotV1::Skill2),
                w_on: e.any_buff(|b| b.name() == W_ON),
                passive_charges: p_now,
            };
            let c = decide(&m, &foes, &self.feathers, want)?;
            let tp = match c {
                Call::PressQ(t, _) | Call::AttackFirst(t, _) => foes.iter().find(|f| f.id == t).map(|f| f.at),
                Call::PressW(_) => None,
            };
            if let Some(p) = tp {
                if walking_away(base, my_at, p) {
                    return None;
                }
            }
            (c, tp, my_at, head(&sim, id))
        };

        let (cands, why): (Vec<InputV1>, &'static str) = match call {
            Call::PressW(why) => (vec![InputV1::action(InputKindV1::Skill2, InputTargetV1::NONE)], why),
            Call::AttackFirst(t, why) => (vec![InputV1::action(InputKindV1::Attack, InputTargetV1::target(t))], why),
            Call::PressQ(t, why) => {
                let mut v = vec![InputV1::action(InputKindV1::Skill, InputTargetV1::target(t))];
                if let Some(p) = target_pt {
                    v.push(InputV1::action(InputKindV1::Skill, InputTargetV1::dir((p.0 - my_at.0) as i64, (p.1 - my_at.1) as i64)));
                    v.push(InputV1::action(InputKindV1::Skill, InputTargetV1::pos(p.0.max(0.0) as u64, p.1.max(0.0) as u64)));
                }
                (v, why)
            }
        };
        let input = cands.into_iter().find(|inp| ctx.is_valid_input(inp))?;
        self.logs += 1;
        if self.logs <= 40 || self.logs % 100 == 0 {
            wlog(format!("{line} XAYAH COMBO #{}: {why}", self.logs));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me() -> Me {
        Me { at: (100_000.0, 100_000.0), r: 3_000.0, hp: 0.9, q_ready: true, w_ready: true, w_on: false, passive_charges: 0 }
    }

    fn foe(id: usize, x: f64, y: f64, hp: f64) -> Foe {
        Foe { id, at: (x, y), r: 3_000.0, hp }
    }

    #[test]
    fn clean_ground_sets_up_w_and_passive_aa_before_qe() {
        let f = foe(1, 145_000.0, 100_000.0, 0.8);
        // Zero feathers + W ready -> press W first
        assert_eq!(decide(&me(), &[f], &[], Want::Q), Some(Call::PressW("setup W before Q+E to lay 3rd feather")));
        // Passive feather charged + 0 aligned -> AA first to drop 1 feather behind target
        let mut m2 = me();
        m2.w_ready = false;
        m2.w_on = true;
        m2.passive_charges = 3;
        assert_eq!(
            decide(&m2, &[f], &[], Want::Q),
            Some(Call::AttackFirst(1, "lay passive feather before Q+E root"))
        );
    }

    #[test]
    fn aligned_old_feather_triggers_qe_while_off_axis_does_not() {
        let f = foe(1, 145_000.0, 100_000.0, 0.8);
        // Off-axis feather (y = 140_000) does NOT pass through target on y = 100_000
        let off = [Feather { at: (165_000.0, 140_000.0), until: 500 }];
        assert_eq!(aligned_feathers(me().at, &off, &f), 0);
        // Aligned feather behind target passes right through them
        let aligned = [Feather { at: (170_000.0, 100_000.0), until: 500 }];
        assert_eq!(aligned_feathers(me().at, &aligned, &f), 1);
        assert_eq!(
            decide(&me(), &[f], &aligned, Want::Attack(Some(1))),
            Some(Call::PressQ(1, "aligned feather ready -> Q+E 3-feather root"))
        );
        // Never override emergency R self-peel
        assert_eq!(decide(&me(), &[f], &aligned, Want::R), None);
    }
}
