//! 洛克附加包：数据做不到、和英雄联盟不一样的地方，这里照英雄联盟做。
//!
//! `mod.override_info` 把主包的洛克换成 `override/` 里的副本（tools/kit/build_locke.py --native），`passive` 换成本包的
//! `league_locke:exorcist`：
//!
//! - **圣银穿心按已损失生命加伤害**：主包只能附带固定的魔法伤害（数据读不到当前生命）。副本给普攻打中的单位挂 3 拍
//!   `league_locke_p_hit`；本包看到它，再打它**已损失生命 `p_miss`%** 的魔法伤害。
//! - **灵焰仪式按当前生命自伤、结束时补回**：主包每秒烧最大生命的 `w_cost`%、结束时回固定的数。副本的 `league_locke_w_on`
//!   只带攻速；本包在它挂着时每 60 拍烧他**当前生命 `w_cost`%**（真实伤害），记下烧掉多少，`w_on` 没了时回其中的 `w_back`%。
//! - **万魔狱真正处决、封印留一整局**：主包用「打阈值那么多真实伤害、下一拍补回去」近似处决，封印层数死了就没。副本只给大招命中的
//!   英雄挂 `league_locke_r_mark`；本包每拍看挂着它的敌方英雄，**当前生命低于最大生命 `r_exec`%（每层封印 +`r_exec_step`%）**
//!   就处决（真实伤害打掉剩下的血；0.1.4 起选不中、受到的伤害被减到 0 的——弗拉基米尔的血池——先不处决、标记留着），
//!   在它倒下的地方放下法器（`league_locke_r_land` 的画面）；洛克走到法器 `pick_r` 以内就捡起来：
//!   封印 +1（最多 3 层，整局都在，死了也不掉），大招**剩下的冷却少 `r_cap`%**（`league_locke_r_seal` 的画面）。法器放 `r_drop`
//!   拍没人捡就消失。封印层数挂成 `league_locke_sl_<n>`（0.1.5，0 层不挂），league.dll 的技能栏层数格读它
//!   （tools/kit/stack_nums.py 的梯子规则）。
//! - **参与击杀刷新灰猎无影**：主包用一个击杀窗口（数据只能看到「被他打过的英雄的记号断了」）。副本不带窗口；本包记下每个敌方英雄
//!   最近一次被他打（普攻的 `p_hit`、Q 的 `league_locke_q_mark`、R 的 `r_mark`）的拍数，`p_win` 拍内它倒下了（谁打死的都算）
//!   就拿掉他身上的 `league_locke_e_cd`：E 立刻好。
//! - **W 期间换成 W 的样子**（`view.rs`）：他身上有 `league_locke_w_on` 时，游戏按名字播的 idle / run / hit 和数据播的
//!   attack / skill / skill2 / ult 换成洛克图里的 `w_*`（第 0 步 B 的配色：深蓝皮肤、白西装、发白光的眼镜）。
//!
//! - **走过去捡法器**（0.1.6，用户 2026-11-29：「洛克不会自动捡神器」）：法器只是本包记的一个点加一张画面，游戏的 AI 不知道
//!   地上有东西，从不往那边走（11-29 的日志：掉了 52 个只捡到 25 个，都是正好路过）。被动把每个还躺着的法器挂成他身上的
//!   `league_locke_art:<x>,<y>`（[`ART_TAG`]，每 tick 同步），AI 钩子 `league_locke:pickup`（优先级 [`PICK_PRIORITY`]）读回来：
//!   法器在 [`PICK_NEAR`] 以内不在放技能就走过去（普攻让一让），[`PICK_FAR`] 以内要身边 [`PICK_FIGHT`] 内没有敌方英雄、
//!   生命不低于 [`PICK_LOW_HP`]%；回城不插手（`game_places::pickup`）。日志 `GO PICK`。
//!
//! 数字从英雄数据的 `passive.params` 来（`make_override.py` 从参数表 P 写进去），本包不另记一份。不用全局变量，服务端预模拟和
//! 你看的那场各算各的。日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_locke.log`，每次启动游戏重写。

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use game_places::pickup::{self, Reach};
use game_places::skill_scale::sk;
use mod_api_stable::*;

pub mod view;

