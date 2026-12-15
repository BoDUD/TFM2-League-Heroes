//! 锤石连招逻辑（Codex P2-16）：协调 Q 钩子、R 幽冥监牢立墙与 E 厄运钟摆推拉方向。
//!
//! - 主包数据：`league_thresh_q_hooked` 在时 E 为**拉回**，不在时 E 为**推开**；R 在脚下立五面墙。
//! - **抓人连招 `Q -> R -> E 拉撞墙`**：
//!   - Q 钩中敌方英雄（`q_hooked`）且目标已被拉到 `30_000` 内：若 R 就绪且有队友跟进（或身边 ≥ 2 名敌人），
//!     先立 **R 墙**，再等 Q 眩晕快结束（≤ 20 tick）接 **E 拉回**，把目标拉撞墙吃满减速与伤害；
//!   - R 冷却时，同样等 Q 眩晕快结束再接 E 错开控制；
//! - **反打保后排**：
//!   - 无 `q_hooked` 时，若敌方刺客贴在残血队友（< 50% 血）身边且在 E 范围内 → 立刻按 **E 推开**刺客；
//!   - 若 `q_hooked` 在、目标正贴着残血队友且 E 会把刺客拉得离残血队友更近 → 拦截把刺客往队友身上拉的 E。

use game_places::skill_scale::sk;
use mod_api_stable::*;

use super::{counted, head, wlog, ID};

pub const HERO: &str = "league_thresh";
pub const PRIORITY: i32 = 110;
pub const Q_HOOKED: &str = "league_thresh_q_hooked";

