//! 佐伊连招逻辑（Codex P1-02 + PR #903 审查修复）：让飞星（Q / R 飞星）吃到催眠气泡（E）的睡眠双倍伤害。
//!
//! - **睡眠期禁止普攻提前打醒**：敌方英雄处于 `league_zoe_e_zz` 睡眠状态，且佐伊的 Q/R 就绪（或刚扔出飞星/Q 很快好）时，
//!   拦截 AI 对该睡眠目标的普攻（避免强化普攻 `p_on` 小伤害把人打醒浪费睡眠真伤），改放 Q/R、或转打别的非睡眠目标、
//!   或短暂停手等飞星落地。若目标残血一发普攻即可击杀、或睡眠快结束（≤ 15 tick）、或队友已打醒，则立即恢复正常输出。
//! - **困倦期阻止基础 AI 过早交 Q，按弹道耗时精准出 Q / 隔兵用 R 飞星**：
//!   飞星总飞行时间约 `21 + d / 4000` tick。目标处于困倦（`league_zoe_e_mark`）且剩余困倦 > 飞行耗时 + 8 tick 时：
//!   若基础 AI 试图提前朝该目标交 Q（非残血斩杀），主动返回有效替代指令（转打别的未睡眠目标或原地等待）挡住提前 Q；
//!   待剩余困倦 ≤ 飞行耗时 + 8 tick 或已入睡时，有小兵挡路且 R 安全可用则用 R 飞星，否则立刻出 Q 稳吃睡眠加伤。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{head, wlog, zo, ID};