const ID: &str = "league_locke";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_locke") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
/// On him while Soul Ignition lasts (the data's W: its attack speed and move speed; the add-on burns and heals).
pub const W_ON: &str = "league_locke_w_on";
/// On a unit his attack hit (3 ticks): Silver Stake's missing-health part.
const P_HIT: &str = "league_locke_p_hit";
/// On a champion his nails marked (the data's Q mark, q_mark_t ticks).
const Q_MARK: &str = "league_locke_q_mark";
/// On a champion Purgatory marked (r_t ticks).
const R_MARK: &str = "league_locke_r_mark";
/// Ashen Pursuit's cooldown flag on him (the data keeps E's cooldown in it).
const E_CD: &str = "league_locke_e_cd";
/// The pictures: the artifact left where a champion was sealed, the pick-up, the E reset.
const R_LAND: &str = "league_locke_r_land";
const R_SEAL: &str = "league_locke_r_seal";
const P_RESET: &str = "league_locke_p_reset";
/// The artifact's picture plays again every LAND_EVERY ticks while it lies there.
const LAND_EVERY: usize = 60;
/// At most this many seals.
const SEALS: usize = 3;

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_LOCKE_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_locke.log");
        }
    }
    PathBuf::from("league_locke.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

pub(crate) fn wlog(msg: impl AsRef<str>) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // the file stays open (league_olaf_rage's lesson: opening it for every line stalled the simulation thread)
    let mut file = LOG_FILE.lock().unwrap_or_else(|e| e.into_inner());
    if file.is_none() {
        *file = OpenOptions::new().create(true).append(true).open(&*LOG_PATH).ok();
    }
    if let Some(f) = file.as_mut() {
        let _ = f.write_all(format!("{}\n", msg.as_ref()).as_bytes());
    }
}

/// Lets go of the log file: each load starts a fresh one (renamed to .prev.log first), the tests delete it between runs.
fn close_log() {
    *LOG_FILE.lock().unwrap_or_else(|e| e.into_inner()) = None;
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

fn name_of(sim: &StableSim<'_>, id: usize) -> String {
    sim.get_entity(id).and_then(|e| e.name()).unwrap_or_else(|| format!("#{id}"))
}

/// Logs the first 40 of a kind, then every 100th.
fn often(n: usize) -> bool {
    n <= 40 || n % 100 == 0
}

/// 0.1.6：地上还躺着的法器挂在他身上的名字（后面是坐标，[`pickup::spot_tag`]）。
pub const ART_TAG: &str = "league_locke_art:";
/// 0.1.6：捡法器的 AI 钩子排在 league_ult_press（100）之后、解锁守卫（i32::MAX）之前：替 AI 按的追击也让一让。
pub const PICK_PRIORITY: i32 = 110;
/// 0.1.6：法器这么近就走过去（普攻让一让，放技能、回城不插手）。
pub const PICK_NEAR: f64 = 40_000.0;
/// 0.1.6：这么远以内、身边 [`PICK_FIGHT`] 内没有敌方英雄、生命不低于 [`PICK_LOW_HP`]% 也走过去（法器只躺 `r_drop` 拍）。
pub const PICK_FAR: f64 = 150_000.0;
pub const PICK_FIGHT: f64 = 50_000.0;
pub const PICK_LOW_HP: usize = 25;

/// 0.1.6：捡法器的距离（大地图版的技能距离跟着乘）。
pub fn reach() -> Reach {
    Reach { near: sk(PICK_NEAR), far: sk(PICK_FAR), fight: sk(PICK_FIGHT), low_hp: PICK_LOW_HP as f64 / 100.0 }
}

// ===================== 参数 =====================

/// 主包参数表 P 里本包用到的数字（`passive.params`，build_locke.NATIVE_KEYS）。
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// 圣银穿心：再打已损失生命的这么多百分比（魔法伤害）。
    pub p_miss: usize,
    /// 灵焰仪式持续多少拍（只用来写日志；什么时候结束看 `w_on`）。
    pub w_t: usize,
    /// 灵焰仪式每秒烧当前生命的百分比，结束时补回烧掉的百分比。
    pub w_cost: usize,
    pub w_back: usize,
    /// 万魔狱的标记留多少拍（只用来写日志；看 `r_mark`）。
    pub r_t: usize,
    /// 处决线：最大生命的百分比，每层封印再加的百分比。
    pub r_exec: usize,
    pub r_exec_step: usize,
    /// 法器在地上留多少拍，走到多近能捡（距离单位）。
    pub r_drop: usize,
    pub pick_r: u64,
    /// 捡起法器时大招剩下的冷却少这么多百分比。
    pub r_cap: usize,
    /// 参与击杀的窗口：英雄被他打过以后多少拍内倒下算他的（击杀窗口，同主包）。
    pub p_win: usize,
}

