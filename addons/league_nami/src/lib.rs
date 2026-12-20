//! 娜美附加包：唤潮之佑按英雄联盟强化被祝福者接下来的三次命中（用户 2026-11-14 看了「和英雄联盟不一样的地方」清单后说
//! 「全改吧」，再说「接着做」：能做的小项都做）。
//!
//! 英雄联盟的唤潮之佑（E）："Nami blesses herself or an allied champion for 6 seconds, empowering their next 3 basic attacks
//! or abilities to each deal bonus magic damage and slow enemies for 1 second"（每下 20–80 + 20% 法强，减速 15–35%）。这里没有
//! 第四个技能位，主包把它并进冲击之潮（Q）：被治疗的人 4 秒内攻击力、法强 +15%，减速放在水流自己的伤害上——数据读不到
//! 别人的出手。
//!
//! `mod.override_info` 把主包的娜美换成 `override/` 里的副本（`make_override.py` 从主包生成）：冲击之潮照样治疗、照样给被治疗
//! 的人挂 `league_nami_e_blessing`（画面照主包），只是不再加攻击力、法强，挂 `BLESS_T` tick（6 秒）；水流打中的敌人不再减速；
//! 被动换成本包的 `league_nami:tide`，冲击之潮的说明换成本包的。本包的被动每 tick 看她这边带着祝福的英雄（她自己也算）：
//! 祝福新挂上（或刷新）就有 `CHARGES` 次；他出手（冷却跳起来就是出手了）后，再看这一下真的打中了谁（[`allies`]，league_milio
//! 的做法，0.1.0 复审后改的：观察钩子记下 AI 下令打谁，治疗、护盾、给队友的技能、打塔都不算；那个人在出手前后的窗口里真的
//! 掉了血才算），打中的那个人受到 `DMG` + `DMG_AP`% 娜美法强的魔法伤害（算娜美的）并减速 `SLOW`% `SLOW_T` tick
//! （`league_nami_e_slow`，换掉旧的，不叠），用掉一次；三次用完就摘掉祝福。她自己的冲击之潮（技能，唤潮之佑就并在它里面）
//! 不算一次：给自己祝福的那一下（第 8 tick 祝福挂上、动作结束时冷却才跳）不会用掉自己的祝福（[`counts`]）。
//!
//! 被动在玩家身上、每份模拟各一份；她阵亡时被动不跑，那段时间祝福不生效（照样到时消失）。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_nami.log`，每次启动游戏重写，上一次的留在 .prev.log：`SPAWN`、
//! `BLESS`（谁拿到祝福）、`TIDE`（谁的第几次命中打了谁、多少伤害），限了条数。

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use game_places::skill_scale::sk;
use mod_api_stable::*;

pub mod allies;
use allies::{Drop, Swing};

const ID: &str = "league_nami";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_nami") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 祝福（主包数据的名字，画面绑在它上面）和副本里挂的时长（英雄联盟 6 秒）、次数（3 次）。
pub const BLESS: &str = "league_nami_e_blessing";
pub const BLESS_T: usize = 360;
pub const CHARGES: usize = 3;
/// 每次命中的魔法伤害：固定值 + 娜美法强 %（英雄联盟 20 / 35 / 50 / 65 / 80 + 20%：取中间一级）。
pub const DMG: usize = 50;
pub const DMG_AP: usize = 20;
/// 每次命中的减速 % 和时长（英雄联盟 15–35% 1 秒：取主包水流的 25%）；减速 buff（主包水流的名字）。
pub const SLOW: i32 = 25;
pub const SLOW_T: usize = 60;
pub const SLOW_BUFF: &str = "league_nami_e_slow";
/// 命中时目标身上播的画面（主包普攻的水花）。
pub const HIT_VIEW: &str = "league_nami_hit";

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_NAMI_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_nami.log");
        }
    }
    PathBuf::from("league_nami.log")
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

/// 每次命中的魔法伤害（娜美的法强 `ap`）。
pub fn tide_damage(ap: usize) -> usize {
    DMG + DMG_AP * ap / 100
}

/// 冷却计数比上一 tick 跳高了：这个栏位刚用掉（跳高 5 tick 以上才算，冷却本来就在走的不算）。
pub fn used(was: usize, now: usize) -> bool {
    now > was + 5
}