pub const E_RANGE: f64 = 30_000.0;
pub const R_RANGE: f64 = 30_000.0;
pub const PEEL_ALLY_HP: f64 = 0.50;
pub const PEEL_THREAT_R: f64 = 30_000.0;
pub const FOLLOW_ALLY_R: f64 = 65_000.0;
pub const Q_CHAIN_E_LEFT: u64 = 20;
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
    pub stun_left: u64,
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
    pub e_ready: bool,
    pub r_ready: bool,
    pub q_hooked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    E,
    R,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    PressR(usize, &'static str),
    PressE(usize, &'static str),
    VetoPullOntoAlly(usize, &'static str),
}

pub fn decide(me: &Me, foes: &[Foe], allies: &[Ally], want: Want) -> Option<Call> {
    let e_reach = sk(E_RANGE);
    let r_reach = sk(R_RANGE);

    // 1. 保后排：无 q_hooked（E 为推开）且敌方贴近残血队友 -> 立刻 E 推走刺客
    if !me.q_hooked && me.e_ready {
        if let Some(diver) = foes
            .iter()
            .filter(|f| dist(me.at, f.at) <= e_reach + me.r + f.r)
            .find(|f| allies.iter().any(|a| a.hp < PEEL_ALLY_HP && dist(a.at, f.at) <= sk(PEEL_THREAT_R)))
        {
            if !matches!(want, Want::E) {
                return Some(Call::PressE(diver.id, "peel: E push assassin away from low-HP ally"));
            }
            return None;
        }
    }

    // 2. 抓人连招（q_hooked 生效）：防误拉刺客到残血队友脸上；有 R 先立墙再 E 拉撞墙
    if me.q_hooked {
        let near_foes: Vec<&Foe> = foes
            .iter()
            .filter(|f| dist(me.at, f.at) <= e_reach + me.r + f.r)
            .collect();
        if let Some(&hooked) = near_foes.iter().min_by_key(|f| (f.stun_left == 0, f.stun_left)) {
            // 若残血队友就在锤石身旁（拉人会把敌人拖到队友脸上），绝不往队友脸上拉
            let pulls_into_hurt_ally = allies.iter().any(|a| {
                a.hp < PEEL_ALLY_HP && dist(a.at, me.at) < dist(a.at, hooked.at) && dist(a.at, me.at) <= sk(PEEL_THREAT_R)
            });
            if pulls_into_hurt_ally {
                if matches!(want, Want::E) {
                    return Some(Call::VetoPullOntoAlly(hooked.id, "avoid pulling assassin onto low-HP ally"));
                }
                return None;
            }

            // 抓到人且有队友跟进（或身边 >=2 敌人）：先 R 立墙，再 E 拉撞墙
            let team_near = allies.iter().any(|a| dist(me.at, a.at) <= sk(FOLLOW_ALLY_R));
            if me.r_ready && (near_foes.len() >= 2 || team_near) && dist(me.at, hooked.at) <= r_reach + me.r + hooked.r {
                if !matches!(want, Want::R) {
                    return Some(Call::PressR(hooked.id, "Q hooked -> erect R Box walls before E flay"));
                }
                return None;
            }

            // Q 眩晕快结束时接 E 拉回（避免重叠控制）
            if me.e_ready && hooked.stun_left <= Q_CHAIN_E_LEFT {
                if !matches!(want, Want::E) {
                    return Some(Call::PressE(hooked.id, "Q hooked -> E flay pull into wall / chain CC"));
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

fn stun_left(e: &StableEntity<'_, '_>) -> u64 {
    (0..e.cc_count())
        .filter_map(|i| e.cc_at(i))
        .filter(|c| c.kind == CcKindV1::Stun.code())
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
pub struct ThreshCombo {
    recalling: bool,
}

impl StablePlayerAi for ThreshCombo {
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
        let want = match base.and_then(|b| InputKindV1::from_code(b.kind)) {
            Some(InputKindV1::Skill2) => Want::E,
            Some(InputKindV1::Ult) => Want::R,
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
            let m = Me {
                at: (x as f64, y as f64),
                r: e.radius() as f64,
                e_ready: ready(&e, SkillSlotV1::Skill2),
                r_ready: ready(&e, SkillSlotV1::Ult),
                q_hooked: e.any_buff(|b| b.name() == Q_HOOKED),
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
                foes.push(Foe { id: u.id(), at: (ux as f64, uy as f64), r: u.radius() as f64, hp, stun_left: stun_left(&u) });
            }
            let c = decide(&m, &foes, &allies, want)?;
            if let Call::PressR(t, _) = c {
                if foes.iter().find(|f| f.id == t).is_some_and(|f| walking_away(base, m.at, f.at)) {
                    return None;
                }
            }
            (c, head(&sim, id))
        };
        let (input, why) = match call {
            Call::PressR(t, why) => (InputV1::action(InputKindV1::Ult, InputTargetV1::target(t)), why),
            Call::PressE(t, why) => (InputV1::action(InputKindV1::Skill2, InputTargetV1::target(t)), why),
            Call::VetoPullOntoAlly(t, why) => (InputV1::action(InputKindV1::Attack, InputTargetV1::target(t)), why),
        };
        if !ctx.is_valid_input(&input) {
            return None;
        }
        if let Some(k) = counted() {
            wlog(format!("{line} THRESH COMBO #{k}: {why}"));
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_combo_places_r_box_before_e_and_peel_pushes_assassin_away() {
        let m_hook = Me { at: (100_000.0, 100_000.0), r: 3_000.0, e_ready: true, r_ready: true, q_hooked: true };
        let hooked = Foe { id: 1, at: (118_000.0, 100_000.0), r: 3_000.0, hp: 0.7, stun_left: 15 };
        let healthy_ally = Ally { at: (70_000.0, 100_000.0), hp: 0.9 };
        // Q hooked with ally ready -> R walls first, then E pull!
        assert_eq!(decide(&m_hook, &[hooked], &[healthy_ally], Want::Other), Some(Call::PressR(1, "Q hooked -> erect R Box walls before E flay")));
        let m_no_r = Me { r_ready: false, ..m_hook };
        assert_eq!(decide(&m_no_r, &[hooked], &[healthy_ally], Want::Other), Some(Call::PressE(1, "Q hooked -> E flay pull into wall / chain CC")));

        // Assassin diving hurt ally without q_hooked -> E push away!
        let m_peel = Me { q_hooked: false, r_ready: false, ..m_hook };
        let hurt_ally = Ally { at: (105_000.0, 100_000.0), hp: 0.30 };
        assert_eq!(decide(&m_peel, &[hooked], &[hurt_ally], Want::Other), Some(Call::PressE(1, "peel: E push assassin away from low-HP ally")));
        // With q_hooked on diver while hurt ally stands right beside Thresh -> veto pulling assassin into ally!
        assert!(matches!(decide(&m_no_r, &[hooked], &[hurt_ally], Want::E), Some(Call::VetoPullOntoAlly(1, _))));
    }
}