impl Default for Params {
    fn default() -> Self {
        Self { p_miss: 8, w_t: 240, w_cost: 2, w_back: 70, r_t: 240, r_exec: 15, r_exec_step: 3, r_drop: 300, pick_r: 9000, r_cap: 50, p_win: 180 }
    }
}

/// `{"p_miss":8,...}` -> 参数；缺的键用默认值，认不得的键忽略。
pub fn parse_params(json: &str) -> Params {
    let mut p = Params::default();
    let body = json.trim().trim_start_matches('{').trim_end_matches('}');
    for pair in body.split(',') {
        let Some((k, v)) = pair.split_once(':') else { continue };
        let k = k.trim().trim_matches('"');
        let Ok(v) = v.trim().parse::<u64>() else { continue };
        let u = v as usize;
        match k {
            "p_miss" => p.p_miss = u,
            "w_t" => p.w_t = u,
            "w_cost" => p.w_cost = u,
            "w_back" => p.w_back = u,
            "r_t" => p.r_t = u,
            "r_exec" => p.r_exec = u,
            "r_exec_step" => p.r_exec_step = u,
            "r_drop" => p.r_drop = u,
            "pick_r" => p.pick_r = v,
            "r_cap" => p.r_cap = u,
            "p_win" => p.p_win = u,
            _ => {}
        }
    }
    p
}

// ===================== 计算 =====================

/// `pct`% of `of`, at least 1 when `of` is not 0.
pub fn share(of: usize, pct: usize) -> usize {
    if of == 0 { 0 } else { (of * pct / 100).max(1) }
}

/// Silver Stake's extra: p_miss% of the missing health.
pub fn stake(p: &Params, hp: usize, max: usize) -> usize {
    let missing = max.saturating_sub(hp);
    if missing == 0 { 0 } else { share(missing, p.p_miss) }
}

/// The stake's most on a monster (a jungle camp, an epic monster, the serpent) a hit: League caps its percent-health
/// damage against monsters; 11-04's logs had +371 on an epic monster against the +40..+70 on champions.
pub const STAKE_MONSTER_CAP: usize = 60;

/// Silver Stake's extra on a unit of `kind`: nothing on a structure (a tower, the nexus: League's on-hit spell
/// damage does not touch them), at most `STAKE_MONSTER_CAP` on a monster, `stake` on the rest.
pub fn stake_on(p: &Params, kind: Option<EntityKindV1>, hp: usize, max: usize) -> usize {
    match kind {
        Some(EntityKindV1::Tower | EntityKindV1::Nexus) => 0,
        Some(EntityKindV1::Jungle | EntityKindV1::Epic | EntityKindV1::Serpen) => stake(p, hp, max).min(STAKE_MONSTER_CAP),
        _ => stake(p, hp, max),
    }
}

/// The execute line with `seals` held: (r_exec + seals x r_exec_step)% of the maximum health.
pub fn exec_line(p: &Params, max: usize, seals: usize) -> usize {
    max * (p.r_exec + seals.min(SEALS) * p.r_exec_step) / 100
}

/// What picking the artifact up takes off the ult's remaining cooldown.
pub fn refund(p: &Params, remaining: usize) -> usize {
    remaining * p.r_cap / 100
}

/// 0.1.4: why Purgatory's execute waits on a marked champion below the line, or None (it goes): one who cannot be
/// targeted, or whose damage taken is cut to nothing - his buffs' `damaged_reduce` less `damaged_amplify` at 100 or more,
/// or `skill_damaged_reduce` (the execute is a skill's damage) at 100 or more (league_darius_ult's `damage_from`).
/// Vladimir's Sanguine Pool (invisible, damaged_reduce 100, crowd-control immune) "survived" 5 of 13 executes on 11-08 -
/// the mark taken off, no seal; waiting keeps the mark for when he comes out.
pub fn execute_held(targetable: bool, reduce: usize, amplify: usize, skill_reduce: usize) -> Option<&'static str> {
    if !targetable {
        Some("he cannot be targeted")
    } else if (100 + amplify).saturating_sub(reduce) == 0 || skill_reduce >= 100 {
        Some("he takes no damage (100% damage reduction)")
    } else {
        None
    }
}

/// `execute_held` for a champion as he stands.
fn held_now(c: &StableEntity<'_, '_>) -> Option<&'static str> {
    let (mut reduce, mut amplify, mut skill) = (0, 0, 0);
    for b in (0..c.buff_count()).filter_map(|i| c.buff_at(i)) {
        reduce += b.damaged_reduce;
        amplify += b.damaged_amplify;
        skill += b.skill_damaged_reduce;
    }
    execute_held(c.is_targetable(), reduce, amplify, skill)
}

