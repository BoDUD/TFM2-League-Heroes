//! 蕾欧娜附加包：日光按英雄联盟由队友引爆（用户 2026-11-14 看了「和英雄联盟不一样的地方」清单后说「全改吧」，再说
//! 「接着做」：能做的小项都做）。
//!
//! 英雄联盟的日光（被动）："Leona's abilities mark enemies hit"，2.5 秒（V25.09），"Allied champions' damaging attacks and
//! abilities against a marked target" 引爆它，造成 32–151（随她的等级）魔法伤害；她自己的攻击不引爆。主包是纯数据：数据
//! 分不清谁打中了带标记的敌人，所以日光是「被她技能命中的敌人 1.5 秒内受到的所有伤害 +10%」，没有队友引爆这一步。
//!
//! `mod.override_info` 把主包的蕾欧娜换成 `override/` 里的副本（`make_override.py` 从主包生成）：她的 Q、E、W 爆发、R 照样给
//! 打中的敌人挂 `league_leona_sunlight`（画面照主包），只是不再带增伤、挂 `MARK_T` tick（2.5 秒）；被动换成本包的
//! `league_leona:sunlight`，普攻（写着被动）的说明换成本包的。本包的被动每 tick 看她这边每个友方英雄（不算她自己）出没出手
//! （冷却跳起来就是出手了），再看这一下真的打中了谁（[`allies`]，league_milio 的做法：观察钩子记下 AI 下令打谁，治疗、护盾、给
//! 队友的技能、打塔都不算；那个人在出手前后的窗口里真的掉了血才算）：打中的人带着日光就引爆：摘掉日光，按她的等级造成
//! [`sunlight_damage`] 的魔法伤害（算她的），目标身上播主包 Q 的日光闪 `POP_VIEW`。等级换算：英雄联盟 1–18 级的 32–151 线性摊到
//! 这个游戏的 1–12 级。
//!
//! 被动在玩家身上、每份模拟各一份；她阵亡时被动不跑，标记照样到时消失，不引爆。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_leona.log`，每次启动游戏重写，上一次的留在 .prev.log：`SPAWN`、
//! `POP`（哪个队友引爆了谁、多少伤害），限了条数。

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use game_places::skill_scale::sk;
use mod_api_stable::*;

pub mod allies;
pub mod combo;
use allies::{Drop, Swing};

const ID: &str = "league_leona";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_leona") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 日光的标记（主包数据的名字：画面、league_eggs 的墨镜、league_zyra 的光合作用都认它）和副本里挂的时长（英雄联盟 2.5 秒）。
pub const MARK: &str = "league_leona_sunlight";
pub const MARK_T: usize = 150;
/// 引爆的魔法伤害：1 级 `DMG_MIN`，`MAX_LEVEL` 级 `DMG_MAX`（英雄联盟 1–18 级的 32–151 摊到这个游戏的 1–12 级）。
pub const DMG_MIN: usize = 32;
pub const DMG_MAX: usize = 151;
pub const MAX_LEVEL: usize = 12;
/// 引爆时目标身上播的画面（主包 Q 打中时的日光闪）。
pub const POP_VIEW: &str = "league_leona_q_hit";

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_LEONA_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_leona.log");
        }
    }
    PathBuf::from("league_leona.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

fn wlog(msg: impl AsRef<str>) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = LOG_FILE.lock().unwrap_or_else(|e| e.into_inner());
    if file.is_none() {
        *file = OpenOptions::new().create(true).append(true).open(&*LOG_PATH).ok();
    }
    if let Some(f) = file.as_mut() {
        let _ = f.write_all(format!("{}\n", msg.as_ref()).as_bytes());
    }
}

fn close_log() {
    *LOG_FILE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

const LOG_FIRST: usize = 60;
const LOG_EVERY: usize = 200;

static COUNTS: LazyLock<Mutex<HashMap<&'static str, usize>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn counted(kind: &'static str) -> Option<usize> {
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.entry(kind).or_insert(0);
    *n += 1;
    (*n <= LOG_FIRST || *n % LOG_EVERY == 0).then_some(*n)
}

fn head(sim: &StableSim<'_>, id: usize) -> String {
    let o = sim.sim_origin().unwrap_or_default();
    let kind = match SimOriginKindV1::from_code(o.kind) {
        Some(SimOriginKindV1::ServerPresim) => "presim",
        Some(SimOriginKindV1::ClientMatchView) => "view",
        Some(SimOriginKindV1::ClientSpectate) => "spectate",
        Some(SimOriginKindV1::ClientReplay) => "replay",
        Some(SimOriginKindV1::Tool) => "tool",
        _ => "unknown",
    };
    let m = |v: u64| if v == SimOriginV1::NONE { "-".to_string() } else { v.to_string() };
    format!("[{kind} m={} s={}] t={} #{id}", m(o.match_id), m(o.set_index), sim.tick())
}

fn who(sim: &StableSim<'_>, id: usize) -> String {
    format!("{}#{id}", sim.get_entity(id).and_then(|e| e.name()).unwrap_or_default())
}

// ===================== 规则（单元测试用） =====================

/// 引爆的魔法伤害（她的等级 `level`）：1 级 `DMG_MIN` 到 `MAX_LEVEL` 级 `DMG_MAX`，中间线性。
pub fn sunlight_damage(level: usize) -> usize {
    let l = level.clamp(1, MAX_LEVEL);
    DMG_MIN + (DMG_MAX - DMG_MIN) * (l - 1) / (MAX_LEVEL - 1)
}

/// 队友的冷却计数比上一 tick 跳高了：这个栏位刚用掉（跳高 5 tick 以上才算，冷却本来就在走的不算）。
pub fn used(was: usize, now: usize) -> bool {
    now > was + 5
}

/// 上一 tick 和这一 tick 的冷却（普攻、技能、技能 2、大招）：第一个刚用掉的栏位（0 普攻、1-3 技能）。
pub fn jumped(was: (usize, usize, usize, usize), now: (usize, usize, usize, usize)) -> Option<usize> {
    [used(was.0, now.0), used(was.1, now.1), used(was.2, now.2), used(was.3, now.3)].iter().position(|j| *j)
}

fn fpos(p: (u64, u64)) -> (f64, f64) {
    (p.0 as f64, p.1 as f64)
}

fn has_buff(sim: &StableSim<'_>, id: usize, name: &str) -> bool {
    sim.get_entity(id).is_some_and(|e| e.any_buff(|b| b.name() == name))
}

fn tower(sim: &StableSim<'_>, id: usize) -> bool {
    sim.get_entity(id).is_some_and(|e| e.is_tower() || matches!(e.kind(), Some(EntityKindV1::Tower | EntityKindV1::Nexus)))
}

// ===================== 被动：日光 =====================