/// 上一 tick 和这一 tick 的冷却（普攻、技能、技能 2、大招）：第一个刚用掉的栏位（0 普攻、1-3 技能）。
pub fn jumped(was: (usize, usize, usize, usize), now: (usize, usize, usize, usize)) -> Option<usize> {
    [used(was.0, now.0), used(was.1, now.1), used(was.2, now.2), used(was.3, now.3)].iter().position(|j| *j)
}

/// `who` 的这一栏（`slot` 0 普攻、1-3 技能）出手算不算一次祝福：她（`me`）自己的冲击之潮（技能，唤潮之佑并在里面）不算——给
/// 自己祝福的那一下不会把祝福用掉（复审第 2 条）。
pub fn counts(me: usize, who: usize, slot: usize) -> bool {
    !(who == me && slot == 1)
}

/// 祝福的次数：上一 tick 记的 (剩几次, 祝福还剩几 tick) 和这一 tick 他身上祝福还剩的 tick（`None` = 没有）。新挂上或刷新了
/// （剩的 tick 比上次多）就是满的 `CHARGES` 次。
pub fn charges_now(last: Option<(usize, usize)>, left: Option<usize>) -> Option<(usize, usize)> {
    let left = left?;
    Some(match last {
        Some((n, was)) if left <= was => (n, left),
        _ => (CHARGES, left),
    })
}

fn fpos(p: (u64, u64)) -> (f64, f64) {
    (p.0 as f64, p.1 as f64)
}

/// 他身上祝福还剩的 tick（几层取最长的），没有就是 `None`。
fn blessing_left(sim: &StableSim<'_>, id: usize) -> Option<usize> {
    let e = sim.get_entity(id)?;
    (0..e.buff_count()).filter_map(|i| e.buff_at(i)).filter(|b| b.name() == BLESS).map(|b| b.duration_tick).max()
}

/// 能挨打的敌方单位：塔、水晶不算。
fn foe_unit(e: &StableEntity<'_, '_>, team: usize) -> bool {
    e.team() != team && !e.is_tower() && !matches!(e.kind(), Some(EntityKindV1::Tower | EntityKindV1::Nexus))
}

fn tower(sim: &StableSim<'_>, id: usize) -> bool {
    sim.get_entity(id).is_some_and(|e| e.is_tower() || matches!(e.kind(), Some(EntityKindV1::Tower | EntityKindV1::Nexus)))
}

/// 她补的一下最多让目标掉多少：减免前的伤害再加一半（league_milio 的 `burn_cap`）。
fn own_cap(dealt: usize) -> usize {
    dealt + dealt / 2
}

// ===================== 被动：唤潮之佑 =====================

#[derive(Clone, Default)]
struct Tide {
    /// 这份模拟的编号（她第一次出生时取，挂在她身上给观察钩子读）。
    sim_no: u64,
    /// 她这边各玩家上一 tick 的冷却（普攻、技能、技能 2、大招）。
    last_cd: HashMap<usize, (usize, usize, usize, usize)>,
    /// 带祝福的英雄 -> (还剩几次, 祝福上一 tick 还剩几 tick)。
    blessed: HashMap<usize, (usize, usize)>,
    /// 每个带祝福的英雄正在等结果的那次出手（一人一次）；该次出手是否已出现过远程弹道（锁存）；
    /// 他上一下认过的那次掉血的 tick；最近观测到其投射物的 tick；新出手允许回溯弹道的最早 tick。
    swings: HashMap<usize, Swing>,
    ranged_swings: HashSet<usize>,
    taken: HashMap<usize, usize>,
    last_shot_tick: HashMap<usize, usize>,
    shot_floor: HashMap<usize, usize>,
    /// 敌方单位上一 tick 的 `(hp, max_hp, shield)`（有人带着祝福时才记）；最近掉的血；上一 tick 她补给每个目标的伤害（减免前）；上/本 tick 友方英雄投射物按施法者确定性归属。
    foes: HashMap<usize, (usize, usize, usize)>,
    drops: VecDeque<Drop>,
    mine: HashMap<usize, usize>,
    prev_shots: BTreeMap<usize, Vec<(f64, f64)>>,
    cur_shots: BTreeMap<usize, Vec<(f64, f64)>>,
}

impl Tide {
    fn advance_shot_floor(&mut self, ally: usize, floor: usize) {
        self.shot_floor.entry(ally).and_modify(|f| *f = (*f).max(floor)).or_insert(floor);
    }