fn dist2(a: (u64, u64), b: (u64, u64)) -> u64 {
    let dx = a.0.abs_diff(b.0);
    let dy = a.1.abs_diff(b.1);
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
}

fn has(e: &StableEntity<'_, '_>, name: &str) -> bool {
    (0..e.buff_count()).filter_map(|i| e.buff_at(i)).any(|b| named(&b, name))
}

/// 和 `b.name() == name` 一样，只是直接比原始名字字节（不是合法 UTF-8 时 name() 是空串，所以找空串时照原来比）。
fn named(b: &BuffV1, name: &str) -> bool {
    if name.is_empty() {
        return b.name().is_empty();
    }
    &b.name_buf[..b.name_len.min(b.name_buf.len())] == name.as_bytes()
}

/// 身上有没有 Locke 的三个标记（银桩、Q、R），一次读完。
fn marks(e: &StableEntity<'_, '_>) -> (bool, bool, bool) {
    let (mut p, mut q, mut r) = (false, false, false);
    for b in (0..e.buff_count()).filter_map(|i| e.buff_at(i)) {
        p |= named(&b, P_HIT);
        q |= named(&b, Q_MARK);
        r |= named(&b, R_MARK);
    }
    (p, q, r)
}

// ===================== 被动 =====================

/// An artifact on the ground: where, until when, the tick its picture plays again.
#[derive(Clone, Debug)]
struct Artifact {
    at: (u64, u64),
    until: usize,
    shown: usize,
}

/// 每个洛克一份：参数、封印、地上的法器、W 的账、每个敌方英雄最近被他打的拍数，和日志计数。
#[derive(Clone, Default)]
struct Exorcist {
    p: Params,
    /// Seals held: kept for the whole game (League: the artifact's stacks), dying does not take them.
    seals: usize,
    artifacts: Vec<Artifact>,
    /// Soul Ignition: on last tick, the next burn's tick, what it has burnt.
    w_was: bool,
    w_next: usize,
    burnt: usize,
    /// Enemy champions: (id, the last tick he touched it).
    touched: Vec<(usize, usize)>,
    /// Purgatory's executes waiting for their damage: (id, where, the tick, hp, max). The game lands damage on the next
    /// tick, so whether one died is read then (0.1.1: read at once, every execute "survived" - no artifact, no seal).
    pending: Vec<(usize, (u64, u64), usize, usize, usize)>,
    /// 0.1.4: the marked champions below the line whose execute waits now (`execute_held`): a `HELD` line once a stretch.
    held: Vec<usize>,
    n_stake: usize,
    n_burn: usize,
    n_exec: usize,
    n_pick: usize,
    /// 0.1.6：他身上挂着几个法器的标记（[`ART_TAG`]；0 时地上也没有，就不扫他的 buff）。
    tagged: usize,
    n_reset: usize,
    n_held: usize,
    /// 面板上挂着的封印数和挂在哪个身子上（复活是新的实体，buff 都没了）。
    body: Option<usize>,
    panel: Option<usize>,
}

/// 面板上的封印数：league.dll 的技能栏层数格读 `league_locke_sl_<n>`（tools/kit/stack_nums.py 的梯子规则）。
pub fn seal_name(seals: usize) -> String {
    format!("league_locke_sl_{seals}")
}