/// 排在 `ShardPick` (110) 之后，爆发期优先把飞星砸进睡眠再捡碎片。
pub const PRIORITY: i32 = 115;
pub const Q_RANGE: f64 = 80_000.0;
pub const R_RANGE: f64 = 110_000.0;
pub const AA_RANGE: f64 = 55_000.0;
pub const Q_OUT_TICKS: usize = 21;
pub const Q_SPEED: f64 = 4_000.0;
pub const Q_WIDTH: f64 = 6_000.0;
pub const Q_SOON_CD: usize = 45;
pub const SLEEP_EXPIRING: usize = 15;
pub const R_MIN_HP: f64 = 0.35;
pub const TOWER_REACH: f64 = 75_000.0;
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
    pub hp: usize,
    pub shield: usize,
    pub champion: bool,
    /// `league_zoe_e_mark` 剩余 tick（困倦中）。
    pub drowsy: usize,
    /// `league_zoe_e_zz` 剩余 tick（已入睡）。
    pub asleep: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Me {
    pub at: Pt,
    pub r: f64,
    pub hp: f64,
    pub aa_dmg: usize,
    pub q_ready: bool,
    pub q_cd: usize,
    pub q_just_cast: bool,
    pub r_ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Attack(Option<usize>),
    Q(Option<usize>),
    R(Option<usize>),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Call {
    PressQ(usize, &'static str),
    PressR(usize, &'static str),
    AttackOther(usize, &'static str),
    HoldForSleep(Pt, &'static str),
}

/// 估算 Q 飞星从按下到击中距离 `d` 目标所需 tick。
pub fn q_flight_ticks(d: f64) -> usize {
    let speed = sk(Q_SPEED).max(1.0);
    Q_OUT_TICKS + (d / speed).ceil() as usize
}

/// 从 `me` 到 `target` 的线段上是否有敌方非英雄单位（小兵/野怪）会挡住直线飞星。
pub fn minion_blocks(me: Pt, target: &Foe, foes: &[Foe]) -> bool {
    let d = dist(me, target.at);
    if d < 1.0 {
        return false;
    }
    let (ux, uy) = ((target.at.0 - me.0) / d, (target.at.1 - me.1) / d);
    let w = sk(Q_WIDTH);
    foes.iter().any(|u| {
        if u.champion || u.id == target.id {
            return false;
        }
        let (vx, vy) = (u.at.0 - me.0, u.at.1 - me.1);
        let along = vx * ux + vy * uy;
        let off = (vx * uy - vy * ux).abs();
        along > 0.0 && along < d && off <= w + u.r
    })
}

pub fn decide(me: &Me, foes: &[Foe], towers: &[Pt], want: Want) -> Option<Call> {
    let q_reach = sk(Q_RANGE);
    let r_reach = sk(R_RANGE);

    // 找到睡眠或即将入睡的敌方英雄（优先已入睡，其次困倦剩余最少的）
    let sleeper = foes
        .iter()
        .filter(|f| f.champion && (f.asleep > 0 || f.drowsy > 0))
        .min_by_key(|f| (if f.asleep > 0 { 0 } else { 1 }, f.drowsy, f.hp + f.shield));

    if let Some(t) = sleeper {
        let d = dist(me.at, t.at);
        let flight = q_flight_ticks(d);
        let ready_to_land_in_sleep = t.asleep > SLEEP_EXPIRING || (t.drowsy > 0 && t.drowsy <= flight + 8);
        let blocked = minion_blocks(me.at, t, foes);

        if ready_to_land_in_sleep {
            let safe_r = me.hp >= R_MIN_HP && !towers.iter().any(|&tw| dist(tw, me.at) <= TOWER_REACH);
            if blocked && me.r_ready && safe_r && d <= r_reach + me.r + t.r {
                if !matches!(want, Want::R(Some(id)) if id == t.id) {
                    return Some(Call::PressR(t.id, "E sleep blocked by minion -> R star wake-up"));
                }
                return None;
            }
            if me.q_ready && d <= q_reach + me.r + t.r {
                if !matches!(want, Want::Q(Some(id)) if id == t.id) {
                    return Some(Call::PressQ(t.id, "E sleep/drowsy -> timed Q wake-up"));
                }
                return None;
            }
            if t.asleep > SLEEP_EXPIRING && me.r_ready && safe_r && d <= r_reach + me.r + t.r && !me.q_just_cast {
                if !matches!(want, Want::R(Some(id)) if id == t.id) {
                    return Some(Call::PressR(t.id, "E sleep (Q on CD) -> R star wake-up"));
                }
                return None;
            }
        } else if t.drowsy > flight + 8 {
            // 目标尚在困倦早期，此时交 Q 会在入睡前打中吃不到睡眠加伤 -> 挡住基础 AI 提前按 Q（残血紧急斩杀除外）
            if let Want::Q(q_tid) = want {
                let targets_sleeper = q_tid.is_none() || q_tid == Some(t.id);
                let urgent_execute = t.hp + t.shield <= me.aa_dmg.saturating_mul(2);
                if targets_sleeper && !urgent_execute {
                    if let Some(other) = foes
                        .iter()
                        .filter(|f| f.id != t.id && f.asleep == 0 && dist(me.at, f.at) <= AA_RANGE + me.r + f.r)
                        .min_by_key(|f| (!f.champion, f.hp + f.shield))
                    {
                        return Some(Call::AttackOther(other.id, "hold premature Q during early drowsy -> AA other"));
                    }
                    return Some(Call::HoldForSleep(me.at, "hold premature Q until drowsy nears sleep"));
                }
            }
        }
    }

    // 禁止用普攻提前打醒睡眠英雄（除非一发就能打死、睡眠快结束、或没有任何高伤飞星即将到来）
    if let Want::Attack(Some(aid)) = want {
        if let Some(t) = foes.iter().find(|f| f.id == aid && f.champion && f.asleep > SLEEP_EXPIRING) {
            let big_hit_coming = me.q_ready || me.r_ready || me.q_just_cast || me.q_cd <= Q_SOON_CD;
            let aa_kills = t.hp + t.shield <= me.aa_dmg;
            if big_hit_coming && !aa_kills {
                if let Some(other) = foes
                    .iter()
                    .filter(|f| f.id != t.id && f.asleep == 0 && dist(me.at, f.at) <= AA_RANGE + me.r + f.r)
                    .min_by_key(|f| (!f.champion, f.hp + f.shield))
                {
                    return Some(Call::AttackOther(other.id, "avoid waking sleeper with AA -> hit other target"));
                }
                return Some(Call::HoldForSleep(me.at, "hold AA so Q/R star gets E sleep wake-up"));
            }
        }
    }

    None
}

/// 将决策转换为最终合法 `InputV1`，确保挡住提前 Q / 普攻时实际输出替换指令。
pub fn resolve_output(call: Call, mut is_valid: impl FnMut(&InputV1) -> bool) -> Option<(InputV1, &'static str)> {
    let (input, why) = match call {
        Call::PressQ(t, why) => (InputV1::action(InputKindV1::Skill, InputTargetV1::target(t)), why),
        Call::PressR(t, why) => (InputV1::action(InputKindV1::Ult, InputTargetV1::target(t)), why),
        Call::AttackOther(t, why) => (InputV1::action(InputKindV1::Attack, InputTargetV1::target(t)), why),
        Call::HoldForSleep((x, y), why) => (InputV1::move_to(x.max(0.0) as u64, y.max(0.0) as u64), why),
    };
    is_valid(&input).then_some((input, why))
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

fn buff_left(e: &StableEntity<'_, '_>, name: &str) -> usize {
    (0..e.buff_count())
        .filter_map(|i| e.buff_at(i))
        .filter(|b| b.name() == name)
        .map(|b| b.duration_tick)
        .max()
        .unwrap_or(0)
}

fn walking_away(base: Option<InputV1>, me: Pt, to: Pt) -> bool {
    base.is_some_and(|b| {
        b.kind == InputKindV1::Move.code() && dist((b.x as f64, b.y as f64), to) > dist(me, to) + AWAY
    })
}

#[derive(Clone, Default)]
pub struct ZoeCombo {
    recalling: bool,
    logs: usize,
}

impl StablePlayerAi for ZoeCombo {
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
            Some((InputKindV1::Attack, b)) => Want::Attack(target_of(b)),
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
            let (hp, max) = e.hp();
            let (x, y) = e.pos();
            let team = e.team();
            let st = e.stat();
            let q_slot = e.cooldown(SkillSlotV1::Skill);
            let q_ready = q_slot.is_some_and(|c| c.unlocked && (c.remaining == 0 || c.charges > 0));
            let q_cd = q_slot.map_or(usize::MAX, |c| if c.unlocked { c.remaining } else { usize::MAX });
            let q_just_cast = q_slot.is_some_and(|c| c.remaining > 0 && c.cooltime.saturating_sub(c.remaining) <= 50);
            let r_ready = e.cooldown(SkillSlotV1::Ult).is_some_and(|c| c.unlocked && (c.remaining == 0 || c.charges > 0));
            let p_on = buff_left(&e, &zo("p_on")) > 0;
            let aa_dmg = st.attack + if p_on { 40 + st.magic_power * 50 / 100 } else { 0 };
            let m = Me {
                at: (x as f64, y as f64),
                r: e.radius() as f64,
                hp: if max > 0 { hp as f64 / max as f64 } else { 1.0 },
                aa_dmg,
                q_ready,
                q_cd,
                q_just_cast,
                r_ready,
            };
            let mark = zo("e_mark");
            let zz = zo("e_zz");
            let (mut foes, mut towers) = (Vec::new(), Vec::new());
            for i in 0..sim.entity_count() {
                let Some(u) = sim.entity_at(i) else { continue };
                if !u.is_alive() || u.team() == team {
                    continue;
                }
                let (ux, uy) = u.pos();
                let pt = (ux as f64, uy as f64);
                if u.is_tower() {
                    towers.push(pt);
                } else if u.is_targetable() && sim.is_visible(team, u.id()) {
                    let (uhp, _) = u.hp();
                    foes.push(Foe {
                        id: u.id(),
                        at: pt,
                        r: u.radius() as f64,
                        hp: uhp,
                        shield: u.shield(),
                        champion: u.is_champion(),
                        drowsy: buff_left(&u, &mark),
                        asleep: buff_left(&u, &zz),
                    });
                }
            }
            let c = decide(&m, &foes, &towers, want)?;
            if let Call::PressQ(t, _) | Call::PressR(t, _) = c {
                // ShardPick (110) 往身后捡碎片发出的 Move 不算基础 AI 撤退，不应打断睡眠爆发 Q/R
                let picking_shard = base.is_some_and(|b| {
                    b.kind == InputKindV1::Move.code()
                        && game_places::pickup::spots_on(&e, super::SHARD_TAG).contains(&(b.x, b.y))
                });
                if !picking_shard && foes.iter().find(|f| f.id == t).is_some_and(|f| walking_away(base, m.at, f.at)) {
                    return None;
                }
            }
            (c, head(&sim, id))
        };
        let (input, why) = resolve_output(call, |inp| ctx.is_valid_input(inp))?;
        self.logs += 1;
        if self.logs <= 40 || self.logs % 100 == 0 {
            wlog(format!("{line} ZOE COMBO #{}: {why}", self.logs));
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
            aa_dmg: 120,
            q_ready: true,
            q_cd: 0,
            q_just_cast: false,
            r_ready: true,
        }
    }

    fn champ(id: usize, x: f64, drowsy: usize, asleep: usize, hp: usize) -> Foe {
        Foe { id, at: (x, 100_000.0), r: 3_000.0, hp, shield: 0, champion: true, drowsy, asleep }
    }

    fn minion(id: usize, x: f64) -> Foe {
        Foe { id, at: (x, 100_000.0), r: 3_000.0, hp: 400, shield: 0, champion: false, drowsy: 0, asleep: 0 }
    }

    #[test]
    fn blocks_premature_base_q_during_early_drowsy_and_fires_on_sleep_window() {
        let early_drowsy = [champ(1, 160_000.0, 75, 0, 900)];
        // 1. 同一早期困倦状态（剩余 75 > 飞行 36 + 8），传入基础 Q -> 必须主动拦截并输出有效替换指令！
        let hold = decide(&me(), &early_drowsy, &[], Want::Q(Some(1))).expect("must block premature Q");
        assert!(matches!(hold, Call::HoldForSleep(..)));
        let (inp, _) = resolve_output(hold, |_| true).unwrap();
        assert_eq!(inp.kind, InputKindV1::Move.code());
        assert_ne!(inp.kind, InputKindV1::Skill.code());

        // 2. 传入无指令 -> 等待（不主动按 Q）
        assert_eq!(decide(&me(), &early_drowsy, &[], Want::Other), None);

        // 3. 传入普通普攻（仍在困倦未入睡）-> 不误拦（困倦不会被打醒）
        assert_eq!(decide(&me(), &early_drowsy, &[], Want::Attack(Some(1))), None);

        // 4. 困倦剩余 38 tick（<= 36 + 8）-> 精准按 Q 让折返落在睡眠内
        let fire = decide(&me(), &[champ(1, 160_000.0, 38, 0, 900)], &[], Want::Other).expect("timed Q");
        assert_eq!(fire, Call::PressQ(1, "E sleep/drowsy -> timed Q wake-up"));
        let (q_inp, _) = resolve_output(fire, |_| true).unwrap();
        assert_eq!(q_inp.kind, InputKindV1::Skill.code());

        // 5. 兵线挡直线 Q -> 改用 R 飞星砸醒
        let foes = [champ(1, 160_000.0, 0, 100, 900), minion(2, 130_000.0)];
        assert_eq!(
            decide(&me(), &foes, &[], Want::Other),
            Some(Call::PressR(1, "E sleep blocked by minion -> R star wake-up"))
        );
    }

    #[test]
    fn aa_is_held_while_star_in_flight_unless_lethal_or_woken() {
        let mut m = me();
        m.q_ready = false;
        m.r_ready = false;
        m.q_just_cast = true;
        m.q_cd = 320;
        let sleeper = champ(1, 140_000.0, 0, 90, 800);
        // Do not wake sleeper with AA while star is flying
        assert!(matches!(decide(&m, &[sleeper], &[], Want::Attack(Some(1))), Some(Call::HoldForSleep(..))));
        // If ally woke them (asleep == 0), resume normal AA immediately
        let awake = champ(1, 140_000.0, 0, 0, 800);
        assert_eq!(decide(&m, &[awake], &[], Want::Attack(Some(1))), None);
        // If target is lethal to 1 AA, allow finish
        let low = champ(1, 140_000.0, 0, 90, 90);
        assert_eq!(decide(&m, &[low], &[], Want::Attack(Some(1))), None);
    }
}
