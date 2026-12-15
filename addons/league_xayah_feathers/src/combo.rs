//! 霞连招逻辑（Codex P1-03 + PR #903 审查修复）：倒钩（Q 内置 E 收回）前先凑足穿过同一目标的第三根羽毛。
//!
//! - **真实落羽坐标记录（`league_xayah_feathers:drop` / `:recall`）**：
//!   副本在被动强化普攻 `league_xayah_a_pierce` 的 `end_effects` 挂载原生效果 `drop`，将**实际落羽坐标**
//!   写成定时标记 `league_xayah_fd:<x>:<y>`（360 tick，与主包 18×20 tick 地面羽毛寿命一致）挂在霞身上；
//!   并在 Q / R 触发收回（`league_xayah_rc`）时通过 `recall` 清空已收回旧羽。
//!   这样被动层数自然过期不会误记羽毛，强化 A 打侧面小兵也按小兵方向记录，绝不凭空对齐正前方英雄。
//! - **先铺羽 & 纠正 Q 方向**：
//!   1. 一旦场上已有 ≥ 1 根真实落地旧羽的回收直线穿过某敌方英雄，且 Q 就绪：
//!      即便基础 AI 已打算按 Q，若原 Q 方向偏离该对齐目标，也会纠正为朝向该目标放 Q（加上 Q 的 2 羽 = ≥ 3 羽必禁锢）；
//!   2. 若场上尚无对齐旧羽且射程内有健康敌方英雄，AI 想空地交 Q 时先开 W 或打一发强化 A 铺羽；
//!   3. 绝不干涉 R（大招）紧急自保。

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
pub const FEATHER_MARK_PREFIX: &str = "league_xayah_fd:";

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

pub fn feather_mark(x: u64, y: u64) -> String {
    format!("{FEATHER_MARK_PREFIX}{x}:{y}")
}