/// 0.1.4: the champions held this tick (`now`: id, why, hp, max) whose stretch is new against last tick's (`was`) - the
/// ones a `HELD` line goes for.
pub fn newly_held(was: &[usize], now: &[(usize, &'static str, usize, usize)]) -> Vec<(usize, &'static str, usize, usize)> {
    now.iter().filter(|h| !was.contains(&h.0)).copied().collect()
}

impl Exorcist {
    /// Silver Stake: every unit marked `p_hit` takes p_miss% of its missing health as magic damage.
    fn stakes(&mut self, sim: &mut StableSim<'_>, me: usize) {
        let mut hit = Vec::new();
        for i in 0..sim.entity_count() {
            let Some(u) = sim.entity_at(i) else { continue };
            if u.is_alive() && has(&u, P_HIT) {
                let (hp, max) = u.hp();
                // 0.1.3: nothing on structures, capped on monsters (11-04's logs: +142 on a tower, +371 on an epic monster)
                hit.push((u.id(), stake_on(&self.p, u.kind(), hp, max)));
            }
        }
        for (id, dmg) in hit {
            sim.entity_remove_buff(id, P_HIT);
            if dmg > 0 {
                sim.deal_damage_typed(me, id, dmg, DamageTypeV1::Ap, AttackTypeV1::BaseAttack);
            }
            self.n_stake += 1;
            if often(self.n_stake) {
                wlog(format!("{} STAKE {}: +{dmg} magic ({} in all)", head(sim, me), name_of(sim, id), self.n_stake));
            }
        }
    }

    /// Soul Ignition: w_cost% of his current health every second while `w_on` lasts, w_back% of it back at the end.
    fn ignition(&mut self, sim: &mut StableSim<'_>, me: usize, tick: usize) {
        let Some(e) = sim.get_entity(me) else { return };
        let on = has(&e, W_ON);
        let (hp, _) = e.hp();
        if on && !self.w_was {
            self.burnt = 0;
            self.w_next = tick + 60;
        }
        if on && tick >= self.w_next {
            let cost = share(hp, self.p.w_cost).min(hp.saturating_sub(1));   // the soul fire never kills him
            if cost > 0 {
                sim.deal_damage_typed(me, me, cost, DamageTypeV1::Fixed, AttackTypeV1::Skill);
                // the damage lands next tick: count what was dealt (0.1.1 read his health at once - burnt 0, healed 0)
                self.burnt += cost;
            }
            self.w_next = tick + 60;
        }
        if !on && self.w_was {
            let back = self.burnt * self.p.w_back / 100;
            if back > 0 {
                sim.heal(me, me, back);
            }
            self.n_burn += 1;
            if often(self.n_burn) {
                wlog(format!("{} IGNITION over: burnt {}, healed {back} ({} in all)", head(sim, me), self.burnt, self.n_burn));
            }
            self.burnt = 0;
        }
        self.w_was = on;
    }

    /// The enemy champions: who he touched, takedowns (E ready), Purgatory's execute and the artifacts it leaves.
    fn champions(&mut self, sim: &mut StableSim<'_>, me: usize, tick: usize) {
        let Some(e) = sim.get_entity(me) else { return };
        let (team, mine) = (e.team(), e.pos());
        let mut fallen = Vec::new();
        let mut execute = Vec::new();
        let mut held = Vec::new();
        // last tick's executes: dead now (or gone) - sealed, the artifact left where he fell
        for (id, at, t0, hp, max) in std::mem::take(&mut self.pending) {
            if t0 >= tick {
                self.pending.push((id, at, t0, hp, max));
                continue;
            }
            let dead = !sim.get_entity(id).is_some_and(|c| c.is_alive());
            if dead {
                self.artifacts.push(Artifact { at, until: tick + self.p.r_drop, shown: tick });
                fallen.push(id);
                self.touched.retain(|&(t, _)| t != id);
            }
            if often(self.n_exec) {
                wlog(format!("{} EXECUTE {} at {hp}/{max} (line {}%, {} seals): {} ({} in all)", head(sim, me),
                             name_of(sim, id), self.p.r_exec + self.seals * self.p.r_exec_step, self.seals,
                             if dead { "SEALED, the artifact left there" } else { "survived" }, self.n_exec));
            }
        }
        for i in 0..sim.champion_count() {
            let id = sim.champion_id_at(i);
            let Some(c) = sim.get_entity(id) else { continue };
            if c.team() == team {
                continue;
            }
            if !c.is_alive() {
                if let Some(k) = self.touched.iter().position(|&(t, _)| t == id) {
                    let (_, at) = self.touched.remove(k);
                    if tick <= at + self.p.p_win {
                        fallen.push(id);
                    }
                }
                continue;
            }
            // 三个标记一次读完（原来最多扫 4 遍；这中间不改他身上的 buff）
            let (p_hit, q_mark, r_mark) = marks(&c);
            if p_hit || q_mark || r_mark {
                match self.touched.iter_mut().find(|(t, _)| *t == id) {
                    Some(x) => x.1 = tick,
                    None => self.touched.push((id, tick)),
                }
            }
            if r_mark {
                let (hp, max) = c.hp();
                if hp > 0 && hp < exec_line(&self.p, max, self.seals) {
                    // 0.1.4: untargetable or taking no damage (Vladimir's pool): the execute waits, the mark stays
                    match held_now(&c) {
                        Some(why) => held.push((id, why, hp, max)),
                        None => execute.push((id, hp, max, c.pos())),
                    }
                }
            }
        }
        for (id, why, hp, max) in newly_held(&self.held, &held) {
            self.n_held += 1;
            if often(self.n_held) {
                wlog(format!("{} EXECUTE HELD {} at {hp}/{max}: {why} - it waits while his mark lasts ({} in all)",
                             head(sim, me), name_of(sim, id), self.n_held));
            }
        }
        self.held = held.iter().map(|h| h.0).collect();
        for (id, hp, max, at) in execute {
            sim.entity_remove_buff(id, R_MARK);
            // through any shield, heal or regeneration before it lands next tick (league_pyke's way): exactly his health
            // let 5 of 19 executes survive (the 2026-10-30 log)
            sim.deal_damage_typed(me, id, hp + max, DamageTypeV1::Fixed, AttackTypeV1::Skill);
            self.n_exec += 1;
            self.pending.push((id, at, tick, hp, max));
        }
        if !fallen.is_empty() && sim.get_entity(me).is_some_and(|e| e.is_alive()) {
            sim.entity_remove_buff(me, E_CD);
            sim.play_view_effect(P_RESET, me, &InputTargetV1::pos(mine.0, mine.1), 0, 0, 0);
            self.n_reset += 1;
            if often(self.n_reset) {
                let names: Vec<String> = fallen.iter().map(|&id| name_of(sim, id)).collect();
                wlog(format!("{} TAKEDOWN {}: Ashen Pursuit ready ({} in all)", head(sim, me), names.join(", "), self.n_reset));
            }
        }
    }

    /// The artifacts on the ground: their picture, the pick-up (a seal, the ult's cooldown cut), the ones left too long.
    fn artifacts(&mut self, sim: &mut StableSim<'_>, me: usize, tick: usize) {
        self.artifacts.retain(|a| tick < a.until);
        if self.artifacts.is_empty() {
            // 0.1.6：捡完、过期了，身上的标记也去掉
            if self.tagged > 0 {
                self.tagged = pickup::sync_tags(sim, me, ART_TAG, &[]);
            }
            return;
        }
        let Some(e) = sim.get_entity(me) else { return };
        let (alive, at) = (e.is_alive(), e.pos());
        let r2 = self.p.pick_r.saturating_mul(self.p.pick_r);
        let mut k = 0;
        while k < self.artifacts.len() {
            let a = self.artifacts[k].clone();
            if alive && dist2(a.at, at) <= r2 {
                self.artifacts.remove(k);
                self.seals = (self.seals + 1).min(SEALS);
                let left = sim.get_entity(me).and_then(|e| e.cooldown(SkillSlotV1::Ult)).map_or(0, |c| c.remaining);
                let cut = refund(&self.p, left);
                if cut > 0 {
                    sim.entity_reduce_cooldown(me, SkillSlotV1::Ult, cut);
                }
                sim.play_view_effect(R_SEAL, me, &InputTargetV1::pos(at.0, at.1), 0, 0, 0);
                self.n_pick += 1;
                if often(self.n_pick) {
                    wlog(format!("{} PICKUP: {} seals, the ult's cooldown {left} -> {} ({} in all)", head(sim, me),
                                 self.seals, left - cut, self.n_pick));
                }
                continue;
            }
            if tick >= a.shown {
                sim.play_view_effect(R_LAND, me, &InputTargetV1::pos(a.at.0, a.at.1), 0, 0, 0);
                self.artifacts[k].shown = tick + LAND_EVERY;
            }
            k += 1;
        }
        // 0.1.6：还躺着的挂成他身上的标记，捡法器的 AI 钩子读它（死了引擎清掉的下一 tick 补回）
        let spots: Vec<(u64, u64)> = self.artifacts.iter().map(|a| a.at).collect();
        self.tagged = pickup::sync_tags(sim, me, ART_TAG, &spots);
    }
}

impl StablePassive for Exorcist {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        let team = sim.get_entity(me).map_or(0, |e| e.team());
        // the seals and the artifacts on the ground stay (League: the seals are for the game)
        self.w_was = false;
        self.burnt = 0;
        wlog(format!("{} SPAWN: the add-on's Locke (player {player}, team {team}), {} seals, {:?}", head(sim, me),
                     self.seals, self.p));
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, me: usize) {
        let tick = sim.tick();
        // takedowns and the artifacts count while he is dead too (an assist from the fountain, an artifact waiting)
        self.champions(sim, me, tick);
        self.artifacts(sim, me, tick);
        if !sim.get_entity(me).is_some_and(|e| e.is_alive()) {
            self.w_was = false;
            self.burnt = 0;
            return;
        }
        self.stakes(sim, me);
        self.ignition(sim, me, tick);
        self.panel(sim, me);
    }
}

impl Exorcist {
    /// 面板上的数跟着封印换：只在封印变了、或者换了身子（复活）时动 buff。
    fn panel(&mut self, sim: &mut StableSim<'_>, me: usize) {
        if self.body != Some(me) {
            self.body = Some(me);
            self.panel = None;
        }
        if self.panel == Some(self.seals) {
            return;
        }
        if let Some(old) = self.panel {
            sim.entity_remove_buff(me, &seal_name(old));
        }
        if self.seals > 0 {
            sim.add_buff(me, &BuffV1::named(&seal_name(self.seals)));
        }
        self.panel = Some(self.seals);
    }
}

// ===================== 注册 =====================

/// 0.1.6 捡法器的 AI 钩子（用户 2026-11-29：「洛克不会自动捡神器」）：他身上挂着 [`ART_TAG`] 时按 [`reach`] 走过去。
#[derive(Clone, Default)]
struct Pickup {
    /// 回城中（[`pickup::still_recalling`]）：不插手。
    recalling: bool,
    /// 往哪个点走了多久（走不近就放弃那个点）。
    chase: pickup::Chase,
    n_go: usize,
}

impl StablePlayerAi for Pickup {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:pickup")
    }

    fn priority(&self) -> i32 {
        PICK_PRIORITY
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name == ID
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        self.recalling = pickup::still_recalling(self.recalling, base);
        if self.recalling {
            return None;
        }
        let player = ctx.player_id();
        let ctx_tick = ctx.tick();
        let (to, line) = {
            let sim = ctx.sim()?;
            let me = sim.get_player(player)?.champion()?;
            if !me.is_alive() {
                return None;
            }
            let spots = self.chase.open(&pickup::spots_on(&me, ART_TAG));
            if spots.is_empty() {
                return None;
            }
            let team = me.team();
            let at = (me.pos().0 as f64, me.pos().1 as f64);
            let (hp, max) = me.hp();
            let foes: Vec<(f64, f64)> = (0..sim.champion_count())
                .filter_map(|i| sim.get_entity(sim.champion_id_at(i)))
                .filter(|e| e.team() != team && e.is_alive() && e.is_targetable())
                .map(|e| (e.pos().0 as f64, e.pos().1 as f64))
                .collect();
            let to = pickup::go_pick(at, hp as f64 / max.max(1) as f64, &spots, &foes, base, &reach())?;
            let d = ((to.0 as f64 - at.0).powi(2) + (to.1 as f64 - at.1).powi(2)).sqrt();
            if !self.chase.keep_going(to, d, ctx_tick) {
                wlog(format!("{} GO PICK given up: the artifact at {to:?} stays {d:.0} away", head(&sim, me.id())));
                return None;
            }
            (to, format!("{} GO PICK: walking to the artifact at {to:?} ({} on the ground)", head(&sim, me.id()), spots.len()))
        };
        let input = InputV1::move_to(to.0, to.1);
        if !ctx.is_valid_input(&input) {
            return None;
        }
        self.n_go += 1;
        if self.n_go == 1 || self.n_go % 60 == 0 {
            wlog(format!("{line} #{}", self.n_go));
        }
        Some(input)
    }
}