#[derive(Clone, Default)]
struct Sunlight {
    /// 这份模拟的编号（她第一次出生时取，挂在她身上给观察钩子读）。
    sim_no: u64,
    /// 她这边各玩家上一 tick 的冷却（普攻、技能、技能 2、大招）。
    last_cd: HashMap<usize, (usize, usize, usize, usize)>,
    /// 每个队友正在等结果的那次出手（一人一次）；该次出手是否已出现过远程弹道（锁存，弹道被挡消失后不再追认近战）；
    /// 他上一下认过的那次掉血的 tick；最近观测到其投射物的 tick；新出手允许回溯弹道的最早 tick。
    swings: HashMap<usize, Swing>,
    ranged_swings: HashSet<usize>,
    taken: HashMap<usize, usize>,
    last_shot_tick: HashMap<usize, usize>,
    shot_floor: HashMap<usize, usize>,
    /// 带日光的敌方单位上一 tick 的 `(hp, max_hp, shield)`；最近掉的血；上/本 tick 友方非蕾欧娜英雄投射物按施法者确定性归属。
    marked: HashMap<usize, (usize, usize, usize)>,
    drops: VecDeque<Drop>,
    prev_shots: BTreeMap<usize, Vec<(f64, f64)>>,
    cur_shots: BTreeMap<usize, Vec<(f64, f64)>>,
}

impl Sunlight {
    fn advance_shot_floor(&mut self, ally: usize, floor: usize) {
        self.shot_floor.entry(ally).and_modify(|f| *f = (*f).max(floor)).or_insert(floor);
    }

    /// 带日光的敌方单位：这一 tick 掉了多少（生命 + 护盾；没带日光的不记，她自己的 Q 挂上日光那一下的伤害也就不算）。
    fn track(&mut self, sim: &StableSim<'_>, me: usize, team: usize, now: usize) {
        let mut cur_shots: BTreeMap<usize, Vec<(f64, f64)>> = BTreeMap::new();
        for k in 0..sim.projectile_count() {
            let Some(p) = sim.projectile_at(k) else { continue };
            // 只采集能引爆日光的友方英雄弹道，避免小兵/召唤物/防御塔弹道污染或截断施法者名单
            if !p.is_end
                && p.caster_id != me
                && sim.get_entity(p.caster_id).is_some_and(|e| e.is_champion() && e.team() == team)
            {
                cur_shots.entry(p.caster_id).or_default().push((p.x as f64, p.y as f64));
            }
        }
        self.prev_shots = std::mem::replace(&mut self.cur_shots, cur_shots);
        for (&ally, pts) in &self.cur_shots {
            if !pts.is_empty() {
                self.last_shot_tick.insert(ally, now);
                if self.swings.contains_key(&ally) {
                    self.ranged_swings.insert(ally);
                }
            }
        }

        // 记录本帧所有存活友方英雄坐标，供纯减盾发生当帧冻结“近战且无在途弹道”的候选施法者快照
        let mut ally_champs: Vec<(usize, (f64, f64))> = Vec::new();
        for i in 0..sim.player_count() {
            let Some(c) = sim.player_at(i).and_then(|pl| pl.champion()) else { continue };
            if c.is_alive() && c.team() == team && c.id() != me {
                ally_champs.push((c.id(), fpos(c.pos())));
            }
        }

        let mut marked = HashMap::new();
        for i in 0..sim.entity_count() {
            let Some(u) = sim.entity_at(i) else { continue };
            if u.team() == team || u.is_tower() || matches!(u.kind(), Some(EntityKindV1::Tower | EntityKindV1::Nexus)) {
                continue;
            }
            let id = u.id();
            if !(0..u.buff_count()).filter_map(|k| u.buff_at(k)).any(|b| b.name() == MARK) {
                continue;
            }
            let cur = if u.is_alive() {
                let (hp, max) = u.hp();
                (hp, max, u.shield())
            } else {
                (0, 0, 0)
            };
            if let Some(&(whp, wmax, wsh)) = self.marked.get(&id) {
                let (nhp, nmax, nsh) = cur;
                let hp_drop = if !u.is_alive() {
                    whp
                } else if nhp < whp && !(nmax < wmax && nhp == nmax) {
                    whp - nhp
                } else {
                    0
                };
                let sh_drop = wsh.saturating_sub(nsh);
                let (amount, shield_only) = if hp_drop > 0 {
                    (hp_drop.saturating_add(sh_drop), false)
                } else if sh_drop > 0 {
                    (sh_drop, true)
                } else {
                    (0, false)
                };
                if amount > 0 {
                    let at = fpos(u.pos());
                    let mut drop = Drop {
                        tick: now,
                        id,
                        at,
                        amount,
                        shield_only,
                        shot_casters: Vec::new(),
                        melee_casters: Vec::new(),
                        melee_snapshotted: true,
                    };
                    let near = |s: &(f64, f64)| ((s.0 - at.0).powi(2) + (s.1 - at.1).powi(2)).sqrt() <= sk(allies::SHOT_NEAR);
                    for (&cid, pts) in self.prev_shots.iter().chain(self.cur_shots.iter()) {
                        if pts.iter().any(near) {
                            drop.push_caster(cid);
                        }
                    }
                    if shield_only {
                        for &(cid, cpos) in &ally_champs {
                            let d = ((cpos.0 - at.0).powi(2) + (cpos.1 - at.1).powi(2)).sqrt();
                            let has_shot = self.cur_shots.get(&cid).is_some_and(|v| !v.is_empty())
                                || self.prev_shots.get(&cid).is_some_and(|v| !v.is_empty())
                                || self.ranged_swings.contains(&cid);
                            if d <= sk(allies::MELEE_REACH) && !has_shot {
                                drop.push_melee(cid);
                            }
                        }
                    }
                    self.drops.push_back(drop);
                }
            }
            if u.is_alive() {
                marked.insert(id, cur);
            }
        }
        self.marked = marked;
        while self.drops.front().is_some_and(|d| d.tick + allies::KEEP < now) {
            self.drops.pop_front();
        }
    }