    /// 敌方单位这一 tick 掉了多少（生命 + 护盾，她自己上一 tick 补的那一下扣掉）。
    fn track(&mut self, sim: &StableSim<'_>, team: usize, now: usize) {
        let mut cur_shots: BTreeMap<usize, Vec<(f64, f64)>> = BTreeMap::new();
        for k in 0..sim.projectile_count() {
            let Some(p) = sim.projectile_at(k) else { continue };
            // 只采集能携带祝福的友方英雄弹道，避免小兵/召唤物/防御塔弹道污染或截断施法者名单
            if !p.is_end && sim.get_entity(p.caster_id).is_some_and(|e| e.is_champion() && e.team() == team) {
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
            if c.is_alive() && c.team() == team {
                ally_champs.push((c.id(), fpos(c.pos())));
            }
        }

        let mine = std::mem::take(&mut self.mine);
        let mut foes = HashMap::new();
        for i in 0..sim.entity_count() {
            let Some(u) = sim.entity_at(i) else { continue };
            if !foe_unit(&u, team) {
                continue;
            }
            let id = u.id();
            let cur = if u.is_alive() {
                let (hp, max) = u.hp();
                (hp, max, u.shield())
            } else {
                (0, 0, 0)
            };
            if let Some(&(whp, wmax, wsh)) = self.foes.get(&id) {
                let (nhp, nmax, nsh) = cur;
                let hp_drop = if !u.is_alive() {
                    whp
                } else if nhp < whp && !(nmax < wmax && nhp == nmax) {
                    whp - nhp
                } else {
                    0
                };
                let sh_drop = wsh.saturating_sub(nsh);
                let (raw_drop, shield_only) = if hp_drop > 0 {
                    (hp_drop.saturating_add(sh_drop), false)
                } else if sh_drop > 0 {
                    (sh_drop, true)
                } else {
                    (0, false)
                };
                let amount = raw_drop.saturating_sub(own_cap(mine.get(&id).copied().unwrap_or(0)));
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
                foes.insert(id, cur);
            }
        }
        self.foes = foes;
        while self.drops.front().is_some_and(|d| d.tick + allies::KEEP < now) {
            self.drops.pop_front();
        }
    }

    fn watch(&mut self, sim: &mut StableSim<'_>, me: usize, team: usize, now: usize) {
        let mut from: HashMap<usize, (f64, f64)> = HashMap::new();
        let mut opened: Vec<(usize, Swing, bool)> = Vec::new();
        for i in 0..sim.player_count() {
            let Some(pl) = sim.player_at(i) else { continue };
            let pid = pl.id();
            let Some(c) = pl.champion() else { continue };
            if c.team() != team {
                continue;
            }
            let (ally, alive) = (c.id(), c.is_alive());
            let cd = pl.cooldowns();
            let was = cd.and_then(|cd| self.last_cd.insert(pid, cd));
            let left = if alive { blessing_left(sim, ally) } else { None };
            let last = self.blessed.get(&ally).copied();
            match charges_now(last, left) {
                Some((n, l)) => {
                    if last.is_none_or(|(_, was_left)| l > was_left) {
                        if let Some(k) = counted("bless") {
                            wlog(format!("{} BLESS #{k}: {} ({} ticks, {n} hits)", head(sim, me), who(sim, ally), l));
                        }
                    }
                    self.blessed.insert(ally, (n, l));
                }
                None => {
                    self.blessed.remove(&ally);
                }
            }
            if !alive {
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
                .is_some_and(|t| !sim.get_entity(t).is_some_and(|e| e.is_alive() && foe_unit(&e, team)))
            {
                self.swings.remove(&ally);
                self.ranged_swings.remove(&ally);
                self.advance_shot_floor(ally, now + 1);
            }
            let charges = self.blessed.get(&ally).map_or(0, |b| b.0);
            if charges == 0 || self.swings.contains_key(&ally) {
                if self.swings.contains_key(&ally) && self.cur_shots.get(&ally).is_some_and(|v| !v.is_empty()) {
                    self.ranged_swings.insert(ally);
                } else if charges == 0
                    && was.zip(cd).and_then(|(w, cur)| jumped(w, cur)).is_some()
                {
                    self.advance_shot_floor(ally, now + 1);
                }
                continue;
            }
            let (Some(was), Some(cd)) = (was, cd) else { continue };
            let Some(slot) = jumped(was, cd) else { continue };
            if !counts(me, ally, slot) {
                self.advance_shot_floor(ally, now + 1);
                continue;
            }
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
                opened.push((ally, sw, pre_shot));
            } else {
                self.advance_shot_floor(ally, now + 1);
            }
        }
        for (ally, sw, pre_shot) in opened {
            self.swings.insert(ally, sw);
            if self.cur_shots.get(&ally).is_some_and(|v| !v.is_empty()) || pre_shot {
                self.ranged_swings.insert(ally);
            } else {
                self.ranged_swings.remove(&ally);
            }
        }
        if self.swings.is_empty() {
            return;
        }
        let mut keys: Vec<usize> = self.swings.keys().copied().collect();
        keys.sort_unstable();
        let mut hits: Vec<(usize, usize, bool)> = Vec::new();
        for ally in keys {
            let sw = self.swings[&ally];
            let Some(&at) = from.get(&ally) else {
                self.swings.remove(&ally);
                self.ranged_swings.remove(&ally);
                self.advance_shot_floor(ally, now + 1);
                continue;
            };
            let foe_alive = |id: usize| sim.get_entity(id).is_some_and(|e| e.is_alive() && foe_unit(&e, team));
            let in_flight = self.ranged_swings.contains(&ally)
                || self.cur_shots.get(&ally).is_some_and(|v| !v.is_empty())
                || self.prev_shots.get(&ally).is_some_and(|v| !v.is_empty());
            if let Some((t, at_tick)) = allies::hit_of(&sw, ally, &self.drops, at, in_flight, foe_alive) {
                self.taken.insert(ally, at_tick);
                hits.push((ally, t, sw.target.is_some()));
                self.swings.remove(&ally);
                self.ranged_swings.remove(&ally);
                self.advance_shot_floor(ally, now + 1);
            } else if now > sw.until {
                self.swings.remove(&ally);
                self.ranged_swings.remove(&ally);
                self.advance_shot_floor(ally, now + 1);
            }
        }
        for (ally, foe, ordered) in hits {
            // the hit spends one blessing (the swing was opened while he had one: a blessing that ran out since still pays)
            let nth = match self.blessed.get_mut(&ally) {
                Some(b) if b.0 > 0 => {
                    b.0 -= 1;
                    let nth = CHARGES - b.0;
                    if b.0 == 0 {
                        // the third empowered hit landed: the blessing (and its picture) goes
                        sim.entity_remove_buff(ally, BLESS);
                        self.blessed.remove(&ally);
                    }
                    nth
                }
                _ => CHARGES,
            };
            self.hit(sim, me, ally, foe, nth, ordered);
        }
    }

    fn hit(&mut self, sim: &mut StableSim<'_>, me: usize, ally: usize, foe: usize, nth: usize, ordered: bool) {
        let ap = sim.get_entity(me).map_or(0, |e| e.stat().magic_power);
        let dmg = tide_damage(ap);
        let ok = sim.deal_damage_typed(me, foe, dmg, DamageTypeV1::Ap, AttackTypeV1::Skill);
        if ok {
            *self.mine.entry(foe).or_insert(0) += dmg;
        }
        let mut slow = BuffV1::timed(SLOW_BUFF, SLOW_T);
        slow.move_speed_mult = -SLOW;
        sim.entity_remove_buff(foe, SLOW_BUFF);
        sim.add_buff(foe, &slow);
        sim.play_view_effect(HIT_VIEW, me, &InputTargetV1::target(foe), 0, 0, 0);
        if let Some(k) = counted("tide") {
            wlog(format!("{} TIDE #{k}: {}'s hit {nth}/{CHARGES} on {} ({}) -> {dmg} magic, slowed {SLOW}%{}", head(sim, me),
                         who(sim, ally), who(sim, foe), if ordered { "ordered at it" } else { "guessed from the drops" },
                         if ok { "" } else { " (refused)" }));
        }
    }
}

impl StablePassive for Tide {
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
        self.blessed.clear();
        self.prev_shots.clear();
        self.cur_shots.clear();
        self.last_shot_tick.clear();
        self.shot_floor.clear();
        if let Some(k) = counted("spawn") {
            wlog(format!("{} SPAWN #{k}: the add-on's Nami (player {player}, sim {})", head(sim, me), self.sim_no));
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
        // the enemies' health only while somebody carries a blessing or a hit is still awaited
        if !self.blessed.is_empty() || !self.swings.is_empty() {
            self.track(sim, team, now);
        } else {
            self.foes.clear();
            self.drops.clear();
            self.mine.clear();
            self.prev_shots.clear();
            self.cur_shots.clear();
            for k in 0..sim.projectile_count() {
                let Some(p) = sim.projectile_at(k) else { continue };
                if !p.is_end && sim.get_entity(p.caster_id).is_some_and(|e| e.is_champion() && e.team() == team) {
                    self.last_shot_tick.insert(p.caster_id, now);
                }
            }
        }
        self.watch(sim, me, team, now);
    }