/// Everything this add-on registers, into `module`: its own DLL's (`init`) or league_addons' (all add-ons in one).
pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (Silver Stake on missing health, Soul Ignition on current health, Purgatory's execute and seals, takedown resets, the W look, walking to the artifacts) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_passive(format!("{ID}:exorcist"), Exorcist::default());
    // 0.1.6：走过去捡法器
    module.add_player_input_ai(Pickup::default());
    view::install_once();
    host.log(LogLevel::Info, "league_locke loaded (Silver Stake, Soul Ignition, Purgatory's execute and seals, the W look, walking to the artifacts).");
}

#[cfg_attr(league_bundle, allow(dead_code))]
fn init(host: &StableHost) -> StableMod {
    let mut module = StableMod::new(ID);
    register(host, &mut module);
    module
}

// league_addons compiles this file as one of its modules and registers it with the others
#[cfg(not(league_bundle))]
declare_stable_mod!(init, requires = 10);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_come_from_the_champion_data() {
        let p = parse_params(r#"{"p_miss":10,"r_exec":20,"pick_r":12000,"x":1}"#);
        assert_eq!((p.p_miss, p.r_exec, p.pick_r), (10, 20, 12000));
        assert_eq!(p.w_back, Params::default().w_back);
        assert_eq!(parse_params("{}"), Params::default());
    }

    #[test]
    fn silver_stake_grows_with_missing_health() {
        let p = Params::default();
        assert_eq!(stake(&p, 1000, 1000), 0);
        assert_eq!(stake(&p, 500, 1000), 40);   // 8% of 500 missing
        assert_eq!(stake(&p, 100, 1000), 72);
        assert_eq!(stake(&p, 999, 1000), 1);
    }

    #[test]
    fn the_stake_spares_structures_and_is_capped_on_monsters() {
        // 11-04's logs: STAKE +142 on a tower, +371 on an epic monster (uncapped missing health)
        let p = Params::default();
        assert_eq!(stake_on(&p, Some(EntityKindV1::Tower), 2000, 4000), 0);
        assert_eq!(stake_on(&p, Some(EntityKindV1::Nexus), 2000, 4000), 0);
        assert_eq!(stake_on(&p, Some(EntityKindV1::Epic), 7000, 12000), STAKE_MONSTER_CAP);   // 400 before the cap
        assert_eq!(stake_on(&p, Some(EntityKindV1::Serpen), 7000, 12000), STAKE_MONSTER_CAP);
        assert_eq!(stake_on(&p, Some(EntityKindV1::Jungle), 1500, 2000), 40);                 // 40 < the cap
        assert_eq!(stake_on(&p, Some(EntityKindV1::Champion), 100, 1000), 72);
        assert_eq!(stake_on(&p, Some(EntityKindV1::Minion), 100, 1000), 72);
        assert_eq!(stake_on(&p, None, 100, 1000), 72);
    }

    #[test]
    fn the_execute_line_grows_with_the_seals_up_to_three() {
        let p = Params::default();
        assert_eq!(exec_line(&p, 2000, 0), 300);   // 15%
        assert_eq!(exec_line(&p, 2000, 2), 420);   // 21%
        assert_eq!(exec_line(&p, 2000, 3), 480);   // 24%
        assert_eq!(exec_line(&p, 2000, 9), 480);   // capped at three
    }

    /// 0.1.5：league.dll 的技能栏层数格读 `league_locke_sl_` 后面的数（tools/kit/stack_nums.py 里洛克附加包那一行的梯子）。
    #[test]
    fn seal_count_on_the_panel() {
        assert_eq!(seal_name(1), "league_locke_sl_1");
        assert_eq!(seal_name(SEALS), "league_locke_sl_3");
        assert!(seal_name(SEALS).len() <= BUFF_NAME_CAP);
    }

    #[test]
    fn the_pickup_cuts_the_remaining_cooldown() {
        let p = Params::default();
        assert_eq!(refund(&p, 3000), 1500);
        assert_eq!(refund(&p, 0), 0);
    }

    /// 0.1.4 (the 11-08 night logs: 5 of 13 EXECUTEs "survived", all on Vladimir - his Sanguine Pool, damaged_reduce 100):
    /// the execute waits on an untargetable champion or one taking no damage, and says so once a stretch.
    #[test]
    fn the_execute_waits_on_the_pool_and_the_untargetable() {
        assert_eq!(execute_held(true, 100, 0, 0), Some("he takes no damage (100% damage reduction)"), "Vladimir's pool");
        assert_eq!(execute_held(true, 150, 30, 0), Some("he takes no damage (100% damage reduction)"));
        assert_eq!(execute_held(true, 0, 0, 100), Some("he takes no damage (100% damage reduction)"), "skill damage off");
        assert_eq!(execute_held(false, 0, 0, 0), Some("he cannot be targeted"));
        // a partial cut still dies to hp + max: the execute goes
        assert_eq!(execute_held(true, 80, 0, 0), None);
        assert_eq!(execute_held(true, 100, 20, 0), None, "an amplify on top leaves 20%");
        assert_eq!(execute_held(true, 0, 0, 99), None);
        // the HELD line: once as a stretch starts, not again while it lasts, again after it ended
        let now = [(7, "he takes no damage (100% damage reduction)", 171, 2455)];
        assert_eq!(newly_held(&[], &now).len(), 1);
        assert!(newly_held(&[7], &now).is_empty(), "still in the pool: no line");
        assert_eq!(newly_held(&[3], &now)[0].0, 7);
    }

    #[test]
    fn names_are_the_data_s() {
        for n in [W_ON, P_HIT, Q_MARK, R_MARK, E_CD, R_LAND, R_SEAL, P_RESET] {
            assert!(n.starts_with("league_locke_"), "{n}");
        }
    }
}