    /// 队友出手：冷却跳起来就开始等它的结果（治疗、护盾、打塔不算）；真的打中了带日光的人就引爆。
    fn ally_hits(&mut self, sim: &mut StableSim<'_>, me: usize, team: usize, now: usize) {
        let mut from: HashMap<usize, (f64, f64)> = HashMap::new();
        for i in 0..sim.player_count() {
            let Some(pl) = sim.player_at(i) else { continue };
            let pid = pl.id();
            let Some(c) = pl.champion() else { continue };
            if c.team() != team || c.id() == me {
                continue;
            }
            let Some(cd) = pl.cooldowns() else { continue };
            let was = self.last_cd.insert(pid, cd);
            let ally = c.id();
            if !c.is_alive() {
                self.swings.remove(&ally);
                self.ranged_swings.remove(&ally);
                self.last_shot_tick.remove(&ally);
                self.shot_floor.remove(&ally);
                continue;
            }
            from.insert(ally, fpos(c.pos()));
            // 有明确目标的旧出手若目标已阵亡或被移除，不可能再结算命中：立即释放槽位并推进弹道下界，允许同帧或后续接收新出手
            if self
                .swings
                .get(&ally)
                .and_then(|sw| sw.target)
                .is_some_and(|t| !sim.get_entity(t).is_some_and(|e| e.is_alive()))
            {
                self.swings.remove(&ally);
                self.ranged_swings.remove(&ally);
                self.advance_shot_floor(ally, now + 1);
            }
            if self.swings.contains_key(&ally) {
                if self.cur_shots.get(&ally).is_some_and(|v| !v.is_empty()) {
                    self.ranged_swings.insert(ally);
                }
                continue;
            }
            let Some(slot) = was.and_then(|was| jumped(was, cd)) else { continue };
            let o = allies::orders_of(self.sim_no, ally);
            let st = c.stat();
            let floor = self.taken.get(&ally).map_or(0, |t| t + 1);
            if let Some(sw) = allies::open(&o, slot, now, |id| tower(sim, id), st.attack, st.magic_power, floor) {
                let order_since = o.attack.filter(|(t, _)| *t >= o.moved).map_or(0, |(t, _)| t);
                let shot_since = now
                    .saturating_sub(allies::SHIELD_LOOKBACK)
                    .max(floor)
                    .max(self.shot_floor.get(&ally).copied().unwrap_or(0))
                    .max(order_since);
                let pre_shot = sw.attack && self.last_shot_tick.get(&ally).is_some_and(|&t| t >= shot_since);
                self.swings.insert(ally, sw);
                if self.cur_shots.get(&ally).is_some_and(|v| !v.is_empty()) || pre_shot {
                    self.ranged_swings.insert(ally);
                } else {
                    self.ranged_swings.remove(&ally);
                }
            } else {
                self.advance_shot_floor(ally, now + 1);
            }
        }
        if self.swings.is_empty() {
            return;
        }
        let mut done: Vec<(usize, Option<(usize, bool)>)> = Vec::new();
        let mut keys: Vec<usize> = self.swings.keys().copied().collect();
        keys.sort_unstable();
        for ally in keys {
            let sw = self.swings[&ally];
            let Some(&at) = from.get(&ally) else {
                done.push((ally, None));
                continue;
            };
            let marked = |id: usize| sim.get_entity(id).is_some_and(|e| e.is_alive()) && has_buff(sim, id, MARK);
            let in_flight = self.ranged_swings.contains(&ally)
                || self.cur_shots.get(&ally).is_some_and(|v| !v.is_empty())
                || self.prev_shots.get(&ally).is_some_and(|v| !v.is_empty());
            if let Some((t, at_tick)) = allies::hit_of(&sw, ally, &self.drops, at, in_flight, marked) {
                self.taken.insert(ally, at_tick);
                done.push((ally, Some((t, sw.target.is_some()))));
            } else if now > sw.until {
                done.push((ally, None));
            }
        }
        for (ally, hit) in done {
            self.swings.remove(&ally);
            self.ranged_swings.remove(&ally);
            self.advance_shot_floor(ally, now + 1);
            if let Some((foe, ordered)) = hit {
                if sim.get_entity(foe).is_some_and(|e| e.is_alive()) && has_buff(sim, foe, MARK) {
                    Self::pop(sim, me, foe, ally, ordered);
                }
            }
        }
    }

    fn pop(sim: &mut StableSim<'_>, me: usize, foe: usize, ally: usize, ordered: bool) {
        let level = sim.get_entity(me).map_or(1, |e| e.level());
        let dmg = sunlight_damage(level);
        sim.entity_remove_buff(foe, MARK);
        let ok = sim.deal_damage_typed(me, foe, dmg, DamageTypeV1::Ap, AttackTypeV1::Skill);
        sim.play_view_effect(POP_VIEW, me, &InputTargetV1::target(foe), 0, 0, 0);
        if let Some(k) = counted("pop") {
            wlog(format!("{} POP #{k}: {} hit {} ({}) -> {dmg} magic (level {level}){}", head(sim, me), who(sim, ally),
                         who(sim, foe), if ordered { "ordered at it" } else { "guessed from the drops" },
                         if ok { "" } else { " (refused)" }));
        }
    }
}

impl StablePassive for Sunlight {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        if self.sim_no == 0 {
            self.sim_no = allies::next_sim();
        }
        allies::tag(sim, me, self.sim_no);
        self.swings.clear();
        self.ranged_swings.clear();
        self.prev_shots.clear();
        self.cur_shots.clear();
        self.last_shot_tick.clear();
        self.shot_floor.clear();
        if let Some(k) = counted("spawn") {
            wlog(format!("{} SPAWN #{k}: the add-on's Leona (player {player}, sim {})", head(sim, me), self.sim_no));
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, me: usize) {
        let now = sim.tick();
        let Some(team) = sim.get_entity(me).filter(|e| e.is_alive()).map(|e| e.team()) else {
            self.swings.clear();
            self.ranged_swings.clear();
            self.prev_shots.clear();
            self.cur_shots.clear();
            self.last_shot_tick.clear();
            self.shot_floor.clear();
            return;
        };
        self.track(sim, me, team, now);
        self.ally_hits(sim, me, team, now);
    }

    fn on_dead(&mut self, _: &mut StableSim<'_>, _: usize) {
        self.swings.clear();
        self.ranged_swings.clear();
        self.prev_shots.clear();
        self.cur_shots.clear();
        self.last_shot_tick.clear();
        self.shot_floor.clear();
    }
}

// ===================== 注册 =====================

/// Everything this add-on registers, into `module`: its own DLL's (`init`) or league_addons' (all add-ons in one).
pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (Leona: Sunlight marks, detonated by allied champions' hits) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_passive(format!("{ID}:sunlight"), Sunlight::default());
    module.add_player_input_ai(allies::Watch::default());
    combo::register(module);
    host.log(LogLevel::Info, "league_leona loaded (Sunlight detonated by allied champions' hits).");
}

#[cfg_attr(league_bundle, allow(dead_code))]
fn init(host: &StableHost) -> StableMod {
    let mut module = StableMod::new(ID);
    register(host, &mut module);
    module
}