    fn on_dead(&mut self, _: &mut StableSim<'_>, _: usize) {
        self.swings.clear();
        self.ranged_swings.clear();
        self.blessed.clear();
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
        "=== {ID} v{VERSION} (Nami: Tidecaller's Blessing empowers the next {CHARGES} hits) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_passive(format!("{ID}:tide"), Tide::default());
    module.add_player_input_ai(allies::Watch::default());
    host.log(LogLevel::Info, "league_nami loaded (Tidecaller's Blessing on the blessed champion's next hits).");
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
    fn each_hit_deals_fifty_and_a_fifth_of_her_power() {
        assert_eq!(tide_damage(0), 50);
        assert_eq!(tide_damage(200), 90);
        assert_eq!(3 * tide_damage(100), 210, "three hits: 150 + 60% AP");
    }

    #[test]
    fn a_new_or_refreshed_blessing_has_three_hits() {
        assert_eq!(charges_now(None, None), None);
        assert_eq!(charges_now(None, Some(360)), Some((3, 360)), "a new blessing");
        assert_eq!(charges_now(Some((2, 300)), Some(299)), Some((2, 299)), "one used, running down");
        assert_eq!(charges_now(Some((1, 100)), Some(360)), Some((3, 360)), "blessed again: full");
        assert_eq!(charges_now(Some((2, 5)), None), None, "it ran out");
    }

    #[test]
    fn a_jump_in_a_cooldown_is_the_slot_just_used() {
        assert_eq!(jumped((0, 0, 0, 0), (60, 0, 0, 0)), Some(0));
        assert_eq!(jumped((0, 100, 0, 0), (0, 99, 0, 0)), None);
        assert_eq!(jumped((0, 0, 0, 0), (0, 420, 0, 0)), Some(1));
    }

    #[test]
    fn nami_s_own_e_spends_nothing() {
        // her Ebb and Flow (the skill slot, with E folded in) blesses her on tick 8; its cooldown jumps at the action's end
        assert!(!counts(7, 7, 1), "her own skill never counts as a blessed hit");
        assert!(counts(7, 7, 0) && counts(7, 7, 2) && counts(7, 7, 3), "her attacks, bubble and wave do");
        assert!(counts(7, 9, 1), "an ally's skill does");
    }

    #[test]
    fn a_heal_only_cast_spends_nothing_and_a_damaging_cast_does() {
        use allies::{hit_of, open, Aim, Orders};
        let foe = |_: usize| true;
        // a blessed Soraka healing an ally: ordered at a friend - no swing, no blessing spent
        let heal = Orders { skill: [None, Some((300, Aim::Friend)), None], ..Orders::default() };
        assert_eq!(open(&heal, 2, 330, |_| false, 75, 200, 0), None);
        // a cast that only arms something, nobody near losing health: nothing
        let arm = open(&Orders::default(), 3, 330, |_| false, 75, 200, 0).expect("watched");
        assert_eq!(hit_of(&arm, 7, &VecDeque::new(), (0.0, 0.0), false, foe), None);
        // a damaging attack on an enemy: its health drop spends one and takes the hit
        let atk = Orders { attack: Some((320, 4)), ..Orders::default() };
        let sw = open(&atk, 0, 330, |_| false, 90, 0, 0).expect("watched");
        let mut d = VecDeque::new();
        d.push_back(Drop {
            tick: 336,
            id: 4,
            at: (10_000.0, 0.0),
            amount: 90,
            shield_only: false,
            shot_casters: Vec::new(),
            melee_casters: Vec::new(),
            melee_snapshotted: false,
        });
        assert_eq!(hit_of(&sw, 7, &d, (0.0, 0.0), false, foe).map(|h| h.0), Some(4));
        // attacking a tower: nothing
        let tw = Orders { attack: Some((320, 55)), ..Orders::default() };
        assert_eq!(open(&tw, 0, 330, |id| id == 55, 90, 0, 0), None);
    }

    #[test]
    fn the_copy_blesses_without_the_stat_bonus_and_calls_the_passive() {
        let copy = include_str!("../override/league_nami.data_champion").replace("\r\n", "\n");
        assert!(copy.contains("\"passive_ref\": \"league_nami:tide\""), "the copy has no league_nami:tide passive");
        let marks = copy.matches(&format!("\"name\": \"{BLESS}\"")).count();
        // four in Ebb and Flow's branches (an ally first or herself, then the bounce) and the picture in view_buffs
        assert_eq!(marks, 5, "the main pack's blessing is added in {} places now: update this test / make_override.py", marks - 1);
        assert!(!copy.contains("\"attack_mult\": 15") && !copy.contains("\"magic_power_mult\": 15"), "the +15% is still there");
        assert_eq!(copy.matches(&format!("\"tick\": {BLESS_T}")).count(), 4, "every blessing lasts BLESS_T ticks");
        assert!(!copy.contains(&format!("\"name\": \"{SLOW_BUFF}\"")), "the stream still slows in data");
        assert!(copy.contains("description.league_nami_addon.skill"));
        assert!(copy.contains(&format!("\"name\": \"{HIT_VIEW}\"")), "the hit's picture is not in the copy's views");
    }

    #[test]
    fn review916b_other_ally_shot_and_in_flight_ranged_spell_do_not_false_spend_blessing() {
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
                    *out = StatV1 { attack: 100, magic_power: 0, hp: 1000, ..Default::default() };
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
                unsafe extern "C" fn add_b(s: *mut c_void, id: usize, b: *const BuffV1) {
                    if let Some(u) = m(s).units.get_mut(id) { u.6.push(*b); }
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
                    vt.add_buff = Some(add_b);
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

        // Case 1 (Item 2): Blessed ally #4 is 70k away with pending swing on Enemy #1; Ally #2's shot passes 15k from #1 while #1's shield expires.
        let mut m = Mock {
            tick: 100,
            units: vec![
                (0, 80_000, 100_000, 1000, 1000, 0, vec![]),
                (1, 170_000, 100_000, 800, 1000, 500, vec![]),
                (0, 120_000, 100_000, 1000, 1000, 0, vec![]),
                (0, 60_000, 100_000, 1000, 1000, 0, vec![]),
                (0, 100_000, 100_000, 1000, 1000, 0, vec![BuffV1::timed(BLESS, 360)]),
            ],
            players: vec![(0, 0, (0, 0, 0, 0)), (0, 2, (0, 0, 0, 0)), (0, 4, (0, 0, 0, 0))],
            projectiles: vec![ProjectileInfoV1 { caster_id: 2, x: 155_000, y: 100_000, is_end: false, ..Default::default() }],
            damage: vec![],
        };
        let mut tide = Tide::default();
        tide.blessed.insert(4, (3, 360));
        tide.swings.insert(4, Swing { jump: 100, since: 60, until: 145, target: Some(1), min: 20, attack: true });
        m.run(|sim| tide.on_update(sim, 1, 0, 0));
        m.tick = 101;
        m.units[1].5 = 200; // shield layer naturally expires 500 -> 200
        m.run(|sim| tide.on_update(sim, 1, 0, 0));
        assert!(m.damage.is_empty(), "ally #2's passing shot must NEVER spend ally #4's blessing");

        // Case 2 (Item 3): Ally #4 is 30k from Enemy #1 with an in-flight projectile 25k away; #1's shield expires -> must NOT proc!
        m.units[4].1 = 140_000;
        m.projectiles = vec![ProjectileInfoV1 { caster_id: 4, x: 145_000, y: 100_000, is_end: false, ..Default::default() }];
        m.tick = 102;
        m.units[1].5 = 100;
        m.run(|sim| tide.on_update(sim, 1, 0, 0));
        assert!(m.damage.is_empty(), "close-range in-flight projectile must NOT trigger melee distance fallback");

        // Case 3: Ally #4's own projectile arrives within 15k (x=160k) and hits shield (100 -> 20) -> spends blessing (50 dmg)!
        m.tick = 103;
        m.projectiles[0].x = 160_000;
        m.units[1].5 = 20;
        m.run(|sim| tide.on_update(sim, 1, 0, 0));
        assert_eq!(m.damage.len(), 1);
        assert_eq!(m.damage[0].3, 50, "ally #4's own arriving shot triggers Tidecaller's Blessing");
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
                    *out = StatV1 { attack: 100, magic_power: 0, hp: 1000, ..Default::default() };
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
                unsafe extern "C" fn add_b(s: *mut c_void, id: usize, b: *const BuffV1) {
                    if let Some(u) = m(s).units.get_mut(id) { u.7.push(*b); }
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
                    vt.add_buff = Some(add_b);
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

        // 1) P1 determinism: 1 blessed ranged ally + 5 non-champion (and 5 champion) sources, 128 runs -> 128/128!
        for extra_is_champ in [false, true] {
            let mut hits = 0usize;
            for _ in 0..128 {
                let mut units = vec![
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]), // #0 Nami
                    (1, true, 170_000, 100_000, 800, 1000, 500, vec![]), // #1 enemy
                ];
                let mut projs = Vec::new();
                for cid in 2..=6 {
                    units.push((0, extra_is_champ, 110_000, 100_000, 500, 500, 0, vec![]));
                    projs.push(ProjectileInfoV1 { caster_id: cid, x: 165_000, y: 100_000, is_end: false, ..Default::default() });
                }
                units.push((0, true, 100_000, 100_000, 1000, 1000, 0, vec![BuffV1::timed(BLESS, 360)]));
                projs.push(ProjectileInfoV1 { caster_id: 7, x: 165_000, y: 100_000, is_end: false, ..Default::default() });
                let mut m = Mock {
                    tick: 100,
                    units,
                    players: vec![(0, 0, (0, 0, 0, 0)), (0, 7, (0, 0, 0, 0))],
                    projectiles: projs,
                    damage: vec![],
                };
                let mut tide = Tide::default();
                tide.blessed.insert(7, (3, 360));
                tide.swings.insert(7, Swing { jump: 100, since: 60, until: 145, target: Some(1), min: 20, attack: true });
                m.run(|sim| tide.on_update(sim, 1, 0, 0));
                m.tick = 101;
                m.units[1].6 = 200;
                m.run(|sim| tide.on_update(sim, 1, 0, 0));
                if m.damage.len() == 1 && m.damage[0].3 == 50 {
                    hits += 1;
                }
            }
            assert_eq!(hits, 128, "6 sources (extra_is_champ={extra_is_champ}) must deterministically hit 128/128");
        }

        // 2) P2 blocked projectile: attacker at 30k fires at t=101, shield expires at t=103 (shot at 26k > 15k),
        // shot blocked/vanishes at t=104 -> t=105 must NOT retroactively spend blessing on t=103 shield expiry!
        let mut m = Mock {
            tick: 100,
            units: vec![
                (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),
                (1, true, 170_000, 100_000, 800, 1000, 500, vec![]),
                (0, true, 140_000, 100_000, 1000, 1000, 0, vec![BuffV1::timed(BLESS, 360)]),
            ],
            players: vec![(0, 0, (0, 0, 0, 0)), (0, 2, (0, 0, 0, 0))],
            projectiles: vec![],
            damage: vec![],
        };
        let mut tide = Tide::default();
        tide.blessed.insert(2, (3, 360));
        m.run(|sim| tide.on_update(sim, 1, 0, 0));
        m.tick = 101;
        tide.swings.insert(2, Swing { jump: 101, since: 61, until: 146, target: Some(1), min: 20, attack: true });
        m.projectiles.push(ProjectileInfoV1 { caster_id: 2, x: 144_000, y: 100_000, is_end: false, ..Default::default() });
        m.run(|sim| tide.on_update(sim, 1, 0, 0));
        m.tick = 103;
        m.units[1].6 = 200;
        m.run(|sim| tide.on_update(sim, 1, 0, 0));
        assert!(m.damage.is_empty());
        m.tick = 104;
        m.projectiles.clear();
        m.run(|sim| tide.on_update(sim, 1, 0, 0));
        assert!(m.damage.is_empty());
        m.tick = 105;
        m.run(|sim| tide.on_update(sim, 1, 0, 0));
        assert!(m.damage.is_empty(), "blocked projectile must NEVER retroactively spend blessing on old shield drop");

        // 3) P2-1 (Round 4): projectile appears at t=102, blocked/vanishes at t=103, AA CD jumps at t=103 or t=104,
        // shield naturally expires at t=105 -> must NOT spend blessing!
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
                    (1, true, 170_000, 100_000, 800, 1000, 500, vec![]),
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),
                    (0, true, 140_000, 100_000, 1000, 1000, 0, vec![BuffV1::timed(BLESS, 360)]),
                ],
                players: vec![(0, 0, (0, 0, 0, 0)), (0, 4, (0, 0, 0, 0))],
                projectiles: vec![],
                damage: vec![],
            };
            let mut tide = Tide { sim_no, ..Default::default() };
            tide.blessed.insert(4, (3, 360));
            m.run(|sim| tide.on_update(sim, 1, 0, 0)); // t=100
            m.tick = 101;
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            m.tick = 102;
            m.projectiles.push(ProjectileInfoV1 { caster_id: 4, x: 144_000, y: 100_000, is_end: false, ..Default::default() });
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            m.tick = 103;
            m.projectiles.clear();
            if cd_jump_tick == 103 {
                m.players[1].2 .0 = 60;
            }
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            m.tick = 104;
            if cd_jump_tick == 104 {
                m.players[1].2 .0 = 60;
            }
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            m.tick = 105;
            m.units[1].6 = 200; // shield expires 500 -> 200
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            assert!(
                m.damage.is_empty(),
                "cd_jump_tick={cd_jump_tick}: projectile blocked before CD jump must NOT spend blessing on t=105 shield expiry"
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
                    (1, true, 170_000, 100_000, 800, 1000, 500, vec![]),
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),
                    (0, true, 145_000, 100_000, 1000, 1000, 0, vec![BuffV1::timed(BLESS, 360)]),
                ],
                players: vec![(0, 0, (0, 0, 0, 0)), (0, 4, (0, 0, 0, 0))],
                projectiles: vec![],
                damage: vec![],
            };
            let mut tide = Tide { sim_no, ..Default::default() };
            tide.blessed.insert(4, (3, 360));
            m.run(|sim| tide.on_update(sim, 1, 0, 0)); // t=90
            m.tick = 91;
            m.projectiles.push(ProjectileInfoV1 { caster_id: 4, x: 165_000, y: 100_000, is_end: false, ..Default::default() });
            m.players[1].2 .1 = 60; // skill Q CD jumps
            m.units[1].4 = 750; // Q hits #1 for real HP -> spends charge 1/3 and settles skill swing
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            assert_eq!(m.damage.len(), 1);
            m.tick = 92;
            m.projectiles.clear();
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            allies::set_orders_for_test(
                sim_no,
                4,
                allies::Orders { attack: Some((95, 1)), moved: 0, skill: [Some((90, allies::Aim::Foe(1))), None, None] },
            );
            m.tick = 95;
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            m.tick = 96;
            m.players[1].2 .0 = 60; // melee AA CD jumps
            m.units[1].6 = 400; // melee AA hits shield
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            assert_eq!(m.damage.len(), 2, "real melee AA after settled ranged skill must still trigger blessing");
        }

        // 5) P2-2 (Round 5): dead_target_releases_slot_for_next_attack:
        // t=101 ally #4 attacks A (#1, until=146), t=103 A dies, t=137 ally #4 attacks B (#2) -> t=139 B loses 90 HP -> hits!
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
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),   // #0 Nami
                    (1, true, 170_000, 100_000, 800, 1000, 0, vec![]),   // #1 A
                    (1, true, 170_000, 120_000, 800, 1000, 0, vec![]),   // #2 B
                    (0, true, 50_000, 100_000, 1000, 1000, 0, vec![]),
                    (0, true, 130_000, 110_000, 1000, 1000, 0, vec![BuffV1::timed(BLESS, 360)]), // #4 blessed ally
                ],
                players: vec![(0, 0, (0, 0, 0, 0)), (0, 4, (0, 0, 0, 0))],
                projectiles: vec![],
                damage: vec![],
            };
            let mut tide = Tide { sim_no, ..Default::default() };
            tide.blessed.insert(4, (3, 360));
            m.run(|sim| tide.on_update(sim, 1, 0, 0)); // t=100
            m.tick = 101;
            m.players[1].2 .0 = 36; // AA CD jumps -> locks onto A (#1), until=146
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            m.tick = 103;
            m.units[1].4 = 0; // A dies!
            m.players[1].2 .0 = 34;
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            m.tick = 136;
            m.players[1].2 .0 = 0;
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            allies::set_orders_for_test(
                sim_no,
                4,
                allies::Orders { attack: Some((137, 2)), moved: 0, skill: [None; 3] },
            );
            m.tick = 137;
            m.players[1].2 .0 = 36; // new AA CD jump BEFORE old until=146
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            m.tick = 138;
            m.projectiles.push(ProjectileInfoV1 { caster_id: 4, x: 165_000, y: 120_000, is_end: false, ..Default::default() });
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            m.tick = 139;
            m.projectiles.clear();
            m.units[2].4 = 710; // B loses 90 HP
            m.run(|sim| tide.on_update(sim, 1, 0, 0));
            assert_eq!(m.damage.len(), 1, "dead target A must release swing slot so next attack on B triggers blessing");
            assert_eq!(m.damage[0].2, 2);
            assert_eq!(m.damage[0].3, 50);
        }
    }
}