pub fn parse_feather_mark(name: &str) -> Option<Pt> {
    let (xs, ys) = name.strip_prefix(FEATHER_MARK_PREFIX)?.split_once(':')?;
    let x: f64 = xs.parse().ok()?;
    let y: f64 = ys.parse().ok()?;
    Some((x, y))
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Want {
    /// 基础 AI 准备放 Q，附带其实际瞄准落点/方向终点（用于核对是否已对齐目标）。
    Q(Option<Pt>),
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

/// 估算弹道沿 `me -> target` 延伸后的羽毛落点（仅在原生回调拿到 Target/Dir 而非精确 Pos 时兜底）。
pub fn drop_spot(me: Pt, target: Pt) -> Pt {
    let d = dist(me, target);
    if d < 1.0 {
        return target;
    }
    let far = sk(FEATHER_DROP_DIST).max(d + 8_000.0);
    (me.0 + (target.0 - me.0) * far / d, me.1 + (target.1 - me.1) * far / d)
}

/// 检查基础 Q 瞄准方向 `aim_pt` 是否足以让 Q 的两根羽毛穿过 `target`。
pub fn q_aim_aligned(me: Pt, aim_pt: Option<Pt>, target: &Foe) -> bool {
    let Some(p) = aim_pt else { return false };
    let far = drop_spot(me, p);
    feather_hits(me, far, target)
}

pub fn decide(me: &Me, foes: &[Foe], feathers: &[Feather], want: Want) -> Option<Call> {
    // 绝不干扰 R 紧急自保
    if matches!(want, Want::R) {
        return None;
    }
    let q_reach = sk(Q_RANGE);

    // 1. 场上已有 >=1 根真实落地羽毛穿过某名敌方英雄 -> Q 放出 2 根 + E 收回 = >=3 羽稳定禁锢同一目标！
    if me.q_ready {
        if let Some((best, _)) = foes
            .iter()
            .filter(|f| dist(me.at, f.at) <= q_reach + me.r + f.r)
            .map(|f| (f, aligned_feathers(me.at, feathers, f)))
            .filter(|&(_, n)| n >= 1)
            .max_by_key(|&(_, n)| n)
        {
            match want {
                Want::Q(aim) if q_aim_aligned(me.at, aim, best) => return None,
                Want::Q(_) => return Some(Call::PressQ(best.id, "re-aim Q squarely onto aligned-feather target")),
                _ => return Some(Call::PressQ(best.id, "aligned feather ready -> Q+E 3-feather root")),
            }
        }
    }

    // 2. AI 想空地直接交 Q（没有任何敌方英雄背后有对齐旧羽）：若射程内有健康敌方英雄且可以 W/强化A 先铺羽，先铺 1 根再 Q+E
    if matches!(want, Want::Q(_)) {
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

// ===================== 运行时：原生落羽记录 + 收回清空 + AI 钩子 =====================

struct DropFx;
impl StableEffectType for DropFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        let Some(me_pos) = sim.get_entity(caster).filter(|e| e.is_alive()).map(|e| e.pos()) else {
            return;
        };
        let me_pt = (me_pos.0 as f64, me_pos.1 as f64);
        let landed = match InputTargetKindV1::from_code(input.kind) {
            Some(InputTargetKindV1::Pos) => Some((input.x as f64, input.y as f64)),
            Some(InputTargetKindV1::Target) => sim.get_entity(input.target_id).map(|t| {
                let p = t.pos();
                drop_spot(me_pt, (p.0 as f64, p.1 as f64))
            }),
            Some(InputTargetKindV1::Dir) => Some(drop_spot(me_pt, (me_pt.0 + input.dir_x as f64, me_pt.1 + input.dir_y as f64))),
            _ => None,
        };
        let Some((x, y)) = landed else { return };
        let mark = feather_mark(x.max(0.0).round() as u64, y.max(0.0).round() as u64);
        sim.add_buff(caster, &BuffV1::timed(&mark, FEATHER_LIFE));
    }
}

struct RecallFx;
impl StableEffectType for RecallFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, _: InputTargetV1) {
        let old: Vec<String> = sim
            .get_entity(caster)
            .map_or_else(Vec::new, |e| {
                (0..e.buff_count())
                    .filter_map(|i| e.buff_at(i))
                    .map(|b| b.name().to_string())
                    .filter(|n| n.starts_with(FEATHER_MARK_PREFIX))
                    .collect()
            });
        for name in old {
            sim.entity_remove_buff(caster, &name);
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

fn read_feathers(e: &StableEntity<'_, '_>, tick: usize) -> Vec<Feather> {
    (0..e.buff_count())
        .filter_map(|i| e.buff_at(i))
        .filter_map(|b| {
            let at = parse_feather_mark(b.name())?;
            Some(Feather { at, until: tick + b.duration_tick })
        })
        .collect()
}

#[derive(Clone, Default)]
pub struct XayahCombo {
    recalling: bool,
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
        let player = ctx.player_id();
        let (call, target_pt, my_at, line) = {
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
            let feathers = read_feathers(&e, tick);

            let want = match base.and_then(|b| InputKindV1::from_code(b.kind).map(|k| (k, b))) {
                Some((InputKindV1::Skill, b)) => {
                    let aim = match InputTargetKindV1::from_code(b.target.kind) {
                        Some(InputTargetKindV1::Target) => sim.get_entity(b.target.target_id).map(|t| {
                            let p = t.pos();
                            (p.0 as f64, p.1 as f64)
                        }),
                        Some(InputTargetKindV1::Pos) => Some((b.target.x as f64, b.target.y as f64)),
                        Some(InputTargetKindV1::Dir) => Some((my_at.0 + b.target.dir_x as f64, my_at.1 + b.target.dir_y as f64)),
                        _ => None,
                    };
                    Want::Q(aim)
                }
                Some((InputKindV1::Skill2, _)) => Want::W,
                Some((InputKindV1::Ult, _)) => Want::R,
                Some((InputKindV1::Attack, b)) => {
                    let t = (InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target))
                        .then_some(b.target.target_id);
                    Want::Attack(t)
                }
                _ => Want::Other,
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
                });
            }
            let (hp, max) = e.hp();
            let m = Me {
                at: my_at,
                r: e.radius() as f64,
                hp: if max > 0 { hp as f64 / max as f64 } else { 1.0 },
                q_ready: ready(&e, SkillSlotV1::Skill),
                w_ready: ready(&e, SkillSlotV1::Skill2),
                w_on: e.any_buff(|b| b.name() == W_ON),
                passive_charges: passive_count(&e),
            };
            let c = decide(&m, &foes, &feathers, want)?;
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
                let mut v = Vec::new();
                if let Some(p) = target_pt {
                    v.push(InputV1::action(
                        InputKindV1::Skill,
                        InputTargetV1::dir((p.0 - my_at.0) as i64, (p.1 - my_at.1) as i64),
                    ));
                    v.push(InputV1::action(
                        InputKindV1::Skill,
                        InputTargetV1::pos(p.0.max(0.0) as u64, p.1.max(0.0) as u64),
                    ));
                }
                v.push(InputV1::action(InputKindV1::Skill, InputTargetV1::target(t)));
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

pub fn register(module: &mut StableMod) {
    module.add_native_effect(format!("{ID}:drop"), DropFx);
    module.add_native_effect(format!("{ID}:recall"), RecallFx);
    module.add_player_input_ai(XayahCombo::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me(q: bool, w: bool, passive: usize) -> Me {
        Me { at: (100_000.0, 100_000.0), r: 3_000.0, hp: 0.9, q_ready: q, w_ready: w, w_on: false, passive_charges: passive }
    }

    #[test]
    fn feather_to_right_minion_does_not_fabricate_alignment_on_front_champion_and_misaligned_q_is_corrected() {
        let m = me(true, true, 1);
        // 最近敌方英雄 #1 在正上方（100k, 140k），而强化普攻打的是右侧小兵（150k, 100k）-> 落羽落在右侧 (168k, 100k)
        let front_champ = Foe { id: 1, at: (100_000.0, 140_000.0), r: 3_000.0, hp: 0.9 };
        let right_minion_drop = drop_spot(m.at, (150_000.0, 100_000.0));
        let mark = feather_mark(right_minion_drop.0 as u64, right_minion_drop.1 as u64);
        assert!(mark.len() <= BUFF_NAME_CAP);
        let parsed = Feather { at: parse_feather_mark(&mark).unwrap(), until: 360 };

        // 正前方英雄 #1 没有对齐羽毛（右侧羽毛不穿过正前方），因此 AI 想交 Q 时会先铺羽而不是误以为已有 1 羽
        assert_eq!(aligned_feathers(m.at, &[parsed], &front_champ), 0);
        assert_eq!(
            decide(&m, &[front_champ], &[parsed], Want::Q(Some(front_champ.at))),
            Some(Call::AttackFirst(1, "lay passive feather before Q+E root"))
        );

        // 当真实羽毛确实落在正前方英雄 #1 身后 (100k, 170k) 时：
        let aligned = Feather { at: (100_000.0, 170_000.0), until: 360 };
        // 基础 AI 的 Q 偏到了右侧 (150k, 100k) -> 必须纠正 Q 方向朝向 #1！
        assert_eq!(
            decide(&m, &[front_champ], &[aligned], Want::Q(Some((150_000.0, 100_000.0)))),
            Some(Call::PressQ(1, "re-aim Q squarely onto aligned-feather target"))
        );
        // 基础 AI 的 Q 本身就对准 #1 -> 直接放行
        assert_eq!(decide(&m, &[front_champ], &[aligned], Want::Q(Some(front_champ.at))), None);
        // 绝不打断 R 紧急自保
        assert_eq!(decide(&m, &[front_champ], &[aligned], Want::R), None);
        // 验证 override 已注入 drop & recall 原生效果
        let copy = include_str!("../override/league_xayah.data_champion");
        assert!(copy.contains("\"effect_ref\": \"league_xayah_feathers:drop\""));
        assert!(copy.contains("\"effect_ref\": \"league_xayah_feathers:recall\""));
    }
}