// league_addons compiles this file as one of its modules and registers it with the others
#[cfg(not(league_bundle))]
declare_stable_mod!(init, requires = 9);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_damage_runs_from_32_to_151_over_twelve_levels() {
        assert_eq!(sunlight_damage(1), 32);
        assert_eq!(sunlight_damage(12), 151);
        assert_eq!(sunlight_damage(0), 32, "no level read: level 1");
        assert_eq!(sunlight_damage(18), 151, "capped at the game's top level");
        assert_eq!(sunlight_damage(6), 32 + 119 * 5 / 11);
        assert!((1..12).all(|l| sunlight_damage(l) < sunlight_damage(l + 1)), "it grows every level");
    }

    #[test]
    fn a_jump_in_a_cooldown_is_the_slot_just_used() {
        assert_eq!(jumped((0, 0, 0, 0), (60, 0, 0, 0)), Some(0));
        assert_eq!(jumped((0, 100, 0, 0), (0, 99, 0, 0)), None, "a cooldown running down is nothing");
        assert_eq!(jumped((10, 0, 0, 0), (12, 0, 0, 0)), None, "a jump of 5 ticks or less is nothing");
        assert_eq!(jumped((0, 0, 0, 0), (0, 0, 480, 0)), Some(2));
        assert_eq!(jumped((0, 0, 0, 0), (0, 0, 0, 3000)), Some(3));
        assert_eq!(jumped((0, 0, 0, 0), (80, 300, 0, 0)), Some(0), "an attack and a cast together: the attack");
    }

    #[test]
    fn a_heal_only_cast_pops_nothing_and_a_damaging_cast_pops() {
        use allies::{hit_of, open, Aim, Orders};
        let marked = |_: usize| true;
        let mut drops = VecDeque::new();
        // Soraka's W on an ally: ordered at a friend - no swing at all, whatever drops near her
        let heal = Orders { skill: [None, Some((500, Aim::Friend)), None], ..Orders::default() };
        assert_eq!(open(&heal, 2, 530, |_| false, 75, 200, 0), None);
        // a cast that only arms something (no order recorded, a place / self cast) and nothing marked near lost health
        let arm = open(&Orders::default(), 3, 530, |_| false, 75, 200, 0).expect("watched");
        assert_eq!(hit_of(&arm, 4, &drops, (0.0, 0.0), false, marked), None);
        // a damaging skill ordered at the marked enemy: its health drop during the action pops it
        let hit = Orders { skill: [Some((480, Aim::Foe(9))), None, None], ..Orders::default() };
        let sw = open(&hit, 1, 530, |_| false, 75, 200, 0).expect("watched");
        drops.push_back(Drop {
            tick: 515,
            id: 9,
            at: (20_000.0, 0.0),
            amount: 140,
            shield_only: false,
            shot_casters: Vec::new(),
            melee_casters: Vec::new(),
            melee_snapshotted: false,
        });
        assert_eq!(hit_of(&sw, 4, &drops, (0.0, 0.0), false, marked).map(|h| h.0), Some(9));
        // an attack ordered at a tower: nothing, even with the marked enemy beside it losing health
        let tower_hit = Orders { attack: Some((500, 77)), ..Orders::default() };
        assert_eq!(open(&tower_hit, 0, 520, |id| id == 77, 75, 0, 0), None);
    }

    #[test]
    fn the_copy_marks_without_the_damage_bonus_and_calls_the_passive() {
        let copy = include_str!("../override/league_leona.data_champion").replace("\r\n", "\n");
        assert!(copy.contains("\"passive_ref\": \"league_leona:sunlight\""), "the copy has no league_leona:sunlight passive");
        let marks = copy.matches(&format!("\"name\": \"{MARK}\"")).count();
        // Q, the solar blade, Eclipse's burst, the ult's zone (and the mark's picture in view_buffs)
        assert_eq!(marks, 5, "the main pack's Sunlight is added in {marks} places now: update this test / make_override.py");
        assert!(!copy.contains("\"damaged_amplify\""), "a mark still carries the main pack's +10% damage taken");
        assert_eq!(copy.matches(&format!("\"tick\": {MARK_T}")).count(), 4, "every mark lasts MARK_T ticks");
        assert!(copy.contains("description.league_leona_addon.attack"));
        assert!(copy.contains(&format!("\"name\": \"{POP_VIEW}\"")), "the pop's picture is not in the copy's views");
    }

    #[test]
    fn review916b_other_ally_shot_and_in_flight_ranged_spell_do_not_false_pop_sunlight() {
        use std::ffi::c_void;
        use std::mem::{size_of, zeroed};

        struct Mock {
            tick: usize,
            units: Vec<(usize, u64, u64, usize, usize, usize, Vec<BuffV1>)>,
            players: Vec<(usize, usize, (usize, usize, usize, usize))>,
            projectiles: Vec<ProjectileInfoV1>,
            damage: Vec<(usize, usize, usize, usize)>,
        }
        impl Mock {
            fn run<R>(&mut self, f: impl FnOnce(&mut StableSim<'_>) -> R) -> R {
                unsafe fn r<'a>(s: *const c_void) -> &'a Mock { &*(s as *const Mock) }
                unsafe fn m<'a>(s: *mut c_void) -> &'a mut Mock { &mut *(s as *mut Mock) }
                unsafe extern "C" fn tick(s: *const c_void) -> usize { r(s).tick }
                unsafe extern "C" fn e_cnt(s: *const c_void) -> usize { r(s).units.len() }
                unsafe extern "C" fn e_at(s: *const c_void, i: usize) -> EntityHandleV1 {
                    if i < r(s).units.len() { EntityHandleV1::from_id(i) } else { EntityHandleV1::NULL }
                }
                unsafe extern "C" fn e_valid(s: *const c_void, h: EntityHandleV1) -> bool {
                    h.id().is_some_and(|i| i < r(s).units.len())
                }
                unsafe extern "C" fn e_alive(s: *const c_void, h: EntityHandleV1) -> bool {
                    h.id().and_then(|i| r(s).units.get(i)).is_some_and(|u| u.3 > 0)
                }
                unsafe extern "C" fn e_champ(_: *const c_void, _: EntityHandleV1) -> bool { true }
                unsafe extern "C" fn e_team(s: *const c_void, h: EntityHandleV1) -> usize {
                    h.id().and_then(|i| r(s).units.get(i)).map_or(0, |u| u.0)
                }
                unsafe extern "C" fn e_hp(s: *const c_void, h: EntityHandleV1, cur: *mut usize, max: *mut usize) -> bool {
                    let Some(u) = h.id().and_then(|i| r(s).units.get(i)) else { return false };
                    (*cur, *max) = (u.3, u.4);
                    true
                }
                unsafe extern "C" fn e_sh(s: *const c_void, h: EntityHandleV1) -> usize {
                    h.id().and_then(|i| r(s).units.get(i)).map_or(0, |u| u.5)
                }
                unsafe extern "C" fn e_pos(s: *const c_void, h: EntityHandleV1, x: *mut u64, y: *mut u64) -> bool {
                    let Some(u) = h.id().and_then(|i| r(s).units.get(i)) else { return false };
                    (*x, *y) = (u.1, u.2);
                    true
                }
                unsafe extern "C" fn e_stat(_: *const c_void, _: EntityHandleV1, out: *mut StatV1) -> bool {
                    *out = StatV1 { attack: 100, magic_power: 100, hp: 1000, ..Default::default() };
                    true
                }
                unsafe extern "C" fn e_bcnt(s: *const c_void, h: EntityHandleV1) -> usize {
                    h.id().and_then(|i| r(s).units.get(i)).map_or(0, |u| u.6.len())
                }
                unsafe extern "C" fn e_bat(s: *const c_void, h: EntityHandleV1, idx: usize, out: *mut BuffV1) -> bool {
                    let Some(b) = h.id().and_then(|i| r(s).units.get(i)).and_then(|u| u.6.get(idx)) else { return false };
                    *out = *b;
                    true
                }
                unsafe extern "C" fn rm_b(s: *mut c_void, h: EntityHandleV1, ptr: *const u8, len: usize) -> usize {
                    let name = std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap_or("");
                    let Some(u) = h.id().and_then(|i| m(s).units.get_mut(i)) else { return 0 };
                    let n = u.6.len();
                    u.6.retain(|b| b.name() != name);
                    n - u.6.len()
                }
                unsafe extern "C" fn dmg(s: *mut c_void, a: usize, t: usize, amt: usize, _: u32, _: u32) -> bool {
                    let mk = m(s);
                    mk.damage.push((mk.tick, a, t, amt));
                    true
                }
                unsafe extern "C" fn p_cnt(s: *const c_void) -> usize { r(s).players.len() }
                unsafe extern "C" fn p_at(s: *const c_void, i: usize) -> PlayerHandleV1 {
                    if i < r(s).players.len() { PlayerHandleV1::from_id(i) } else { PlayerHandleV1::NULL }
                }
                unsafe extern "C" fn p_valid(s: *const c_void, h: PlayerHandleV1) -> bool {
                    h.id().is_some_and(|i| i < r(s).players.len())
                }
                unsafe extern "C" fn p_champ(s: *const c_void, h: PlayerHandleV1) -> EntityHandleV1 {
                    h.id().and_then(|i| r(s).players.get(i))
                        .map_or(EntityHandleV1::NULL, |p| EntityHandleV1::from_id(p.1))
                }
                unsafe extern "C" fn p_cds(
                    s: *const c_void,
                    h: PlayerHandleV1,
                    a: *mut usize,
                    s1: *mut usize,
                    s2: *mut usize,
                    u: *mut usize,
                ) -> bool {
                    let Some(p) = h.id().and_then(|i| r(s).players.get(i)) else { return false };
                    (*a, *s1, *s2, *u) = p.2;
                    true
                }
                unsafe extern "C" fn pr_cnt(s: *const c_void) -> usize { r(s).projectiles.len() }
                unsafe extern "C" fn pr_at(s: *const c_void, i: usize) -> ProjectileHandleV1 {
                    if i < r(s).projectiles.len() { ProjectileHandleV1::from_id(i) } else { ProjectileHandleV1::NULL }
                }
                unsafe extern "C" fn pr_valid(s: *const c_void, h: ProjectileHandleV1) -> bool {
                    h.id().is_some_and(|i| i < r(s).projectiles.len())
                }
                unsafe extern "C" fn pr_info(s: *const c_void, h: ProjectileHandleV1, out: *mut ProjectileInfoV1) -> bool {
                    let Some(p) = h.id().and_then(|i| r(s).projectiles.get(i)) else { return false };
                    *out = *p;
                    true
                }
                unsafe {
                    let mut vt: SimVtableV1 = zeroed();
                    vt.size = size_of::<SimVtableV1>();
                    vt.tick = Some(tick);
                    vt.entity_count = Some(e_cnt);
                    vt.entity_at = Some(e_at);
                    vt.entity_is_valid = Some(e_valid);
                    vt.entity_is_alive = Some(e_alive);
                    vt.entity_is_champion = Some(e_champ);
                    vt.entity_team = Some(e_team);
                    vt.entity_hp = Some(e_hp);
                    vt.entity_shield = Some(e_sh);
                    vt.entity_pos = Some(e_pos);
                    vt.entity_stat = Some(e_stat);
                    vt.entity_buff_count = Some(e_bcnt);
                    vt.entity_buff_at = Some(e_bat);
                    vt.entity_remove_buff = Some(rm_b);
                    vt.deal_damage_typed = Some(dmg);
                    vt.player_count = Some(p_cnt);
                    vt.player_at = Some(p_at);
                    vt.player_is_valid = Some(p_valid);
                    vt.player_champion = Some(p_champ);
                    vt.player_cooldowns = Some(p_cds);
                    vt.projectile_count = Some(pr_cnt);
                    vt.projectile_at = Some(pr_at);
                    vt.projectile_is_valid = Some(pr_valid);
                    vt.projectile_info = Some(pr_info);
                    let mut raw: SimCtxV1 = zeroed();
                    raw.size = size_of::<SimCtxV1>();
                    raw.state = self as *mut Mock as *mut c_void;
                    raw.sim = &vt;
                    let mut sim = StableSim::from_raw(&mut raw).expect("sim");
                    f(&mut sim)
                }
            }
        }

        // Case 1 (Item 2): Ally #4 is 70k away with pending swing on marked Enemy #1; Ally #2's shot passes 15k from #1 while #1's shield expires.
        let mut m = Mock {
            tick: 100,
            units: vec![
                (0, 80_000, 100_000, 1000, 1000, 0, vec![]),
                (1, 170_000, 100_000, 800, 1000, 500, vec![BuffV1::timed(MARK, 150)]),
                (0, 120_000, 100_000, 1000, 1000, 0, vec![]),
                (0, 60_000, 100_000, 1000, 1000, 0, vec![]),
                (0, 100_000, 100_000, 1000, 1000, 0, vec![]),
            ],
            players: vec![(0, 0, (0, 0, 0, 0)), (0, 2, (0, 0, 0, 0)), (0, 4, (0, 0, 0, 0))],
            projectiles: vec![ProjectileInfoV1 { caster_id: 2, x: 155_000, y: 100_000, is_end: false, ..Default::default() }],
            damage: vec![],
        };
        let mut sun = Sunlight::default();
        sun.swings.insert(4, Swing { jump: 100, since: 60, until: 145, target: Some(1), min: 20, attack: true });
        m.run(|sim| sun.on_update(sim, 1, 0, 0));
        m.tick = 101;
        m.units[1].5 = 200; // shield layer naturally expires 500 -> 200
        m.run(|sim| sun.on_update(sim, 1, 0, 0));
        assert!(m.damage.is_empty(), "ally #2's passing shot must NEVER credit ally #4's swing");

        // Case 2 (Item 3): Ally #4 is 30k from Enemy #1 with an in-flight projectile 25k away; #1's shield expires -> must NOT pop!
        m.units[4].1 = 140_000; // 30k from #1 (170k)
        m.projectiles = vec![ProjectileInfoV1 { caster_id: 4, x: 145_000, y: 100_000, is_end: false, ..Default::default() }];
        m.tick = 102;
        m.units[1].5 = 100;
        m.run(|sim| sun.on_update(sim, 1, 0, 0));
        assert!(m.damage.is_empty(), "close-range in-flight projectile must NOT trigger melee distance fallback");

        // Case 3: Ally #4's own projectile arrives within 15k (x=160k) and hits shield (100 -> 20) -> pops Sunlight (32 dmg)!
        m.tick = 103;
        m.projectiles[0].x = 160_000;
        m.units[1].5 = 20;
        m.run(|sim| sun.on_update(sim, 1, 0, 0));
        assert_eq!(m.damage.len(), 1);
        assert_eq!(m.damage[0].3, 32, "ally #4's own arriving shot pops Sunlight");
    }

    #[test]
    fn review916c_six_sources_same_input_and_blocked_projectile() {
        use std::ffi::c_void;
        use std::mem::{size_of, zeroed};

        struct Mock {
            tick: usize,
            // (team, is_champ, x, y, hp, max, shield, buffs)
            units: Vec<(usize, bool, u64, u64, usize, usize, usize, Vec<BuffV1>)>,
            players: Vec<(usize, usize, (usize, usize, usize, usize))>,
            projectiles: Vec<ProjectileInfoV1>,
            damage: Vec<(usize, usize, usize, usize)>,
        }
        impl Mock {
            fn run<R>(&mut self, f: impl FnOnce(&mut StableSim<'_>) -> R) -> R {
                unsafe fn r<'a>(s: *const c_void) -> &'a Mock { &*(s as *const Mock) }
                unsafe fn m<'a>(s: *mut c_void) -> &'a mut Mock { &mut *(s as *mut Mock) }
                unsafe extern "C" fn tick(s: *const c_void) -> usize { r(s).tick }
                unsafe extern "C" fn e_cnt(s: *const c_void) -> usize { r(s).units.len() }
                unsafe extern "C" fn e_at(s: *const c_void, i: usize) -> EntityHandleV1 {
                    if i < r(s).units.len() { EntityHandleV1::from_id(i) } else { EntityHandleV1::NULL }
                }
                unsafe extern "C" fn e_valid(s: *const c_void, h: EntityHandleV1) -> bool {
                    h.id().is_some_and(|i| i < r(s).units.len())
                }
                unsafe extern "C" fn e_alive(s: *const c_void, h: EntityHandleV1) -> bool {
                    h.id().and_then(|i| r(s).units.get(i)).is_some_and(|u| u.4 > 0)
                }
                unsafe extern "C" fn e_champ(s: *const c_void, h: EntityHandleV1) -> bool {
                    h.id().and_then(|i| r(s).units.get(i)).is_some_and(|u| u.1)
                }
                unsafe extern "C" fn e_team(s: *const c_void, h: EntityHandleV1) -> usize {
                    h.id().and_then(|i| r(s).units.get(i)).map_or(0, |u| u.0)
                }
                unsafe extern "C" fn e_hp(s: *const c_void, h: EntityHandleV1, cur: *mut usize, max: *mut usize) -> bool {
                    let Some(u) = h.id().and_then(|i| r(s).units.get(i)) else { return false };
                    (*cur, *max) = (u.4, u.5);
                    true
                }
                unsafe extern "C" fn e_sh(s: *const c_void, h: EntityHandleV1) -> usize {
                    h.id().and_then(|i| r(s).units.get(i)).map_or(0, |u| u.6)
                }
                unsafe extern "C" fn e_pos(s: *const c_void, h: EntityHandleV1, x: *mut u64, y: *mut u64) -> bool {
                    let Some(u) = h.id().and_then(|i| r(s).units.get(i)) else { return false };
                    (*x, *y) = (u.2, u.3);
                    true
                }
                unsafe extern "C" fn e_stat(_: *const c_void, _: EntityHandleV1, out: *mut StatV1) -> bool {
                    *out = StatV1 { attack: 100, magic_power: 100, hp: 1000, ..Default::default() };
                    true
                }
                unsafe extern "C" fn e_bcnt(s: *const c_void, h: EntityHandleV1) -> usize {
                    h.id().and_then(|i| r(s).units.get(i)).map_or(0, |u| u.7.len())
                }
                unsafe extern "C" fn e_bat(s: *const c_void, h: EntityHandleV1, idx: usize, out: *mut BuffV1) -> bool {
                    let Some(b) = h.id().and_then(|i| r(s).units.get(i)).and_then(|u| u.7.get(idx)) else { return false };
                    *out = *b;
                    true
                }
                unsafe extern "C" fn rm_b(s: *mut c_void, h: EntityHandleV1, ptr: *const u8, len: usize) -> usize {
                    let name = std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap_or("");
                    let Some(u) = h.id().and_then(|i| m(s).units.get_mut(i)) else { return 0 };
                    let n = u.7.len();
                    u.7.retain(|b| b.name() != name);
                    n - u.7.len()
                }
                unsafe extern "C" fn dmg(s: *mut c_void, a: usize, t: usize, amt: usize, _: u32, _: u32) -> bool {
                    let mk = m(s);
                    mk.damage.push((mk.tick, a, t, amt));
                    true
                }
                unsafe extern "C" fn p_cnt(s: *const c_void) -> usize { r(s).players.len() }
                unsafe extern "C" fn p_at(s: *const c_void, i: usize) -> PlayerHandleV1 {
                    if i < r(s).players.len() { PlayerHandleV1::from_id(i) } else { PlayerHandleV1::NULL }
                }
                unsafe extern "C" fn p_valid(s: *const c_void, h: PlayerHandleV1) -> bool {
                    h.id().is_some_and(|i| i < r(s).players.len())
                }
                unsafe extern "C" fn p_champ(s: *const c_void, h: PlayerHandleV1) -> EntityHandleV1 {
                    h.id().and_then(|i| r(s).players.get(i))
                        .map_or(EntityHandleV1::NULL, |p| EntityHandleV1::from_id(p.1))
                }
                unsafe extern "C" fn p_cds(
                    s: *const c_void,
                    h: PlayerHandleV1,
                    a: *mut usize,
                    s1: *mut usize,
                    s2: *mut usize,
                    u: *mut usize,
                ) -> bool {
                    let Some(p) = h.id().and_then(|i| r(s).players.get(i)) else { return false };
                    (*a, *s1, *s2, *u) = p.2;
                    true
                }
                unsafe extern "C" fn pr_cnt(s: *const c_void) -> usize { r(s).projectiles.len() }
                unsafe extern "C" fn pr_at(s: *const c_void, i: usize) -> ProjectileHandleV1 {
                    if i < r(s).projectiles.len() { ProjectileHandleV1::from_id(i) } else { ProjectileHandleV1::NULL }
                }
                unsafe extern "C" fn pr_valid(s: *const c_void, h: ProjectileHandleV1) -> bool {
                    h.id().is_some_and(|i| i < r(s).projectiles.len())
                }
                unsafe extern "C" fn pr_info(s: *const c_void, h: ProjectileHandleV1, out: *mut ProjectileInfoV1) -> bool {
                    let Some(p) = h.id().and_then(|i| r(s).projectiles.get(i)) else { return false };
                    *out = *p;
                    true
                }
                unsafe {
                    let mut vt: SimVtableV1 = zeroed();
                    vt.size = size_of::<SimVtableV1>();
                    vt.tick = Some(tick);
                    vt.entity_count = Some(e_cnt);
                    vt.entity_at = Some(e_at);
                    vt.entity_is_valid = Some(e_valid);
                    vt.entity_is_alive = Some(e_alive);
                    vt.entity_is_champion = Some(e_champ);
                    vt.entity_team = Some(e_team);
                    vt.entity_hp = Some(e_hp);
                    vt.entity_shield = Some(e_sh);
                    vt.entity_pos = Some(e_pos);
                    vt.entity_stat = Some(e_stat);
                    vt.entity_buff_count = Some(e_bcnt);
                    vt.entity_buff_at = Some(e_bat);
                    vt.entity_remove_buff = Some(rm_b);
                    vt.deal_damage_typed = Some(dmg);
                    vt.player_count = Some(p_cnt);
                    vt.player_at = Some(p_at);
                    vt.player_is_valid = Some(p_valid);
                    vt.player_champion = Some(p_champ);
                    vt.player_cooldowns = Some(p_cds);
                    vt.projectile_count = Some(pr_cnt);
                    vt.projectile_at = Some(pr_at);
                    vt.projectile_is_valid = Some(pr_valid);
                    vt.projectile_info = Some(pr_info);
                    let mut raw: SimCtxV1 = zeroed();
                    raw.size = size_of::<SimCtxV1>();
                    raw.state = self as *mut Mock as *mut c_void;
                    raw.sim = &vt;
                    let mut sim = StableSim::from_raw(&mut raw).expect("sim");
                    f(&mut sim)
                }
            }
        }

        // 1) P1 determinism: 1 ranged ally champion + 5 non-champion sources (and 6 champion sources), 128 runs -> 128/128!
        for extra_is_champ in [false, true] {
            let mut pops = 0usize;
            for _ in 0..128 {
                let mut units = vec![
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),                         // #0 Leona
                    (1, true, 170_000, 100_000, 800, 1000, 500, vec![BuffV1::timed(MARK, 150)]), // #1 marked enemy
                ];
                let mut projs = Vec::new();
                // 5 extra allied sources (#2..#6) + target ranged champion (#7)
                for cid in 2..=6 {
                    units.push((0, extra_is_champ, 110_000, 100_000, 500, 500, 0, vec![]));
                    projs.push(ProjectileInfoV1 { caster_id: cid, x: 165_000, y: 100_000, is_end: false, ..Default::default() });
                }
                units.push((0, true, 100_000, 100_000, 1000, 1000, 0, vec![])); // #7 ranged ally champ (70k away)
                projs.push(ProjectileInfoV1 { caster_id: 7, x: 165_000, y: 100_000, is_end: false, ..Default::default() });
                let mut m = Mock {
                    tick: 100,
                    units,
                    players: vec![(0, 0, (0, 0, 0, 0)), (0, 7, (0, 0, 0, 0))],
                    projectiles: projs,
                    damage: vec![],
                };
                let mut sun = Sunlight::default();
                sun.swings.insert(7, Swing { jump: 100, since: 60, until: 145, target: Some(1), min: 20, attack: true });
                m.run(|sim| sun.on_update(sim, 1, 0, 0));
                m.tick = 101;
                m.units[1].6 = 200; // shield drops 500 -> 200
                m.run(|sim| sun.on_update(sim, 1, 0, 0));
                if m.damage.len() == 1 && m.damage[0].3 == 32 {
                    pops += 1;
                }
            }
            assert_eq!(pops, 128, "6 sources (extra_is_champ={extra_is_champ}) must deterministically pop 128/128");
        }

        // 2) P2 blocked projectile: attacker at 30k fires at t=101, shield expires at t=103 (shot at 26k > 15k),
        // shot blocked/vanishes at t=104 -> t=105 must NOT retroactively claim t=103 shield expiry as melee hit!
        let mut m = Mock {
            tick: 100,
            units: vec![
                (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),
                (1, true, 170_000, 100_000, 800, 1000, 500, vec![BuffV1::timed(MARK, 150)]),
                (0, true, 140_000, 100_000, 1000, 1000, 0, vec![]), // #2 ally 30k from #1
            ],
            players: vec![(0, 0, (0, 0, 0, 0)), (0, 2, (0, 0, 0, 0))],
            projectiles: vec![],
            damage: vec![],
        };
        let mut sun = Sunlight::default();
        m.run(|sim| sun.on_update(sim, 1, 0, 0));
        // t=101: ally #2 starts ranged AA at #1 (projectile at x=144k, 26k from #1)
        m.tick = 101;
        sun.swings.insert(2, Swing { jump: 101, since: 61, until: 146, target: Some(1), min: 20, attack: true });
        m.projectiles.push(ProjectileInfoV1 { caster_id: 2, x: 144_000, y: 100_000, is_end: false, ..Default::default() });
        m.run(|sim| sun.on_update(sim, 1, 0, 0));
        // t=103: target #1's shield naturally expires 500 -> 200 while projectile still 26k away
        m.tick = 103;
        m.units[1].6 = 200;
        m.run(|sim| sun.on_update(sim, 1, 0, 0));
        assert!(m.damage.is_empty(), "must not pop while shot is 26k away");
        // t=104: projectile is blocked and vanishes
        m.tick = 104;
        m.projectiles.clear();
        m.run(|sim| sun.on_update(sim, 1, 0, 0));
        assert!(m.damage.is_empty());
        // t=105: both cur_shots & prev_shots empty -> must STILL NOT retroactively pop t=103 shield expiry!
        m.tick = 105;
        m.run(|sim| sun.on_update(sim, 1, 0, 0));
        assert!(m.damage.is_empty(), "blocked projectile must NEVER retroactively trigger melee fallback on old shield drop");

        // 3) P2-1 (Round 4): projectile appears at t=102, blocked/vanishes at t=103, AA CD jumps at t=103 or t=104,
        // shield naturally expires at t=105 -> must NOT trigger melee fallback!
        for cd_jump_tick in [103usize, 104usize] {
            let sim_no = allies::next_sim();
            allies::set_orders_for_test(
                sim_no,
                4,
                allies::Orders { attack: Some((100, 1)), moved: 0, skill: [None; 3] },
            );
            let mut m = Mock {
                tick: 100,
                units: vec![
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),
                    (1, true, 170_000, 100_000, 800, 1000, 500, vec![BuffV1::timed(MARK, 150)]),
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),
                    (0, true, 140_000, 100_000, 1000, 1000, 0, vec![]), // #4 ally 30k from #1
                ],
                players: vec![(0, 0, (0, 0, 0, 0)), (0, 4, (0, 0, 0, 0))],
                projectiles: vec![],
                damage: vec![],
            };
            let mut sun = Sunlight { sim_no, ..Default::default() };
            m.run(|sim| sun.on_update(sim, 1, 0, 0)); // t=100
            m.tick = 101;
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            m.tick = 102;
            m.projectiles.push(ProjectileInfoV1 { caster_id: 4, x: 144_000, y: 100_000, is_end: false, ..Default::default() });
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            m.tick = 103;
            m.projectiles.clear();
            if cd_jump_tick == 103 {
                m.players[1].2 .0 = 60;
            }
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            m.tick = 104;
            if cd_jump_tick == 104 {
                m.players[1].2 .0 = 60;
            }
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            m.tick = 105;
            m.units[1].6 = 200; // shield expires 500 -> 200
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            assert!(
                m.damage.is_empty(),
                "cd_jump_tick={cd_jump_tick}: projectile blocked before CD jump must NOT pop Sunlight on t=105 shield expiry"
            );
        }

        // 4) Control: previous ranged skill projectile must NOT poison a subsequent real melee AA into shield!
        {
            let sim_no = allies::next_sim();
            allies::set_orders_for_test(
                sim_no,
                4,
                allies::Orders { attack: None, moved: 0, skill: [Some((90, allies::Aim::Foe(1))), None, None] },
            );
            let mut m = Mock {
                tick: 90,
                units: vec![
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),
                    (1, true, 170_000, 100_000, 800, 1000, 500, vec![BuffV1::timed(MARK, 150)]),
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),
                    (0, true, 145_000, 100_000, 1000, 1000, 0, vec![]), // #4 melee ally 25k from #1
                ],
                players: vec![(0, 0, (0, 0, 0, 0)), (0, 4, (0, 0, 0, 0))],
                projectiles: vec![],
                damage: vec![],
            };
            let mut sun = Sunlight { sim_no, ..Default::default() };
            m.run(|sim| sun.on_update(sim, 1, 0, 0)); // t=90
            m.tick = 91;
            m.projectiles.push(ProjectileInfoV1 { caster_id: 4, x: 165_000, y: 100_000, is_end: false, ..Default::default() });
            m.players[1].2 .1 = 60; // skill Q CD jumps
            m.units[1].4 = 750; // Q hits #1 for real HP -> pops first Sunlight and settles skill swing
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            assert_eq!(m.damage.len(), 1);
            // Re-apply Sunlight mark, skill projectile ends, ally issues fresh melee AA into shield at t=95..97
            m.tick = 92;
            m.projectiles.clear();
            m.units[1].7 = vec![BuffV1::timed(MARK, 150)];
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            allies::set_orders_for_test(
                sim_no,
                4,
                allies::Orders { attack: Some((95, 1)), moved: 0, skill: [Some((90, allies::Aim::Foe(1))), None, None] },
            );
            m.tick = 95;
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            m.tick = 96;
            m.players[1].2 .0 = 60; // melee AA CD jumps
            m.units[1].6 = 400; // melee AA hits shield
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            assert_eq!(m.damage.len(), 2, "real melee AA after settled ranged skill must still pop Sunlight");
        }

        // 5) P2-2 (Round 5): dead_target_releases_slot_for_next_attack:
        // t=101 ally #4 attacks A (#1, until=146), t=103 A dies, t=137 ally #4 attacks B (#2) -> t=139 B loses 90 HP -> pops!
        {
            let sim_no = allies::next_sim();
            allies::set_orders_for_test(
                sim_no,
                4,
                allies::Orders { attack: Some((100, 1)), moved: 0, skill: [None; 3] },
            );
            let mut m = Mock {
                tick: 100,
                units: vec![
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),                         // #0 Leona
                    (1, true, 170_000, 100_000, 800, 1000, 0, vec![BuffV1::timed(MARK, 150)]), // #1 A
                    (1, true, 170_000, 120_000, 800, 1000, 0, vec![BuffV1::timed(MARK, 150)]), // #2 B
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),
                    (0, true, 130_000, 110_000, 1000, 1000, 0, vec![]), // #4 ally
                ],
                players: vec![(0, 0, (0, 0, 0, 0)), (0, 4, (0, 0, 0, 0))],
                projectiles: vec![],
                damage: vec![],
            };
            let mut sun = Sunlight { sim_no, ..Default::default() };
            m.run(|sim| sun.on_update(sim, 1, 0, 0)); // t=100
            m.tick = 101;
            m.players[1].2 .0 = 36; // AA CD jumps -> locks onto A (#1), until=146
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            m.tick = 103;
            m.units[1].4 = 0; // A dies!
            m.players[1].2 .0 = 34;
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            // Cooldown returns to 0 by t=136; ally orders new attack on B (#2) at t=137
            m.tick = 136;
            m.players[1].2 .0 = 0;
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            allies::set_orders_for_test(
                sim_no,
                4,
                allies::Orders { attack: Some((137, 2)), moved: 0, skill: [None; 3] },
            );
            m.tick = 137;
            m.players[1].2 .0 = 36; // new AA CD jump BEFORE old until=146
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            m.tick = 138;
            m.projectiles.push(ProjectileInfoV1 { caster_id: 4, x: 165_000, y: 120_000, is_end: false, ..Default::default() });
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            m.tick = 139;
            m.projectiles.clear();
            m.units[2].4 = 710; // B loses 90 HP
            m.run(|sim| sun.on_update(sim, 1, 0, 0));
            assert_eq!(m.damage.len(), 1, "dead target A must release swing slot so next attack on B pops Sunlight");
            assert_eq!(m.damage[0].2, 2);
            assert_eq!(m.damage[0].3, 32);
        }
    }
}
