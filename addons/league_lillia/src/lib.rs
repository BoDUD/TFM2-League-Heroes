//! 莉莉娅附加包：被动「梦满枝」的梦尘造成真正的百分比最大生命值魔法伤害，大招「夜阑谣」的昏睡受到伤害就醒（英雄联盟的规则）。
//!
//! 主包保持纯数据：数据里能读最大生命值的只有真实伤害（`FixedAttack` 的 `target_hp_ratio`），也没有「受伤就醒」的效果，
//! 所以主包的梦尘对英雄每次造成 `d_hp`% 最大生命值的真实伤害，大招让带梦尘的英雄困倦后眩晕（打不醒）。
//! `mod.override_info` 把主包的莉莉娅换成 `override/` 里的副本（`tools/kit/build_lillia.py` 的 `build(p, native=True)`）：
//!
//! - 技能打中敌方英雄时给他挂 buff `league_lillia_dust`（`d_t` tick，再中一下刷新），取代主包的真实伤害梦尘；
//! - 本包的被动 `league_lillia:dream` 每 tick 看一次：身上有梦尘的敌方英雄，从挂上的下一 tick 起每 `d_period` tick 受到
//!   `d_hp_bp` + 每 100 法强 `d_ap_bp`（万分比）× 最大生命值的**魔法伤害**；
//! - 莉莉娅身上出现大招的标记 `league_lillia_r_go`（主包的 R 照旧加它）时，所有带梦尘的敌方英雄**困倦**（buff
//!   `league_lillia_drowsy`，减速 `r_slow`%，`r_drowsy` tick），之后**昏睡**：原生眩晕 `r_sleep` tick + buff
//!   `league_lillia_sleep`（画面）；昏睡中生命 + 护盾少了（梦尘自己那一下除外）就**醒来**：眩晕解除，受到 `r_wake` +
//!   `r_wake_ratio`% 法强的魔法伤害（`league_lillia_wake` 的画面和声音）；
//! - 数据里的「Q / W 打到昏睡者加伤」那两段在副本里拿掉了（这里对任何伤害都生效）；
//! - E（流涡种）的种子落地没打中人就往前滚，碰到敌人或地形才炸（英雄联盟的规则，[`roll`]：副本在落地 1 tick 后调本包的
//!   `league_lillia:e_roll`，本包自己发滚着的种子）。
//!
//! 梦尘自己那一下（0.1.2）：游戏 0.6.4 的 `deal_damage_typed` 只把伤害排进效果队列，打出去以后马上读生命还是原来的，下一次
//! on_update 之前才扣血。被动记下每次 on_update 打给每个目标的梦尘，下一次看昏睡者掉血时先扣掉（`own_dust`）。0.1.1 在打出去的
//! 那一 tick 前后各读一次生命，差值永远是 0，下一 tick 梦尘落下就把人叫醒了。
//!
//! 数字都从英雄数据的 `passive.params` 来（`make_override.py` 从参数表 P 写进去）。状态记在每个莉莉娅自己的被动实例里，
//! 服务端预模拟和你看的那场各算各的。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_lillia.log`，每次启动游戏重写，上一次的留在 .prev.log。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use game_places::skill_scale::sk;
use mod_api_stable::*;

pub mod roll;
/// 游戏自己的墙格（league_camille_wall 的，种子滚到墙前停下）。
#[path = "../../league_camille_wall/src/maps.rs"]
pub mod maps;

const ID: &str = "league_lillia";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_lillia") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 主包莉莉娅的名字（buff、声音、画面都以它开头）。
fn ll(x: &str) -> String {
    format!("league_lillia_{x}")
}

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_LILLIA_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_lillia.log");
        }
    }
    PathBuf::from("league_lillia.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

fn wlog(msg: impl AsRef<str>) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // the file stays open: opening and closing it for every line took 0.6 ms a line in game (15 000 lines a session,
    // about 9 s of stalls on the simulation thread, 2026-10-12, the user: 「LOL mod让游戏掉帧很严重 加载很卡」)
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

// ===================== 参数 =====================

/// 主包参数表 P 里本包用到的数字（`passive.params`，全是非负整数）。
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// 梦尘每隔多少 tick 跳一次。
    pub d_period: usize,
    /// 每跳：最大生命值的万分之 `d_hp_bp`，每 100 法强再加万分之 `d_ap_bp`。
    pub d_hp_bp: usize,
    pub d_ap_bp: usize,
    /// 困倦的 tick、减速 %，昏睡的 tick。
    pub r_drowsy: usize,
    pub r_slow: usize,
    pub r_sleep: usize,
    /// 惊醒伤害：固定值、法强 %。
    pub r_wake: usize,
    pub r_wake_ratio: usize,
    /// 主包数据里梦尘那一跳的魔法伤害（固定值、法强 %）：它不算打醒（游戏日志：睡着 20 tick 就被这一跳 6 点叫醒）。
    pub d_dmg: usize,
    pub d_ratio: usize,
    /// 梦尘挂多久（tick）；她打中一个英雄回复多少（固定值、法强 %）——滚着的种子打中人时照主包算（[`roll`]）。
    pub d_t: usize,
    pub d_heal: usize,
    pub d_heal_ratio: usize,
    /// 流涡种炸开：魔法伤害（固定值、法强 %）、减速 %、减速 tick、范围（加身体）。
    pub e_dmg: usize,
    pub e_ratio: usize,
    pub e_slow: usize,
    pub e_slow_t: usize,
    pub e_r: usize,
    /// 滚着的种子：每 tick 滚多远、碰人的半径、最远滚多远。
    pub e_roll_speed: usize,
    pub e_roll_r: usize,
    pub e_roll_len: usize,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            d_period: 45,
            d_hp_bp: 100,
            d_ap_bp: 30,
            r_drowsy: 90,
            r_slow: 40,
            r_sleep: 120,
            r_wake: 80,
            r_wake_ratio: 40,
            d_dmg: 4,
            d_ratio: 3,
            d_t: 181,
            d_heal: 12,
            d_heal_ratio: 8,
            e_dmg: 45,
            e_ratio: 40,
            e_slow: 40,
            e_slow_t: 180,
            e_r: 9000,
            e_roll_speed: 2330,
            e_roll_r: 13000,
            e_roll_len: 700000,
        }
    }
}

/// `{"d_period":45,...}` -> 参数；缺的键用默认值，认不得的键忽略。
pub fn parse_params(json: &str) -> Params {
    let mut p = Params::default();
    let body = json.trim().trim_start_matches('{').trim_end_matches('}');
    for pair in body.split(',') {
        let Some((k, v)) = pair.split_once(':') else { continue };
        let k = k.trim().trim_matches('"');
        let Ok(v) = v.trim().parse::<usize>() else { continue };
        let slot = match k {
            "d_period" => &mut p.d_period,
            "d_hp_bp" => &mut p.d_hp_bp,
            "d_ap_bp" => &mut p.d_ap_bp,
            "r_drowsy" => &mut p.r_drowsy,
            "r_slow" => &mut p.r_slow,
            "r_sleep" => &mut p.r_sleep,
            "r_wake" => &mut p.r_wake,
            "r_wake_ratio" => &mut p.r_wake_ratio,
            "d_dmg" => &mut p.d_dmg,
            "d_ratio" => &mut p.d_ratio,
            "d_t" => &mut p.d_t,
            "d_heal" => &mut p.d_heal,
            "d_heal_ratio" => &mut p.d_heal_ratio,
            "e_dmg" => &mut p.e_dmg,
            "e_ratio" => &mut p.e_ratio,
            "e_slow" => &mut p.e_slow,
            "e_slow_t" => &mut p.e_slow_t,
            "e_r" => &mut p.e_r,
            "e_roll_speed" => &mut p.e_roll_speed,
            "e_roll_r" => &mut p.e_roll_r,
            "e_roll_len" => &mut p.e_roll_len,
            _ => continue,
        };
        *slot = v;
    }
    p.d_period = p.d_period.max(1);
    p.e_roll_speed = p.e_roll_speed.max(1);
    p
}

/// 原生效果（滚着的种子）没有自己的参数：被动读到英雄数据的参数时记在这里（每个莉莉娅的副本都是同一张表，默认值就是副本里的
/// 数：单元测试 `params_are_the_copys` 核对；league_ziggs 的做法）。
static PARAMS: LazyLock<Mutex<Option<Params>>> = LazyLock::new(|| Mutex::new(None));

fn params() -> Params {
    PARAMS.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

// ===================== 计算 =====================

/// 梦尘一跳的魔法伤害（减免前），至少 1。
pub fn dust_damage(p: &Params, max_hp: usize, ap: usize) -> usize {
    let bp = p.d_hp_bp as u64 + p.d_ap_bp as u64 * ap as u64 / 100;
    ((max_hp as u64 * bp / 10_000) as usize).max(1)
}

/// 主包数据里梦尘一跳的魔法伤害（减免前）：昏睡中每 tick 少掉这么多以内不算被打。
pub fn data_dust(p: &Params, ap: usize) -> usize {
    p.d_dmg + p.d_ratio * ap / 100
}

/// 惊醒伤害（减免前）。
pub fn wake_damage(p: &Params, ap: usize) -> usize {
    p.r_wake + p.r_wake_ratio * ap / 100
}

/// 昏睡中这一 tick 被打了没有：生命 + 护盾比上一 tick 少，而且少的比梦尘自己落下的多。
pub fn was_hit(guard: usize, now: usize, own_dust: usize) -> bool {
    guard.saturating_sub(now) > own_dust
}

/// 友军近战普攻与投射物贴身受击信号窗口（大地图按 `sk` 等比放大）。
const ALLY_SHOT_NEAR: f64 = 20_000.0;
const ALLY_MELEE_REACH: f64 = 35_000.0;
const ALLY_AA_WINDOW: usize = 20;
const ALLY_PRE_SHOT_LOOKBACK: usize = 15;
const ALLY_SKILL_SHOT_GRACE: usize = 2;

fn fdist(a: (u64, u64), b: (u64, u64)) -> f64 {
    ((a.0 as f64) - (b.0 as f64)).hypot((a.1 as f64) - (b.1 as f64))
}

/// 拆分 `(hp, max_hp, shield)` 计算这一 tick 昏睡目标真实受到的伤害：
/// - 生命真降了（排除最大生命上限 buff 到期导致的 `hp == max_hp` 回落）→ 必定挨了打，连同同帧破掉的护盾计入；
/// - 生命未降、仅护盾减少时：稳定 API 仅暴露总护盾量，多层护盾中一层自然到期（如 300+200 → 200）在快照上与部分减盾不可区分，
///   因此不单靠剩余护盾 `nsh > 0` 下结论，只在观测到真实受击信号（`hit_signal`，如莉莉娅本人非梦尘攻击命中、友军投射物命中、
///   近身友军普攻冷却跳起）时才计入护盾减少量；
/// - 无真实扣血且无受击信号时（单层或多层护盾自然到期）→ 返回 0，绝不误叫醒。
pub fn sleep_loss(
    prev: (usize, usize, usize),
    now: (usize, usize, usize),
    hit_signal: bool,
) -> usize {
    let (whp, wmax, wsh) = prev;
    let (nhp, nmax, nsh) = now;
    let hp_drop = if nhp < whp && !(nmax < wmax && nhp == nmax) {
        whp - nhp
    } else {
        0
    };
    let sh_drop = wsh.saturating_sub(nsh);
    if hp_drop > 0 {
        hp_drop.saturating_add(sh_drop)
    } else if sh_drop > 0 && hit_signal {
        sh_drop
    } else {
        0
    }
}

/// 她的一跳梦尘最多让目标少多少生命 + 护盾：减免前的伤害再加一半。魔抗只会让它变小；让人多受伤害的 `damaged_amplify`
/// （主包里一层 10-15%）几个叠在一起也到不了一半。
pub fn dust_cap(dealt: usize) -> usize {
    dealt + dealt / 2
}

/// 昏睡中这一 tick 少掉多少以内不算被打：上一次 on_update 打给 `target` 的梦尘（`landed`：(目标, 减免前的伤害)，按
/// `dust_cap` 扣足），加上主包数据里梦尘那一跳 `data`。游戏 0.6.4 的 `deal_damage_typed` 只把伤害排进效果队列，下一次 on_update
/// 之前才扣血：这一次打出去的梦尘，这一次还看不到。
pub fn own_dust(landed: &[(usize, usize)], target: usize, data: usize) -> usize {
    dust_cap(landed.iter().filter(|(t, _)| *t == target).map(|(_, d)| *d).sum()) + data
}

// ===================== 被动 =====================

/// WATCH 一行的计数（每个莉莉娅一份，复活后接着数）：梦尘跳了几次、大招几次、睡着几次、醒了几次、昏睡中掉的血是她自己的
/// 梦尘几次。
pub type Tally = [usize; 5];
/// 每隔这么多 tick 看一次要不要写 WATCH。
pub const WATCH_EVERY: usize = 1800;

#[derive(Clone, Debug)]
struct Dusted {
    target: usize,
    next: usize,
}

#[derive(Clone, Debug)]
struct Sleeper {
    target: usize,
    /// 困倦结束、睡着的 tick。
    sleep_at: usize,
    asleep: bool,
    /// 睡着后到这一 tick 自己醒。
    until: usize,
    /// 上一 tick 的 `(hp, max_hp, shield)`（拆开存，避免护盾自然到期误打醒）。
    vitals: (usize, usize, usize),
    /// 莉莉娅本人刚打中目标时的有效窗口（非梦尘伤害直接打在护盾上时能正常叫醒）。
    hit_until: usize,
}

#[derive(Clone, Copy, Debug)]
struct DeferredShieldWake {
    target: usize,
    sleep_at: usize,
    loss: usize,
}

#[derive(Clone, Debug)]
struct PendingOtherDrop {
    /// 扣血当帧仍在目标附近飞行的友军投射物 `(caster_id, count_at_drop)`；下一帧若未减少则判定只是飞过，消耗该暂存近战普攻。
    near_casters: Vec<(usize, usize)>,
    /// 扣血当帧处于近战范围内并被暂时移出 `ally_aa` 隔离的近战普攻 `(ally_id, aa_until)`。
    melee_cand: (usize, usize),
    /// 若同帧存在依赖该暂存普攻的纯减盾昏睡者，则把惊醒推迟 1 tick 到弹道落地确认后再结算。
    deferred_wake: Option<DeferredShieldWake>,
}

/// 每个莉莉娅一份：参数、带梦尘的敌人、困倦 / 昏睡中的敌人、上一 tick 有没有大招标记、诊断计数。
#[derive(Clone, Default)]
struct Dream {
    p: Params,
    dusted: Vec<Dusted>,
    sleepers: Vec<Sleeper>,
    /// 上一次 on_update 打出去的梦尘：(目标, 减免前的伤害)。打出去时只是排进效果队列，下一次 on_update 之前才扣血。
    queued: Vec<(usize, usize)>,
    go_was: bool,
    /// 这一轮大招（`r_go` 在她身上的这段时间）已经困倦过的敌人。
    lulled: Vec<usize>,
    ticks: usize,
    lullabies: usize,
    sleeps: usize,
    wakes: usize,
    /// 昏睡中掉的血超过主包数据那一跳、但在她自己落下的梦尘以内（0.1.1 会在这里把人叫醒）。
    slept_through: usize,
    next_report: usize,
    /// 上一行 WATCH 写出去的计数（还没写过就是全 0）。
    watched: Tally,
    /// 同队其他玩家上一 tick 的冷却，用来感知友军近战普攻出手（辅助区分纯护盾受击与多层护盾自然到期）。
    last_ally_cd: HashMap<usize, (usize, usize, usize, usize)>,
    /// 同队其他英雄最近一次仍可用于近战判定的普攻窗口（entity_id -> until_tick）。
    ally_aa: HashMap<usize, usize>,
    /// 已确认为远程普攻的窗口（entity_id -> until_tick），用于把该次普攻在途多帧的弹道都记为已归属。
    ally_ranged_until: HashMap<usize, usize>,
    /// 同队其他英雄最近一次技能冷却跳起的 tick；当前在途弹道是否连续归属于该次技能。
    ally_skill_tick: HashMap<usize, usize>,
    ally_skill_streak: HashSet<usize>,
    /// 同队其他英雄最近一次被观测到在途弹道的 tick，以及已归属到某次技能或普攻的弹道 tick。
    ally_last_shot: HashMap<usize, usize>,
    ally_shot_consumed: HashMap<usize, usize>,
    /// 上一 tick 在场上的同队非莉莉娅投射物 `(caster_id, pos)`（投射物落点当帧已消失，需要并入本 tick 检查）。
    prev_ally_shots: Vec<(usize, (u64, u64))>,
    /// 扣血当帧附近存在未落地弹道的延迟确认项（下一 tick 验证该弹道是否落地消失，以区分飞过弹道与真实远程命中）。
    pending_other_drops: Vec<PendingOtherDrop>,
    /// 上一 tick 敌方单位的 `(hp, max_hp, pos)`（确定性顺序），用于识别友军近战普攻已命中（含致死）其他敌人并消耗该次普攻窗口。
    enemy_hp: BTreeMap<usize, (usize, usize, (u64, u64))>,
}

fn has_buff(sim: &StableSim<'_>, id: usize, name: &str) -> bool {
    sim.get_entity(id)
        .map_or(false, |e| e.any_buff(|b| b.name() == name))
}

fn vitals_of(sim: &StableSim<'_>, id: usize) -> (usize, usize, usize) {
    sim.get_entity(id).map_or((0, 0, 0), |e| {
        let (hp, max) = e.hp();
        (hp, max, e.shield())
    })
}

/// The crowd control to put back after waking `target` from this add-on's sleep: every entry but the one Stun whose
/// ticks left are nearest the sleep's own `left` (ours). The stable API can only clear every control at once
/// (`entity_clear_cc`), so waking used to wipe an ally's stun or knock-up landing with the waking hit as well (game 0.7.0
/// audit); an enemy Hypnotist's Sleep reaches add-ons as a Stun and is broken by the same hit, as the game's own rule.
pub fn kept_after_wake(ccs: &[CcV1], left: u64) -> Vec<CcV1> {
    let ours = ccs
        .iter()
        .enumerate()
        .filter(|(_, c)| c.kind == CcKindV1::Stun.code())
        .min_by_key(|(_, c)| c.tick.abs_diff(left))
        .map(|(i, _)| i);
    ccs.iter().enumerate().filter(|(i, _)| Some(*i) != ours).map(|(_, c)| *c).collect()
}

/// Wakes `target`: clears its crowd control and puts back everything but this add-on's sleep ([`kept_after_wake`]).
fn wake_from_sleep(sim: &mut StableSim<'_>, target: usize, left: u64) {
    let ccs: Vec<CcV1> = sim
        .get_entity(target)
        .map(|e| (0..e.cc_count()).filter_map(|i| e.cc_at(i)).collect())
        .unwrap_or_default();
    sim.entity_clear_cc(target);
    for c in kept_after_wake(&ccs, left) {
        sim.apply_cc(target, &c);
    }
}

impl Dream {
    fn tally(&self) -> Tally {
        [self.ticks, self.lullabies, self.sleeps, self.wakes, self.slept_through]
    }

    /// 每 `WATCH_EVERY` tick 看一次：计数和上一行 WATCH 不一样才返回它（写一行）。2026-11-03 的日志：1745 行里 1174 行是
    /// WATCH，595 行全是 0——以前每 30 秒都写一行，什么都没发生也写。
    fn watch(&mut self, tick: usize) -> Option<Tally> {
        if tick < self.next_report {
            return None;
        }
        self.next_report = tick + WATCH_EVERY;
        let now = self.tally();
        if tick == 0 || now == self.watched {
            return None;
        }
        self.watched = now;
        Some(now)
    }

    /// 梦尘：每个身上有 `league_lillia_dust` 的活着的敌方英雄按时跳伤害。返回这一 tick 打给每个目标的（减免前）：
    /// 只是排进了效果队列，下一次 on_update 之前才扣血。
    fn dust(&mut self, sim: &mut StableSim<'_>, me: usize, team: usize, ap: usize, tick: usize) -> Vec<(usize, usize)> {
        let dust = ll("dust");
        let mut now: Vec<usize> = Vec::new();
        for i in 0..sim.champion_count() {
            let id = sim.champion_id_at(i);
            let Some(e) = sim.get_entity(id) else { continue };
            if e.team() == team || !e.is_alive() {
                continue;
            }
            if has_buff(sim, id, &dust) {
                now.push(id);
            }
        }
        self.dusted.retain(|d| now.contains(&d.target));
        for id in &now {
            if !self.dusted.iter().any(|d| d.target == *id) {
                self.dusted.push(Dusted { target: *id, next: tick + 1 });
            }
        }
        let mut dealt = Vec::new();
        for d in self.dusted.iter_mut() {
            if tick < d.next {
                continue;
            }
            d.next = tick + self.p.d_period;
            let Some(max) = sim.get_entity(d.target).map(|e| e.hp().1) else { continue };
            let dmg = dust_damage(&self.p, max, ap);
            // the health read right after the call has not changed yet (0.1.1 took that difference: always 0)
            if sim.deal_damage_typed(me, d.target, dmg, DamageTypeV1::Ap, AttackTypeV1::Skill) {
                dealt.push((d.target, dmg));
            }
            self.ticks += 1;
        }
        dealt
    }

    /// 大招：标记 `r_go` 在她身上的每一 tick（主包数据挂 d_period tick，好让每个敌人的梦尘下一跳都碰上它），带梦尘、这一轮还没
    /// 困倦的敌人困倦，`r_drowsy` tick 后睡着。0.1.4（2026-11-01 日志：一局 6 次大招 5 次谁也没困倦）：以前只看标记刚出现的那一
    /// tick——R 打中的那一下先加标记（`Delayed` 0）、梦尘下一 tick 才挂上（`Delayed` 1），那一刻常常谁身上都还没有梦尘。
    fn lullaby(&mut self, sim: &mut StableSim<'_>, me: usize, tick: usize) {
        let go = has_buff(sim, me, &ll("r_go"));
        let (rising, falling) = (go && !self.go_was, !go && self.go_was);
        self.go_was = go;
        if rising {
            self.lullabies += 1;
            self.lulled.clear();
        }
        if falling && (self.lullabies <= 8 || self.lullabies % 20 == 0) {
            wlog(format!("{} LULLABY #{}: {} dusted champion(s) {:?}", head(sim, me), self.lullabies, self.lulled.len(),
                         self.lulled));
        }
        if !go {
            return;
        }
        let targets: Vec<usize> = self.dusted.iter().map(|d| d.target).filter(|t| !self.lulled.contains(t)).collect();
        for id in &targets {
            let mut b = BuffV1::timed(&ll("drowsy"), self.p.r_drowsy);
            b.move_speed_mult = -(self.p.r_slow as i32);
            sim.add_buff(*id, &b);
            sim.play_sfx(&ll("drowsy"), me, &InputTargetV1::target(*id));
            self.sleepers.retain(|s| s.target != *id);
            self.sleepers.push(Sleeper {
                target: *id,
                sleep_at: tick + self.p.r_drowsy,
                asleep: false,
                until: 0,
                vitals: (0, 0, 0),
                hit_until: 0,
            });
            self.lulled.push(*id);
        }
    }

    fn advance_shot_consumed(&mut self, cid: usize, tick: usize) {
        self.ally_shot_consumed.entry(cid).and_modify(|t| *t = (*t).max(tick)).or_insert(tick);
    }

    /// 跟踪同队非莉莉娅英雄的普攻冷却跳起，用于辅助判定纯护盾吸收的真实受击信号。
    fn track_ally_hits(&mut self, sim: &StableSim<'_>, me: usize, team: usize, tick: usize) {
        for i in 0..sim.player_count() {
            let Some(pl) = sim.player_at(i) else { continue };
            let pid = pl.id();
            let Some(c) = pl.champion() else { continue };
            if c.team() != team || c.id() == me {
                continue;
            }
            let Some(cd) = pl.cooldowns() else { continue };
            let was = self.last_ally_cd.insert(pid, cd);
            let cid = c.id();
            if !c.is_alive() {
                self.ally_aa.remove(&cid);
                self.ally_ranged_until.remove(&cid);
                self.ally_skill_tick.remove(&cid);
                self.ally_skill_streak.remove(&cid);
                self.ally_last_shot.remove(&cid);
                self.ally_shot_consumed.remove(&cid);
                continue;
            }
            if let Some(was) = was {
                if cd.1 > was.1 + 5 || cd.2 > was.2 + 5 || cd.3 > was.3 + 5 {
                    self.ally_skill_tick.insert(cid, tick);
                    // 仅认领技能冷却跳起前已发出的弹道（如动画末尾跳冷却的远程技能）；
                    // 无弹道技能不会创建 `ally_skill_streak`，因而不会错误豁免之后新发出的远程普攻弹道。
                    self.advance_shot_consumed(cid, tick);
                    if self.prev_ally_shots.iter().any(|&(c, _)| c == cid) {
                        self.ally_skill_streak.insert(cid);
                    }
                }
                // 普攻槽位冷却跳高（>5 tick）：普攻只打敌方，不会是给队友加盾/治疗；
                // 若冷却跳起前已观测到未归属任何技能或先前出手的弹道，则直接归入远程普攻，不再加入近战候选。
                if cd.0 > was.0 + 5 {
                    let consumed = self.ally_shot_consumed.get(&cid).copied().unwrap_or(0);
                    let pre_shot = self
                        .ally_last_shot
                        .get(&cid)
                        .copied()
                        .filter(|&st| st > consumed && st >= tick.saturating_sub(ALLY_PRE_SHOT_LOOKBACK));
                    if let Some(st) = pre_shot {
                        self.advance_shot_consumed(cid, st);
                        self.ally_aa.remove(&cid);
                        self.ally_ranged_until.insert(cid, tick + ALLY_AA_WINDOW);
                    } else {
                        self.ally_ranged_until.remove(&cid);
                        self.ally_aa.insert(cid, tick + ALLY_AA_WINDOW);
                    }
                }
            }
        }
        self.ally_aa.retain(|_, until| tick <= *until);
        self.ally_ranged_until.retain(|_, until| tick <= *until);
    }

    /// 困倦到点的睡着；睡着的被打了就醒（惊醒伤害），到时间自己醒。`landed`：上一次 on_update 打出去的梦尘，这时已经落下了。
    fn sleep(&mut self, sim: &mut StableSim<'_>, me: usize, team: usize, ap: usize, tick: usize, landed: &[(usize, usize)]) {
        let watch_sleep = !self.sleepers.is_empty();
        let shots_now: Vec<(usize, (u64, u64))> = (0..sim.projectile_count())
            .filter_map(|k| sim.projectile_at(k))
            .filter(|p| {
                !p.is_end
                    && p.caster_id != me
                    && sim.get_entity(p.caster_id).is_some_and(|e| e.team() == team)
            })
            .map(|p| (p.caster_id, (p.x, p.y)))
            .collect();
        let prev_shots = std::mem::replace(&mut self.prev_ally_shots, shots_now.clone());
        let mut shots = prev_shots.clone();
        shots.extend(shots_now.iter().copied());

        // 维护技能弹道连续段：只有紧随技能冷却（0..=ALLY_SKILL_SHOT_GRACE tick 内）刚诞生的弹道及其延续才归属技能；
        // 其余新弹道一律视为非技能弹道，若发生在活跃普攻内则永久移出本次近战候选，若发生在普攻冷却前则留待 pre_shot 识别。
        let prev_casters: HashSet<usize> = prev_shots.iter().map(|&(c, _)| c).collect();
        let now_casters: HashSet<usize> = shots_now.iter().map(|&(c, _)| c).collect();
        self.ally_skill_streak.retain(|cid| now_casters.contains(cid));
        for &cid in &now_casters {
            self.ally_last_shot.insert(cid, tick);
            let skill_born = !prev_casters.contains(&cid)
                && self
                    .ally_skill_tick
                    .get(&cid)
                    .is_some_and(|&kt| tick >= kt && tick <= kt + ALLY_SKILL_SHOT_GRACE);
            if skill_born || self.ally_skill_streak.contains(&cid) {
                self.ally_skill_streak.insert(cid);
                self.advance_shot_consumed(cid, tick);
            } else if let Some(until) = self.ally_aa.remove(&cid) {
                self.ally_ranged_until.insert(cid, until);
                self.advance_shot_consumed(cid, tick);
            } else if self.ally_ranged_until.get(&cid).is_some_and(|&until| tick <= until) {
                self.advance_shot_consumed(cid, tick);
            }
        }

        let shot_count = |list: &[(usize, (u64, u64))], cid: usize| list.iter().filter(|&&(c, _)| c == cid).count();

        // 先结算上一 tick 延迟确认的其他目标扣血：
        // - 若当时在目标附近的弹道本帧已减少（落地消失），确认上一帧其他目标扣血由远程造成：
        //   若同帧有纯减盾昏睡者依赖该暂存普攻，则在本帧补唤醒同一次睡眠；否则若窗口未过期且未开启新出手则归还 `ally_aa`。
        // - 若弹道仍在飞行（未减少），确认它只是飞过，暂存普攻已在上一帧移出 `ally_aa` 并同时取消对应的延迟惊醒。
        let mut deferred_wakes: Vec<DeferredShieldWake> = Vec::new();
        for pending in std::mem::take(&mut self.pending_other_drops) {
            let landed_by_shot = pending
                .near_casters
                .iter()
                .any(|&(cid, cnt_at_drop)| shot_count(&shots_now, cid) < cnt_at_drop);
            if !landed_by_shot {
                continue;
            }
            let (aid, until) = pending.melee_cand;
            let aid_fired_shot = now_casters.contains(&aid) && !self.ally_skill_streak.contains(&aid);
            if aid_fired_shot {
                if tick <= until {
                    self.ally_ranged_until.insert(aid, until);
                }
                self.advance_shot_consumed(aid, tick);
                continue;
            }
            if let Some(dw) = pending.deferred_wake {
                deferred_wakes.push(dw);
            } else if tick <= until
                && sim.get_entity(aid).is_some_and(|e| e.is_alive())
                && !self.ally_aa.contains_key(&aid)
                && !self.ally_ranged_until.get(&aid).is_some_and(|&ru| tick <= ru)
            {
                self.ally_aa.insert(aid, until);
            }
        }

        // 统计本 tick 所有敌方单位的真实生命下降（含存活→阵亡/被移除的致死击杀，用于消耗已打中其他敌人的友军单体普攻窗口）
        let prev_enemy_hp = std::mem::take(&mut self.enemy_hp);
        let mut next_enemy_hp: BTreeMap<usize, (usize, usize, (u64, u64))> = BTreeMap::new();
        let mut other_hp_drops: Vec<(usize, (u64, u64), usize)> = Vec::new();
        if watch_sleep || !self.ally_aa.is_empty() || !deferred_wakes.is_empty() {
            for (id, (whp, wmax, wpos)) in prev_enemy_hp {
                if whp == 0 {
                    continue;
                }
                match sim.get_entity(id) {
                    Some(u) if u.is_alive() => {
                        let (nhp, nmax) = u.hp();
                        if nhp < whp && !(nmax < wmax && nhp == nmax) {
                            other_hp_drops.push((id, u.pos(), whp - nhp));
                        }
                    }
                    Some(u) => {
                        // 存活转阵亡（致死伤害）：使用尸体坐标（或上一帧坐标）记录真实致死扣血
                        let pos = u.pos();
                        let pos = if pos == (0, 0) { wpos } else { pos };
                        other_hp_drops.push((id, pos, whp));
                    }
                    None => {
                        // 击杀后实体已被移除：沿用上一帧位置记录致死扣血
                        other_hp_drops.push((id, wpos, whp));
                    }
                }
            }
            for i in 0..sim.entity_count() {
                let Some(u) = sim.entity_at(i) else { continue };
                if u.team() == team || !u.is_alive() {
                    continue;
                }
                let (hp, max) = u.hp();
                next_enemy_hp.insert(u.id(), (hp, max, u.pos()));
            }
        }
        self.enemy_hp = next_enemy_hp;

        let non_skill_in_flight: HashSet<usize> = shots_now
            .iter()
            .map(|&(cid, _)| cid)
            .filter(|cid| !self.ally_skill_streak.contains(cid))
            .collect();
        let nearest_melee_aa = |ally_aa: &HashMap<usize, usize>, sim: &StableSim<'_>, pos: (u64, u64)| -> Option<(usize, usize)> {
            ally_aa
                .iter()
                .filter(|(&aid, &until)| tick <= until && !non_skill_in_flight.contains(&aid))
                .filter_map(|(&aid, &until)| {
                    let a = sim.get_entity(aid).filter(|e| e.is_alive())?;
                    let d = fdist(a.pos(), pos);
                    (d <= sk(ALLY_MELEE_REACH)).then_some((aid, until, d))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)))
                .map(|(aid, until, _)| (aid, until))
        };
        let consume_nearest_melee_aa = |ally_aa: &mut HashMap<usize, usize>, sim: &StableSim<'_>, pos: (u64, u64)| -> Option<usize> {
            let (aid, _) = nearest_melee_aa(ally_aa, sim, pos)?;
            ally_aa.remove(&aid);
            Some(aid)
        };
        // 判断 pos 处的真实扣血是否由弹道落地造成：
        // 1) 上一帧在 pos 附近且本帧已消失的弹道 → 已确认落地（不消耗近战普攻）；
        // 2) 本帧仍在 pos 附近飞行的弹道 → 延迟 1 tick 确认（下帧消失则确认为远程命中，继续飞行则判定只是飞过并消耗近战普攻）；
        // 3) 两者皆无 → 立即消耗最近的近战普攻。
        let handle_melee_consumption = |ally_aa: &mut HashMap<usize, usize>,
                                            pending: &mut Vec<PendingOtherDrop>,
                                            sim: &StableSim<'_>,
                                            pos: (u64, u64)| {
            let vanished_shot_hit = prev_shots.iter().any(|&(cid, p)| {
                fdist(p, pos) <= sk(ALLY_SHOT_NEAR) && shot_count(&shots_now, cid) < shot_count(&prev_shots, cid)
            });
            if vanished_shot_hit {
                return;
            }
            let mut active_near: Vec<(usize, usize)> = Vec::new();
            for &(cid, p) in &shots_now {
                if fdist(p, pos) <= sk(ALLY_SHOT_NEAR) && !active_near.iter().any(|&(c, _)| c == cid) {
                    active_near.push((cid, shot_count(&shots_now, cid)));
                }
            }
            if !active_near.is_empty() {
                if let Some((aid, until)) = nearest_melee_aa(ally_aa, sim, pos) {
                    // 暂时移出 ally_aa 隔离，避免同帧又被纯减盾昏睡者抢先消费；次帧按弹道是否落地决定归还或消耗
                    ally_aa.remove(&aid);
                    pending.push(PendingOtherDrop {
                        near_casters: active_near,
                        melee_cand: (aid, until),
                        deferred_wake: None,
                    });
                }
            } else {
                let _ = consume_nearest_melee_aa(ally_aa, sim, pos);
            }
        };

        let mut keep = Vec::new();
        let mut pending_shield: Vec<(Sleeper, (usize, usize, usize), (u64, u64), usize, usize)> = Vec::new();
        let mut sleeper_ids: Vec<usize> = Vec::new();
        let data = data_dust(&self.p, ap);

        // Pass 1：先处理困倦转昏睡、真实生命下降（hp_drop > 0）、莉莉娅本人命中（hit_until）以及友军投射物贴身命中；
        // 真实扣血命中时立即消耗对应的友军单体近战普攻窗口，防止同一次普攻后续误唤醒第二个仅护盾到期的目标。
        for mut s in std::mem::take(&mut self.sleepers) {
            if !sim.get_entity(s.target).map_or(false, |e| e.is_alive()) {
                continue;
            }
            if !s.asleep {
                if tick < s.sleep_at {
                    keep.push(s);
                    continue;
                }
                let cc = CcV1 { tick: self.p.r_sleep as u64, ..CcV1::default() };
                sim.apply_cc(s.target, &cc);
                sim.add_buff(s.target, &BuffV1::timed(&ll("sleep"), self.p.r_sleep));
                sim.play_sfx(&ll("sleep"), me, &InputTargetV1::target(s.target));
                s.asleep = true;
                s.until = tick + self.p.r_sleep;
                s.vitals = vitals_of(sim, s.target);
                self.sleeps += 1;
                keep.push(s);
                continue;
            }
            sleeper_ids.push(s.target);
            let now = vitals_of(sim, s.target);
            let own = own_dust(landed, s.target, data);
            let pos = sim.get_entity(s.target).map_or((0, 0), |e| e.pos());
            let (whp, wmax, wsh) = s.vitals;
            let (nhp, nmax, nsh) = now;
            let hp_drop = if nhp < whp && !(nmax < wmax && nhp == nmax) { whp - nhp } else { 0 };
            let sh_drop = wsh.saturating_sub(nsh);
            let ally_shot_hit = shots.iter().any(|&(_, p)| fdist(p, pos) <= sk(ALLY_SHOT_NEAR));
            let direct_signal = tick <= s.hit_until || ally_shot_hit;
            let loss = sleep_loss(s.vitals, now, direct_signal);

            // 延迟惊醒属于上一帧。本帧的扣血只有超出梦尘可解释的部分，才可能消耗新的友军普攻。
            if hp_drop > 0 && loss > own && tick > s.hit_until {
                handle_melee_consumption(&mut self.ally_aa, &mut self.pending_other_drops, sim, pos);
            }

            // 若上一帧依赖暂存近战普攻的纯减盾惊醒在本帧获得弹道落地确认，且目标仍存活并处于同一次睡眠，则补唤醒一次
            if let Some(dw_idx) = deferred_wakes
                .iter()
                .position(|dw| dw.target == s.target && dw.sleep_at == s.sleep_at)
            {
                let dw = deferred_wakes.remove(dw_idx);
                self.wake_sleeper(sim, me, ap, tick, &s, dw.loss);
                continue;
            }

            if hp_drop == 0 && sh_drop > 0 && !direct_signal {
                // 纯护盾下降且无直接信号：延后到 Pass 2，在真实扣血消耗完友军单体普攻后再判定
                pending_shield.push((s, now, pos, own, data));
                continue;
            }

            if loss > own {
                self.wake_sleeper(sim, me, ap, tick, &s, loss);
                continue;
            }
            if loss > data {
                self.note_slept_through(sim, me, tick, &s, loss, own);
            }
            if tick >= s.until {
                continue;
            }
            s.vitals = now;
            keep.push(s);
        }

        // 若有非昏睡（或已阵亡）敌方单位本 tick 的扣血超过莉莉娅自身梦尘，且不是由友军已落地投射物造成，才消耗或暂存对应友军的单体近战普攻；
        // 先处理附近无在途弹道的明确近战扣血，再处理需要次帧确认弹道的扣血，避免歧义扣血抢走明确近战的归属。
        let mut ambiguous_other_drops: Vec<(u64, u64)> = Vec::new();
        for (eid, epos, hp_drop) in other_hp_drops {
            if !sleeper_ids.contains(&eid) {
                let data_allow = if has_buff(sim, eid, &ll("dust")) { data } else { 0 };
                let dust_allow = own_dust(landed, eid, data_allow);
                if hp_drop > dust_allow {
                    let has_active_near = shots_now.iter().any(|&(_, p)| fdist(p, epos) <= sk(ALLY_SHOT_NEAR));
                    if has_active_near {
                        ambiguous_other_drops.push(epos);
                    } else {
                        handle_melee_consumption(&mut self.ally_aa, &mut self.pending_other_drops, sim, epos);
                    }
                }
            }
        }
        for epos in ambiguous_other_drops {
            handle_melee_consumption(&mut self.ally_aa, &mut self.pending_other_drops, sim, epos);
        }

        // Pass 2：先用无争议的 `ally_aa` 1 对 1 匹配纯减盾目标；
        // 若无争议普攻不足且存在同帧被暂存隔离的近战普攻，则把该纯减盾惊醒推迟 1 tick 到次帧弹道落地确认后再结算。
        for (mut s, now, pos, own, data) in pending_shield {
            let mut woke = false;
            let sh_loss = sleep_loss(s.vitals, now, true);
            if sh_loss > own {
                if consume_nearest_melee_aa(&mut self.ally_aa, sim, pos).is_some() {
                    self.wake_sleeper(sim, me, ap, tick, &s, sh_loss);
                    woke = true;
                } else if let Some(idx) = self
                    .pending_other_drops
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.deferred_wake.is_none())
                    .filter_map(|(idx, p)| {
                        let (aid, until) = p.melee_cand;
                        if tick > until || non_skill_in_flight.contains(&aid) {
                            return None;
                        }
                        let a = sim.get_entity(aid).filter(|e| e.is_alive())?;
                        let d = fdist(a.pos(), pos);
                        (d <= sk(ALLY_MELEE_REACH)).then_some((idx, aid, d))
                    })
                    .min_by(|a, b| a.2.total_cmp(&b.2).then(a.1.cmp(&b.1)))
                    .map(|(idx, _, _)| idx)
                {
                    self.pending_other_drops[idx].deferred_wake = Some(DeferredShieldWake {
                        target: s.target,
                        sleep_at: s.sleep_at,
                        loss: sh_loss,
                    });
                }
            }
            if woke {
                continue;
            }
            let loss = sleep_loss(s.vitals, now, false);
            if loss > data {
                self.note_slept_through(sim, me, tick, &s, loss, own);
            }
            if tick >= s.until {
                continue;
            }
            s.vitals = now;
            keep.push(s);
        }
        self.sleepers = keep;
    }

    fn wake_sleeper(&mut self, sim: &mut StableSim<'_>, me: usize, ap: usize, tick: usize, s: &Sleeper, loss: usize) {
        wake_from_sleep(sim, s.target, s.until.saturating_sub(tick) as u64);
        sim.entity_remove_buff(s.target, &ll("sleep"));
        let at = InputTargetV1::target(s.target);
        sim.play_view_effect(&ll("wake"), me, &at, 0, 0, 0);
        sim.play_sfx(&ll("wake"), me, &at);
        let dmg = wake_damage(&self.p, ap);
        sim.deal_damage_typed(me, s.target, dmg, DamageTypeV1::Ap, AttackTypeV1::Skill);
        self.wakes += 1;
        if self.wakes <= 8 || self.wakes % 20 == 0 {
            wlog(format!(
                "{} WAKE #{}: #{} hit for {} while asleep ({} ticks left) -> {dmg} magic",
                head(sim, me),
                self.wakes,
                s.target,
                loss,
                s.until.saturating_sub(tick)
            ));
        }
    }

    fn note_slept_through(&mut self, sim: &StableSim<'_>, me: usize, tick: usize, s: &Sleeper, loss: usize, own: usize) {
        // her own dust landing: 0.1.1 woke them here
        self.slept_through += 1;
        if self.slept_through <= 8 || self.slept_through % 20 == 0 {
            wlog(format!(
                "{} SLEEPS ON #{}: #{} lost {} while asleep, her own dust landing (up to {own}) ({} ticks left)",
                head(sim, me),
                self.slept_through,
                s.target,
                loss,
                s.until.saturating_sub(tick)
            ));
        }
    }
}

impl StablePassive for Dream {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
        *PARAMS.lock().unwrap_or_else(|e| e.into_inner()) = Some(self.p.clone());
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        self.go_was = false;
        self.lulled.clear();
        self.ally_aa.clear();
        self.ally_ranged_until.clear();
        self.ally_skill_tick.clear();
        self.ally_skill_streak.clear();
        self.ally_last_shot.clear();
        self.ally_shot_consumed.clear();
        self.prev_ally_shots.clear();
        self.pending_other_drops.clear();
        self.enemy_hp.clear();
        let team = sim.get_entity(me).map_or(0, |e| e.team());
        wlog(format!("{} SPAWN: the add-on's Lillia (player {player}, team {team}), {:?}", head(sim, me), self.p));
    }

    fn on_attack(&mut self, sim: &mut StableSim<'_>, _: usize, me: usize, target: usize, damage: &mut usize) {
        if *damage == 0 {
            return;
        }
        let ap = sim.get_entity(me).map_or(0, |e| e.stat().magic_power);
        let own = own_dust(&self.queued, target, data_dust(&self.p, ap));
        if *damage > own {
            let now = sim.tick();
            for s in &mut self.sleepers {
                if s.asleep && s.target == target {
                    s.hit_until = now + 2;
                }
            }
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, me: usize) {
        // the dust dealt on the last update has landed by now (the host only queues it: game 0.6.4)
        let landed = std::mem::take(&mut self.queued);
        let Some(e) = sim.get_entity(me) else { return };
        let team = e.team();
        let ap = e.stat().magic_power;
        let tick = sim.tick();
        // the dust and the sleepers go on after her death (League's do); only a living Lillia starts a lullaby
        self.queued = self.dust(sim, me, team, ap, tick);
        if sim.get_entity(me).map_or(false, |e| e.is_alive()) {
            self.lullaby(sim, me, tick);
        }
        self.track_ally_hits(sim, me, team, tick);
        self.sleep(sim, me, team, ap, tick, &landed);
        if let Some([ticks, lullabies, sleeps, wakes, slept_through]) = self.watch(tick) {
            wlog(format!(
                "{} WATCH: dust ticks {ticks}, lullabies {lullabies}, sleeps {sleeps}, wakes {wakes}, slept through her dust {slept_through}",
                head(sim, me)
            ));
        }
    }
}

// ===================== 注册 =====================

/// Everything this add-on registers, into `module`: its own DLL's (`init`) or league_addons' (all add-ons in one).
pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (Lillia's Dream Dust as % max-health magic, a sleep that breaks on damage, Swirlseed rolling on to an enemy or a wall) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_passive(format!("{ID}:dream"), Dream::default());
    roll::register(module);
    host.log(LogLevel::Info, "league_lillia v1 loaded (Lillia's Dream Dust magic damage, a sleep that breaks on damage, Swirlseed's roll).");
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
    fn waking_keeps_every_other_control() {
        let stun = |t: u64| CcV1::stun(t);
        let mut up = CcV1::of_kind(CcKindV1::Airborne, 40);
        up.tick = 40;
        // our sleep has 90 ticks left; an ally's stun (30) and a knock-up (40) landed with the waking hit
        let kept = kept_after_wake(&[stun(30), stun(90), up], 90);
        assert_eq!(kept.iter().map(|c| (c.kind, c.tick)).collect::<Vec<_>>(),
                   vec![(CcKindV1::Stun.code(), 30), (CcKindV1::Airborne.code(), 40)]);
        // nothing but ours: nothing to put back; no Stun at all (already gone): everything back
        assert!(kept_after_wake(&[stun(89)], 90).is_empty());
        assert_eq!(kept_after_wake(&[up], 90).len(), 1);
    }

    #[test]
    fn params_come_from_the_champion_data() {
        let p = parse_params(
            r#"{"d_period":30,"d_hp_bp":120,"d_ap_bp":20,"r_drowsy":60,"r_slow":30,"r_sleep":90,"r_wake":50,"r_wake_ratio":20,"d_dmg":5,"d_ratio":4,"x":1}"#,
        );
        let want = Params {
            d_period: 30,
            d_hp_bp: 120,
            d_ap_bp: 20,
            r_drowsy: 60,
            r_slow: 30,
            r_sleep: 90,
            r_wake: 50,
            r_wake_ratio: 20,
            d_dmg: 5,
            d_ratio: 4,
            ..Params::default()
        };
        assert_eq!(p, want);
        assert_eq!(parse_params("{}"), Params::default());
        assert_eq!(parse_params(r#"{"d_period":0}"#).d_period, 1);
        assert_eq!(parse_params(r#"{"e_roll_speed":0,"e_r":7000}"#), Params { e_roll_speed: 1, e_r: 7000, ..Params::default() });
    }

    #[test]
    fn params_are_the_copys() {
        // the roll's effects read these before any configure: the copy's numbers are the defaults
        let copy = include_str!("../override/league_lillia.data_champion").replace("\r\n", "\n");
        let at = copy.find("\"passive_ref\": \"league_lillia:dream\"").expect("the passive in the copy");
        let body = &copy[at..];
        let json = &body[body.find('{').unwrap()..=body.find('}').unwrap()];
        assert_eq!(parse_params(json), Params::default(), "{json}");
        for k in ["d_t", "d_heal", "e_dmg", "e_slow_t", "e_r", "e_roll_speed", "e_roll_r", "e_roll_len"] {
            assert!(json.contains(&format!("\"{k}\"")), "{k} in the copy's params");
        }
    }

    #[test]
    fn the_copy_hands_an_unhit_landing_to_the_roll() {
        let copy = include_str!("../override/league_lillia.data_champion").replace("\r\n", "\n");
        let main = include_str!("../../../league/champion/league_lillia.data_champion").replace("\r\n", "\n");
        assert_eq!(copy.matches("\"effect_ref\": \"league_lillia:e_roll\"").count(), 1, "E's landing calls the roll once");
        assert!(!main.contains("league_lillia:e_roll"), "the main pack stays data only");
        let e = &copy[copy.find("\n  \"skill2\": {").unwrap()..copy.find("\n  \"ult\": {").unwrap()];
        let land = e.find("\"name\": \"league_lillia_e_land\"").expect("the landing's picture");
        let gate = e[land..].find("\"buff_name\": \"league_lillia_e_hit\"").expect("the roll asks whether the landing hit") + land;
        let call = e.find("league_lillia:e_roll").unwrap();
        assert!(land < gate && gate < call, "landing picture, then the hit check, then the roll");
        // both pictures of the rolling seed are the copy's, on the main pack's sheet
        for (name, tag) in [(roll::ROLL, "e_roll"), (roll::ROLL_L, "e_roll_l")] {
            let v = &copy[copy.find(&format!("\"name\": \"{name}\"")).expect(name)..];
            let v = &v[..v.find('}').unwrap()];
            assert!(v.contains(&format!("\"tag\": \"{tag}\"")) && v.contains("league_lillia_fx"), "{name}: {v}");
        }
        let fanim = include_str!("../../../league/effects/league_lillia_fx#anim.fanim");
        for tag in ["e_roll", "e_roll_l", "hd_e_roll", "hd_e_roll_l"] {
            assert!(fanim.contains(&format!("\"{tag}\":")), "{tag} on league_lillia_fx");
        }
    }

    #[test]
    fn dust_is_a_share_of_max_health_growing_with_ap() {
        let p = Params::default();
        assert_eq!(dust_damage(&p, 2000, 0), 20); // 1%
        assert_eq!(dust_damage(&p, 2000, 100), 26); // 1.3%
        assert_eq!(dust_damage(&p, 50, 0), 1); // at least 1
        assert_eq!(wake_damage(&p, 150), 140);
    }

    #[test]
    fn only_damage_beyond_her_own_dust_wakes() {
        assert!(!was_hit(1000, 1000, 0)); // nothing happened
        assert!(!was_hit(1000, 1010, 0)); // healed
        assert!(!was_hit(1000, 980, 20)); // her dust only
        assert!(was_hit(1000, 979, 20)); // her dust and one more point
        assert!(was_hit(1000, 900, 0)); // a hit (or a shield broken: guard counts the shield)
    }

    #[test]
    fn the_data_dust_tick_does_not_wake() {
        let p = Params::default();
        let allow = data_dust(&p, 60); // 4 + 3% of 60 AP
        assert_eq!(allow, 5);
        assert!(!was_hit(1000, 994, 1 + allow)); // the game log's 6: dust only
        assert!(was_hit(1000, 950, 1 + allow)); // a real hit
    }

    #[test]
    fn the_dust_cap_takes_half_again() {
        assert_eq!(dust_cap(0), 0);
        assert_eq!(dust_cap(1), 1);
        assert_eq!(dust_cap(20), 30);
        assert_eq!(dust_cap(27), 40);
        // only that target's dust counts (summed, were there ever two)
        assert_eq!(own_dust(&[(7, 20), (8, 50), (7, 6)], 7, 5), dust_cap(26) + 5);
    }

    #[test]
    fn her_dust_landing_does_not_wake() {
        // the 10-17 game log (0.1.1): 202 of 491 wakes were for at most 30, 192 of them within one dust period (45
        // ticks) of falling asleep; a wake damage of 131 = 80 + 40% of 127 ability power
        let p = Params::default();
        let ap = 127;
        let dust = dust_damage(&p, 2000, ap);
        assert_eq!(dust, 27); // 1.38% of 2000
        let data = data_dust(&p, ap);
        assert_eq!(data, 7);
        let landed = [(7, dust)];
        // the dust as it lands: magic resistance shrinks it, damaged_amplify grows it
        for drop in [21, 27, 35, 40] {
            assert!(was_hit(1500, 1500 - drop, data), "0.1.1 woke them for {drop}");
            assert!(!was_hit(1500, 1500 - drop, own_dust(&landed, 7, data)), "{drop} is her own dust");
        }
        // with the data dust's own run on the same tick: still hers
        assert!(!was_hit(1500, 1500 - 40 - data, own_dust(&landed, 7, data)));
        // a real hit landing with it wakes them
        assert!(was_hit(1500, 1500 - 21 - 60, own_dust(&landed, 7, data)));
        // her dust went to somebody else, or none was dealt on the last update: only the data dust's run is spared
        assert_eq!(own_dust(&[(8, dust)], 7, data), data);
        assert_eq!(own_dust(&[], 7, data), data);
    }

    #[test]
    fn the_dust_dealt_the_tick_after_the_sleep_lands_on_the_next() {
        // the log's commonest wake (115 of 491 lines, two ticks into the sleep): R fired on the hit that first dusted
        // them, so the dust runs at +1, +46, +91 and the sleep starts at +90; the +91 run is only queued and lands before
        // the +92 update, where 0.1.1 saw a drop of nothing it had dealt that tick
        let p = Params::default();
        let (ap, max, mr_cut) = (127, 2000, 22);
        let data = data_dust(&p, ap);
        let mut hp: usize = 1500;
        let mut queued: Vec<(usize, usize)> = Vec::new();
        let mut guard: Option<usize> = None;
        let (mut woke_011, mut woke) = (false, false);
        for tick in 90..=95 {
            // the host lands what the last update queued, then calls this update
            for &(_, dmg) in &queued {
                hp -= dmg * (100 - mr_cut) / 100;
            }
            let landed = std::mem::take(&mut queued);
            if tick == 91 {
                queued.push((7, dust_damage(&p, max, ap)));
            }
            if let Some(g) = guard {
                woke_011 |= was_hit(g, hp, data);
                woke |= was_hit(g, hp, own_dust(&landed, 7, data));
            }
            guard = Some(hp); // the guard taken when they fell asleep (+90), then every update
        }
        assert_eq!(hp, 1500 - 21);
        assert!(woke_011 && !woke);
    }

    #[test]
    fn watch_is_written_only_when_a_count_changed() {
        let mut d = Dream::default();
        assert_eq!(d.watch(0), None, "the start");
        assert_eq!(d.watch(WATCH_EVERY), None, "nothing happened: no all-zero line");
        d.ticks = 5;
        assert_eq!(d.watch(WATCH_EVERY + 200), None, "not yet time");
        assert_eq!(d.watch(2 * WATCH_EVERY), Some([5, 0, 0, 0, 0]));
        assert_eq!(d.watch(3 * WATCH_EVERY), None, "the same counts again");
        d.lullabies = 1;
        d.sleeps = 1;
        d.slept_through = 2;
        // a respawn later than the next look: the look comes at once, then every WATCH_EVERY from there
        assert_eq!(d.watch(4 * WATCH_EVERY + 619), Some([5, 1, 1, 0, 2]));
        d.wakes = 1;
        assert_eq!(d.watch(5 * WATCH_EVERY), None, "not yet time");
        assert_eq!(d.watch(5 * WATCH_EVERY + 619), Some([5, 1, 1, 1, 2]));
    }

    #[test]
    fn buff_names_fit() {
        for x in ["dust", "drowsy", "sleep", "r_go", "wake", "e_slow", "d_on", "e_boom", "e_roll_l"] {
            assert!(ll(x).len() <= BUFF_NAME_CAP);
        }
    }

    #[test]
    fn shield_and_max_hp_expiry_do_not_wake_sleeper() {
        // Single shield natural expiry (200 -> 0, hp unchanged, no hit signal) => 0 loss (does NOT wake!)
        assert_eq!(sleep_loss((800, 1000, 200), (800, 1000, 0), false), 0);
        // Stacked shield layer expiry (300 + 200 -> 200, hp unchanged, no hit signal) => 0 loss (does NOT wake!)
        assert_eq!(sleep_loss((800, 1000, 500), (800, 1000, 200), false), 0);
        // Max-HP buff expiry clamping hp == max_hp => 0 loss
        assert_eq!(sleep_loss((1200, 1200, 0), (1000, 1000, 0), false), 0);
        // Corroborated partial hit into shield (500 -> 200 with real hit signal) => 300 damage wakes sleeper
        assert_eq!(sleep_loss((800, 1000, 500), (800, 1000, 200), true), 300);
        // Corroborated hit breaking shield to 0 => 200 damage wakes sleeper
        assert_eq!(sleep_loss((800, 1000, 200), (800, 1000, 0), true), 200);
        // Real HP loss + shield break (even without hit signal) => combined damage wakes sleeper
        assert_eq!(sleep_loss((800, 1000, 100), (700, 1000, 0), false), 200);
    }

    // Minimal shield-layered mock world to test Dream::on_update end-to-end with stacked shields (300 + 200 -> 200).
    mod shield_mock {
        use super::*;
        use std::ffi::c_void;
        use std::mem::{size_of, zeroed};

        #[derive(Clone)]
        pub struct Unit {
            pub team: usize,
            pub x: u64,
            pub y: u64,
            pub hp: usize,
            pub max: usize,
            pub ap: usize,
            pub shields: Vec<(usize, usize)>, // (amount, ticks_left)
            pub buffs: Vec<BuffV1>,
            pub ccs: Vec<CcV1>,
        }

        #[derive(Default)]
        pub struct Sim {
            pub tick: usize,
            pub units: Vec<Unit>,
            pub players: Vec<(usize, usize, (usize, usize, usize, usize))>, // (team, champ_id, cds)
            pub projectiles: Vec<ProjectileInfoV1>,
            pub damage: Vec<(usize, usize, usize, usize, u32)>,
        }

        impl Sim {
            pub fn step(&mut self) {
                self.tick += 1;
                for u in &mut self.units {
                    for s in &mut u.shields {
                        s.1 = s.1.saturating_sub(1);
                    }
                    u.shields.retain(|s| s.0 > 0 && s.1 > 0);
                }
            }

            pub fn run<R>(&mut self, f: impl FnOnce(&mut StableSim<'_>) -> R) -> R {
                unsafe fn r<'a>(s: *const c_void) -> &'a Sim { &*(s as *const Sim) }
                unsafe fn m<'a>(s: *mut c_void) -> &'a mut Sim { &mut *(s as *mut Sim) }
                unsafe extern "C" fn tick(s: *const c_void) -> usize { r(s).tick }
                unsafe extern "C" fn entity_count(s: *const c_void) -> usize { r(s).units.len() }
                unsafe extern "C" fn champ_id_at(s: *const c_void, i: usize) -> usize {
                    if i < r(s).units.len() { i } else { usize::MAX }
                }
                unsafe extern "C" fn entity_at(s: *const c_void, i: usize) -> EntityHandleV1 {
                    if i < r(s).units.len() { EntityHandleV1::from_id(i) } else { EntityHandleV1::NULL }
                }
                unsafe extern "C" fn entity_valid(s: *const c_void, h: EntityHandleV1) -> bool {
                    h.id().is_some_and(|i| i < r(s).units.len())
                }
                unsafe extern "C" fn entity_alive(s: *const c_void, h: EntityHandleV1) -> bool {
                    h.id().and_then(|i| r(s).units.get(i)).is_some_and(|u| u.hp > 0)
                }
                unsafe extern "C" fn entity_champ(_: *const c_void, _: EntityHandleV1) -> bool { true }
                unsafe extern "C" fn entity_team(s: *const c_void, h: EntityHandleV1) -> usize {
                    h.id().and_then(|i| r(s).units.get(i)).map_or(0, |u| u.team)
                }
                unsafe extern "C" fn entity_hp(s: *const c_void, h: EntityHandleV1, cur: *mut usize, max: *mut usize) -> bool {
                    let Some(u) = h.id().and_then(|i| r(s).units.get(i)) else { return false };
                    *cur = u.hp;
                    *max = u.max;
                    true
                }
                unsafe extern "C" fn entity_shield(s: *const c_void, h: EntityHandleV1) -> usize {
                    h.id().and_then(|i| r(s).units.get(i))
                        .map_or(0, |u| u.shields.iter().map(|s| s.0).sum())
                }
                unsafe extern "C" fn entity_pos(s: *const c_void, h: EntityHandleV1, x: *mut u64, y: *mut u64) -> bool {
                    let Some(u) = h.id().and_then(|i| r(s).units.get(i)) else { return false };
                    *x = u.x;
                    *y = u.y;
                    true
                }
                unsafe extern "C" fn entity_stat(s: *const c_void, h: EntityHandleV1, out: *mut StatV1) -> bool {
                    let Some(u) = h.id().and_then(|i| r(s).units.get(i)) else { return false };
                    *out = StatV1 { hp: u.max, magic_power: u.ap, ..Default::default() };
                    true
                }
                unsafe extern "C" fn entity_buff_count(s: *const c_void, h: EntityHandleV1) -> usize {
                    h.id().and_then(|i| r(s).units.get(i)).map_or(0, |u| u.buffs.len())
                }
                unsafe extern "C" fn entity_buff_at(s: *const c_void, h: EntityHandleV1, idx: usize, out: *mut BuffV1) -> bool {
                    let Some(b) = h.id().and_then(|i| r(s).units.get(i)).and_then(|u| u.buffs.get(idx)) else {
                        return false;
                    };
                    *out = *b;
                    true
                }
                unsafe extern "C" fn entity_cc_count(s: *const c_void, h: EntityHandleV1) -> usize {
                    h.id().and_then(|i| r(s).units.get(i)).map_or(0, |u| u.ccs.len())
                }
                unsafe extern "C" fn entity_cc_at(s: *const c_void, h: EntityHandleV1, idx: usize, out: *mut CcV1) -> bool {
                    let Some(c) = h.id().and_then(|i| r(s).units.get(i)).and_then(|u| u.ccs.get(idx)) else {
                        return false;
                    };
                    *out = *c;
                    true
                }
                unsafe extern "C" fn add_buff(s: *mut c_void, id: usize, b: *const BuffV1) {
                    if let Some(u) = m(s).units.get_mut(id) { u.buffs.push(*b); }
                }
                unsafe extern "C" fn remove_buff(s: *mut c_void, h: EntityHandleV1, ptr: *const u8, len: usize) -> usize {
                    let name = std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap_or("");
                    let Some(u) = h.id().and_then(|i| m(s).units.get_mut(i)) else { return 0 };
                    let n = u.buffs.len();
                    u.buffs.retain(|b| b.name() != name);
                    n - u.buffs.len()
                }
                unsafe extern "C" fn apply_cc(s: *mut c_void, id: usize, cc: *const CcV1) {
                    if let Some(u) = m(s).units.get_mut(id) { u.ccs.push(*cc); }
                }
                unsafe extern "C" fn clear_cc(s: *mut c_void, h: EntityHandleV1) -> usize {
                    let Some(u) = h.id().and_then(|i| m(s).units.get_mut(i)) else { return 0 };
                    let n = u.ccs.len();
                    u.ccs.clear();
                    n
                }
                unsafe extern "C" fn deal_damage_typed(s: *mut c_void, a: usize, t: usize, amt: usize, dt: u32, _: u32) -> bool {
                    let sim = m(s);
                    sim.damage.push((sim.tick, a, t, amt, dt));
                    true
                }
                unsafe extern "C" fn player_count(s: *const c_void) -> usize { r(s).players.len() }
                unsafe extern "C" fn player_at(s: *const c_void, i: usize) -> PlayerHandleV1 {
                    if i < r(s).players.len() { PlayerHandleV1::from_id(i) } else { PlayerHandleV1::NULL }
                }
                unsafe extern "C" fn player_valid(s: *const c_void, h: PlayerHandleV1) -> bool {
                    h.id().is_some_and(|i| i < r(s).players.len())
                }
                unsafe extern "C" fn player_champ(s: *const c_void, h: PlayerHandleV1) -> EntityHandleV1 {
                    h.id().and_then(|i| r(s).players.get(i))
                        .map_or(EntityHandleV1::NULL, |p| EntityHandleV1::from_id(p.1))
                }
                unsafe extern "C" fn player_cds(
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
                unsafe extern "C" fn proj_count(s: *const c_void) -> usize { r(s).projectiles.len() }
                unsafe extern "C" fn proj_at(s: *const c_void, i: usize) -> ProjectileHandleV1 {
                    if i < r(s).projectiles.len() {
                        ProjectileHandleV1::from_id(i)
                    } else {
                        ProjectileHandleV1::NULL
                    }
                }
                unsafe extern "C" fn proj_valid(s: *const c_void, h: ProjectileHandleV1) -> bool {
                    h.id().is_some_and(|i| i < r(s).projectiles.len())
                }
                unsafe extern "C" fn proj_info(s: *const c_void, h: ProjectileHandleV1, out: *mut ProjectileInfoV1) -> bool {
                    let Some(p) = h.id().and_then(|i| r(s).projectiles.get(i)) else { return false };
                    *out = *p;
                    true
                }
                unsafe {
                    let mut vt: SimVtableV1 = zeroed();
                    vt.size = size_of::<SimVtableV1>();
                    vt.tick = Some(tick);
                    vt.entity_count = Some(entity_count);
                    vt.entity_at = Some(entity_at);
                    vt.champion_count = Some(entity_count);
                    vt.champion_id_at = Some(champ_id_at);
                    vt.entity_is_valid = Some(entity_valid);
                    vt.entity_is_alive = Some(entity_alive);
                    vt.entity_is_champion = Some(entity_champ);
                    vt.entity_team = Some(entity_team);
                    vt.entity_hp = Some(entity_hp);
                    vt.entity_shield = Some(entity_shield);
                    vt.entity_pos = Some(entity_pos);
                    vt.entity_stat = Some(entity_stat);
                    vt.entity_buff_count = Some(entity_buff_count);
                    vt.entity_buff_at = Some(entity_buff_at);
                    vt.entity_cc_count = Some(entity_cc_count);
                    vt.entity_cc_at = Some(entity_cc_at);
                    vt.add_buff = Some(add_buff);
                    vt.entity_remove_buff = Some(remove_buff);
                    vt.apply_cc = Some(apply_cc);
                    vt.entity_clear_cc = Some(clear_cc);
                    vt.deal_damage_typed = Some(deal_damage_typed);
                    vt.player_count = Some(player_count);
                    vt.player_at = Some(player_at);
                    vt.player_is_valid = Some(player_valid);
                    vt.player_champion = Some(player_champ);
                    vt.player_cooldowns = Some(player_cds);
                    vt.projectile_count = Some(proj_count);
                    vt.projectile_at = Some(proj_at);
                    vt.projectile_is_valid = Some(proj_valid);
                    vt.projectile_info = Some(proj_info);
                    let mut raw: SimCtxV1 = zeroed();
                    raw.size = size_of::<SimCtxV1>();
                    raw.state = self as *mut Sim as *mut c_void;
                    raw.sim = &vt;
                    let mut stable = StableSim::from_raw(&mut raw).expect("sim");
                    f(&mut stable)
                }
            }
        }
    }

    #[test]
    fn review916_stacked_shield_layer_expiry_does_not_wake_sleeper() {
        use shield_mock::{Sim, Unit};

        // Scenario 1: Sleeper has two stacked shields (300 expiring at +3t, 200 lasting 50t), hp = 800, 0 AP, NO attacks.
        // Total shield drops 500 -> 200 when the 300 layer naturally expires -> must NOT wake!
        let mut s = Sim {
            tick: 100,
            units: vec![
                Unit { team: 0, x: 100_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                Unit {
                    team: 1,
                    x: 160_000,
                    y: 100_000,
                    hp: 800,
                    max: 1000,
                    ap: 0,
                    shields: vec![(300, 3), (200, 50)],
                    buffs: vec![],
                    ccs: vec![],
                },
            ],
            players: vec![(0, 0, (0, 0, 0, 0))],
            ..Default::default()
        };
        let mut dream = Dream::default();
        dream.sleepers.push(Sleeper {
            target: 1,
            sleep_at: 100,
            asleep: false,
            until: 0,
            vitals: (0, 0, 0),
            hit_until: 0,
        });

        // Tick 100: enemy falls asleep with vitals (800, 1000, 500)
        s.run(|sim| dream.on_update(sim, 1, 0, 0));
        assert_eq!(dream.sleeps, 1);
        assert_eq!(dream.wakes, 0);

        // Advance 5 ticks: 300 shield layer naturally expires at tick 103 (500 -> 200), hp stays 800, no attacks
        for _ in 0..5 {
            s.step();
            s.run(|sim| dream.on_update(sim, 1, 0, 0));
        }
        assert_eq!(s.units[1].shields.iter().map(|x| x.0).sum::<usize>(), 200);
        assert_eq!(dream.wakes, 0, "natural expiry of one layer in stacked shields (500 -> 200) must NOT wake sleeper");
        assert!(s.damage.is_empty(), "no wake damage dealt on shield expiry");

        // Scenario 2: Lillia's own non-dust hit lands into remaining 200 shield (200 -> 100) -> MUST wake!
        let mut dmg = 100usize;
        s.run(|sim| dream.on_attack(sim, 0, 0, 1, &mut dmg));
        s.units[1].shields[0].0 = 100;
        s.step();
        s.run(|sim| dream.on_update(sim, 1, 0, 0));
        assert_eq!(dream.wakes, 1, "real Lillia attack into shield must wake sleeper");
        assert!(s.damage.iter().any(|&(_, _, t, d, _)| t == 1 && d == 80), "base wake damage = 80");

        // Scenario 3: Melee ally auto-attack cooldown jumps within reach while sleeper's shield drops 500 -> 200 -> MUST wake!
        let mut s2 = Sim {
            tick: 200,
            units: vec![
                Unit { team: 0, x: 100_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                Unit {
                    team: 1,
                    x: 160_000,
                    y: 100_000,
                    hp: 800,
                    max: 1000,
                    ap: 0,
                    shields: vec![(300, 50), (200, 50)],
                    buffs: vec![],
                    ccs: vec![],
                },
                Unit { team: 0, x: 150_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
            ],
            players: vec![(0, 0, (0, 0, 0, 0)), (0, 2, (0, 0, 0, 0))],
            ..Default::default()
        };
        let mut dream2 = Dream::default();
        dream2.sleepers.push(Sleeper { target: 1, sleep_at: 200, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
        s2.run(|sim| dream2.on_update(sim, 1, 0, 0));
        // Next tick: melee ally #2 attacks (cd.0 jumps 0 -> 60) and hits shield 500 -> 200
        s2.step();
        s2.players[1].2 .0 = 60;
        s2.units[1].shields[0].0 = 0;
        s2.run(|sim| dream2.on_update(sim, 1, 0, 0));
        assert_eq!(dream2.wakes, 1, "melee ally AA hitting shielded sleeper must wake it");
        assert!(s2.damage.iter().any(|&(_, _, t, d, _)| t == 1 && d == 80));

        // Scenario 4: Ranged ally projectile lands near sleeper while shield drops 500 -> 200 -> MUST wake!
        let mut s3 = Sim {
            tick: 300,
            units: vec![
                Unit { team: 0, x: 100_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                Unit {
                    team: 1,
                    x: 160_000,
                    y: 100_000,
                    hp: 800,
                    max: 1000,
                    ap: 0,
                    shields: vec![(300, 50), (200, 50)],
                    buffs: vec![],
                    ccs: vec![],
                },
                Unit { team: 0, x: 240_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
            ],
            players: vec![(0, 0, (0, 0, 0, 0)), (0, 2, (0, 0, 0, 0))],
            projectiles: vec![ProjectileInfoV1 {
                caster_id: 2,
                x: 165_000,
                y: 100_000,
                is_end: false,
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut dream3 = Dream::default();
        dream3.sleepers.push(Sleeper { target: 1, sleep_at: 300, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
        s3.run(|sim| dream3.on_update(sim, 1, 0, 0));
        // Projectile is right beside sleeper on tick 301, then lands & vanishes on tick 302 as shield drops 500 -> 200
        s3.step();
        s3.run(|sim| dream3.on_update(sim, 1, 0, 0));
        assert_eq!(dream3.wakes, 0);
        s3.projectiles.clear();
        s3.units[1].shields[0].0 = 0;
        s3.step();
        s3.run(|sim| dream3.on_update(sim, 1, 0, 0));
        assert_eq!(dream3.wakes, 1, "ranged ally projectile hitting shielded sleeper must wake it");
    }

    #[test]
    fn review916b_ally_aa_hitting_b_does_not_wake_shield_expiring_a() {
        use shield_mock::{Sim, Unit};

        // Tick 100: A (#1, shields 300+200, hp=800) and B (#2, hp=1000) both fall asleep; melee ally #3 is within 35k of both.
        let mut s = Sim {
            tick: 100,
            units: vec![
                Unit { team: 0, x: 100_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                Unit {
                    team: 1,
                    x: 160_000,
                    y: 100_000,
                    hp: 800,
                    max: 1000,
                    ap: 0,
                    shields: vec![(300, 3), (200, 50)],
                    buffs: vec![],
                    ccs: vec![],
                },
                Unit { team: 1, x: 145_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                Unit { team: 0, x: 150_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
            ],
            players: vec![(0, 0, (0, 0, 0, 0)), (0, 3, (0, 0, 0, 0))],
            ..Default::default()
        };
        let mut dream = Dream::default();
        dream.sleepers.push(Sleeper { target: 1, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
        dream.sleepers.push(Sleeper { target: 2, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
        s.run(|sim| dream.on_update(sim, 1, 0, 0));
        assert_eq!(dream.sleeps, 2);

        // Tick 101: Ally #3 auto-attacks B ONLY (cd.0 jumps 0 -> 60, B hp 1000 -> 910). B wakes for 80 dmg, consuming #3's AA!
        s.step();
        s.players[1].2 .0 = 60;
        s.units[2].hp = 910;
        s.run(|sim| dream.on_update(sim, 1, 0, 0));
        assert_eq!(dream.wakes, 1);
        assert_eq!(s.damage.iter().filter(|d| d.2 == 2 && d.3 == 80).count(), 1, "B wakes once");
        assert_eq!(s.damage.iter().filter(|d| d.2 == 1).count(), 0, "A stays asleep at tick 101");

        // Tick 102..104: A's 300 shield layer naturally expires at tick 103 (500 -> 200, hp=800). Must NOT wake A!
        for _ in 0..3 {
            s.step();
            s.run(|sim| dream.on_update(sim, 1, 0, 0));
        }
        assert_eq!(dream.wakes, 1, "ally AA consumed by B must NEVER wake A when A's shield expires");
        assert_eq!(s.damage.iter().filter(|d| d.2 == 1).count(), 0, "A receives 0 wake damage");

        // Control: real AoE HP hit hitting BOTH sleepers still wakes both!
        let mut s2 = Sim {
            tick: 200,
            units: vec![
                Unit { team: 0, x: 100_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                Unit { team: 1, x: 160_000, y: 100_000, hp: 800, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                Unit { team: 1, x: 145_000, y: 100_000, hp: 800, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
            ],
            players: vec![(0, 0, (0, 0, 0, 0))],
            ..Default::default()
        };
        let mut dream2 = Dream::default();
        dream2.sleepers.push(Sleeper { target: 1, sleep_at: 200, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
        dream2.sleepers.push(Sleeper { target: 2, sleep_at: 200, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
        s2.run(|sim| dream2.on_update(sim, 1, 0, 0));
        s2.step();
        s2.units[1].hp = 700;
        s2.units[2].hp = 700;
        s2.run(|sim| dream2.on_update(sim, 1, 0, 0));
        assert_eq!(dream2.wakes, 2, "real AoE HP hit wakes both sleepers");
    }

    #[test]
    fn review916c_lethal_b_and_first_frame_nonlethal_b_do_not_wake_a() {
        use shield_mock::{Sim, Unit};

        let make_sim = || Sim {
            tick: 100,
            units: vec![
                Unit { team: 0, x: 100_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                Unit {
                    team: 1,
                    x: 160_000,
                    y: 100_000,
                    hp: 800,
                    max: 1000,
                    ap: 0,
                    shields: vec![(300, 3), (200, 50)],
                    buffs: vec![],
                    ccs: vec![],
                },
                // Non-sleeping B (#2) with 100 HP
                Unit { team: 1, x: 145_000, y: 100_000, hp: 100, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                // Melee ally (#3) within 35k of both A and B
                Unit { team: 0, x: 150_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
            ],
            players: vec![(0, 0, (0, 0, 0, 0)), (0, 3, (0, 0, 0, 0))],
            ..Default::default()
        };

        // Case 1 (lethal_b_does_not_wake_a): A sleeps at t=100; t=102 ally KILLS B (hp 100 -> 0); t=103 A's 300 shield expires -> A stays asleep!
        let mut s1 = make_sim();
        let mut d1 = Dream::default();
        d1.sleepers.push(Sleeper { target: 1, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
        s1.run(|sim| d1.on_update(sim, 1, 0, 0));
        s1.step(); // t=101
        s1.run(|sim| d1.on_update(sim, 1, 0, 0));
        s1.step(); // t=102: ally kills B
        s1.players[1].2 .0 = 60;
        s1.units[2].hp = 0;
        s1.run(|sim| d1.on_update(sim, 1, 0, 0));
        s1.step(); // t=103: A's 300 shield expires (500 -> 200)
        s1.run(|sim| d1.on_update(sim, 1, 0, 0));
        assert_eq!(d1.wakes, 0, "lethal AA on B must consume ally AA and NOT wake shield-expiring A");
        assert!(s1.damage.is_empty());

        // Case 2 (first_frame_nonlethal_b_does_not_wake_a): A enters sleep at t=100; VERY NEXT FRAME t=101 ally hits B (100 -> 10); t=103 A's shield expires!
        let mut s2 = make_sim();
        let mut d2 = Dream::default();
        d2.sleepers.push(Sleeper { target: 1, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
        s2.run(|sim| d2.on_update(sim, 1, 0, 0)); // t=100: A transitions to asleep, baseline for B must be captured here!
        s2.step(); // t=101: ally hits B (100 -> 10)
        s2.players[1].2 .0 = 60;
        s2.units[2].hp = 10;
        s2.run(|sim| d2.on_update(sim, 1, 0, 0));
        s2.step(); // t=102
        s2.run(|sim| d2.on_update(sim, 1, 0, 0));
        s2.step(); // t=103: A's 300 shield expires (500 -> 200)
        s2.run(|sim| d2.on_update(sim, 1, 0, 0));
        assert_eq!(d2.wakes, 0, "first-frame hit on B after A sleeps must consume ally AA and NOT wake A");
        assert!(s2.damage.is_empty());
    }

    #[test]
    fn review916c_own_dust_on_b_does_not_steal_real_melee_on_a() {
        use shield_mock::{Sim, Unit};

        // Both control (B without dust) and dusted B (dust() queues 10 dmg on B at t=101, which lands at t=102)
        // must wake sleeping A when melee ally #3 hits A's shield for 100 at t=102!
        for b_dusted in [false, true] {
            let b_buffs = if b_dusted { vec![BuffV1::timed(&ll("dust"), 180)] } else { vec![] };
            let mut s = Sim {
                tick: 100,
                units: vec![
                    Unit { team: 0, x: 100_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                    Unit {
                        team: 1,
                        x: 160_000,
                        y: 100_000,
                        hp: 800,
                        max: 1000,
                        ap: 0,
                        shields: vec![(500, 50)],
                        buffs: vec![],
                        ccs: vec![],
                    },
                    Unit { team: 1, x: 145_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: b_buffs, ccs: vec![] },
                    Unit { team: 0, x: 150_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                ],
                players: vec![(0, 0, (0, 0, 0, 0)), (0, 3, (0, 0, 0, 0))],
                ..Default::default()
            };
            let mut dream = Dream::default();
            dream.sleepers.push(Sleeper { target: 1, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
            // t=100: A falls asleep; dust() registers B with next = 101
            s.run(|sim| dream.on_update(sim, 1, 0, 0));
            // t=101: dust() deals & queues 10 magic damage on B (1% of 1000 max HP)
            s.step();
            s.run(|sim| dream.on_update(sim, 1, 0, 0));
            // Simulate host applying the queued dust damage before t=102 update
            let queued_on_b: usize = s.damage.iter().filter(|d| d.0 == 101 && d.2 == 2).map(|d| d.3).sum();
            if b_dusted {
                assert_eq!(queued_on_b, 10, "dust() must queue 10 magic damage on B at t=101");
                s.units[2].hp -= queued_on_b;
            }
            // t=102: melee ally #3 hits A's shield (500 -> 400) on the exact tick B's 10 dust lands!
            s.step();
            s.players[1].2 .0 = 60;
            s.units[1].shields[0].0 = 400;
            s.run(|sim| dream.on_update(sim, 1, 0, 0));
            assert_eq!(dream.wakes, 1, "b_dusted={b_dusted}: Lillia's own dust on B must NEVER steal melee ally AA on A");
            assert!(
                s.damage.iter().any(|&(_, _, t, d, _)| t == 1 && d == 80),
                "b_dusted={b_dusted}: A must receive 80 wake damage"
            );
        }
    }

    #[test]
    fn review916d_ranged_aa_never_reused_as_melee_on_a() {
        use shield_mock::{Sim, Unit};

        // Geometry: Ally #3 at (150k, 100k), sleeping A (#1) at (125k, 100k) (dist 25k),
        // sleeping B (#2) at (175k, 100k) (dist 25k); A and B are 50k apart.
        let make_sim = || Sim {
            tick: 100,
            units: vec![
                Unit { team: 0, x: 50_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                Unit {
                    team: 1,
                    x: 125_000,
                    y: 100_000,
                    hp: 800,
                    max: 1000,
                    ap: 0,
                    shields: vec![(300, 5), (200, 50)], // 300 layer expires at t=105
                    buffs: vec![],
                    ccs: vec![],
                },
                Unit { team: 1, x: 175_000, y: 100_000, hp: 800, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                Unit { team: 0, x: 150_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
            ],
            players: vec![(0, 0, (0, 0, 0, 0)), (0, 3, (0, 0, 0, 0))],
            ..Default::default()
        };

        // 1) ranged_b_sleeper_should_not_wake_a:
        // t=101 ranged AA CD jumps, t=102 shot near B (x=170k, 45k from A), t=103 B loses 90 HP & wakes (80 dmg),
        // t=105 A's 300 shield naturally expires -> A must stay asleep!
        {
            let mut s = make_sim();
            let mut d = Dream::default();
            d.sleepers.push(Sleeper { target: 1, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
            d.sleepers.push(Sleeper { target: 2, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
            s.run(|sim| d.on_update(sim, 1, 0, 0)); // t=100
            s.step(); // t=101: ally #3 ranged AA CD jumps
            s.players[1].2 .0 = 60;
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=102: shot approaches B (far from A)
            s.projectiles.push(ProjectileInfoV1 { caster_id: 3, x: 170_000, y: 100_000, is_end: false, ..Default::default() });
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=103: shot lands on B (hp 800 -> 710) and vanishes
            s.projectiles.clear();
            s.units[2].hp = 710;
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            assert_eq!(d.wakes, 1);
            assert!(s.damage.iter().any(|&(_, _, t, dmg, _)| t == 2 && dmg == 80));
            s.step(); // t=104
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=105: A's 300 shield naturally expires (500 -> 200)
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            assert_eq!(d.wakes, 1, "ranged AA that woke B must NOT later wake shield-expiring A");
            assert!(s.damage.iter().all(|&(_, _, t, _, _)| t != 1), "A must receive 0 wake damage");
        }

        // 2) ranged_blocked_should_not_become_melee_on_a:
        // t=101 ranged AA CD jumps, t=102 shot flies toward B, t=103 shot blocked (hits nobody), t=105 A's shield expires -> 0 wakes!
        {
            let mut s = make_sim();
            let mut d = Dream::default();
            d.sleepers.push(Sleeper { target: 1, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
            d.sleepers.push(Sleeper { target: 2, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
            s.run(|sim| d.on_update(sim, 1, 0, 0)); // t=100
            s.step(); // t=101
            s.players[1].2 .0 = 60;
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=102
            s.projectiles.push(ProjectileInfoV1 { caster_id: 3, x: 165_000, y: 100_000, is_end: false, ..Default::default() });
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=103: blocked
            s.projectiles.clear();
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=104
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=105: A's 300 shield expires
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            assert_eq!(d.wakes, 0, "blocked ranged AA must NEVER turn into melee hit on shield-expiring A");
            assert!(s.damage.is_empty());
        }

        // 3) Control: melee ally casts ranged Q (cd.1 jumps at t=101, shot at t=101..102), then real melee AA (cd.0 jumps at t=103) hits A's shield at t=104 -> wakes A!
        {
            let mut s = make_sim();
            s.units[1].shields = vec![(500, 50)];
            let mut d = Dream::default();
            d.sleepers.push(Sleeper { target: 1, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
            s.run(|sim| d.on_update(sim, 1, 0, 0)); // t=100
            s.step(); // t=101: skill Q CD jumps + Q projectile far from A
            s.players[1].2 .1 = 60;
            s.projectiles.push(ProjectileInfoV1 { caster_id: 3, x: 170_000, y: 100_000, is_end: false, ..Default::default() });
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=102: Q projectile vanishes
            s.projectiles.clear();
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=103: real melee AA CD jumps
            s.players[1].2 .0 = 60;
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=104: real melee AA hits A's shield (500 -> 400)
            s.units[1].shields[0].0 = 400;
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            assert_eq!(d.wakes, 1, "real melee AA after ranged skill Q must still wake shielded A");
            assert!(s.damage.iter().any(|&(_, _, t, dmg, _)| t == 1 && dmg == 80));
        }

        // 4) Control: real ranged AA hitting A's shield (shot within 20k of A) still wakes A!
        {
            let mut s = make_sim();
            s.units[1].shields = vec![(500, 50)];
            let mut d = Dream::default();
            d.sleepers.push(Sleeper { target: 1, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
            s.run(|sim| d.on_update(sim, 1, 0, 0)); // t=100
            s.step(); // t=101: ranged AA CD jumps
            s.players[1].2 .0 = 60;
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=102: shot arrives near A (x=135k, dist 10k) and hits A's shield (500 -> 400)
            s.projectiles.push(ProjectileInfoV1 { caster_id: 3, x: 135_000, y: 100_000, is_end: false, ..Default::default() });
            s.units[1].shields[0].0 = 400;
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            assert_eq!(d.wakes, 1, "real ranged AA into A's shield must still wake A via ally_shot_hit");
            assert!(s.damage.iter().any(|&(_, _, t, dmg, _)| t == 1 && dmg == 80));
        }
    }

    #[test]
    fn deferred_wake_only_consumes_another_melee_hit_for_damage_beyond_dust() {
        use shield_mock::{Sim, Unit};

        // A (#1) 的惊醒延迟到 t=104。此时另一名友军 (#6) 能打到 A 和 C (#5)。
        // A 只掉梦尘伤害时，普攻属于 C；若 A 还吃了普攻，C 只是在同帧自然掉盾。
        let unit = |team, x| Unit {
            team, x, y: 100_000, hp: 800, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![],
        };
        for (dust, hit_a_again) in [(false, false), (true, false), (true, true)] {
            let mut s = Sim {
                tick: 100,
                units: vec![
                    unit(0, 50_000), unit(1, 160_000), unit(0, 135_000), unit(1, 110_000),
                    unit(0, 90_000), unit(1, 190_000), unit(0, 175_000),
                ],
                players: [0, 2, 4, 6].map(|id| (0, id, (0, 0, 0, 0))).to_vec(),
                ..Default::default()
            };
            s.units[1].shields.push((100, 50));
            s.units[5].shields.push((100, if hit_a_again { 4 } else { 50 }));
            let mut d = Dream::default();
            for target in [1, 5] {
                d.sleepers.push(Sleeper { target, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
            }
            if dust {
                s.units[1].buffs.push(BuffV1::timed(&ll("dust"), 90));
                d.dusted.push(Dusted { target: 1, next: 103 });
            }
            for t in 100..=106 {
                match t {
                    101 => {
                        s.players[1].2.0 = 60;
                        s.players[2].2.0 = 60;
                    }
                    102 => s.projectiles.push(ProjectileInfoV1 {
                        caster_id: 4, x: 110_000, y: 100_000, ..Default::default()
                    }),
                    103 => {
                        s.units[3].hp -= 90; // B 被弹道命中，下一帧弹道才消失
                        s.units[1].shields.clear(); // A 被 #2 近战打掉盾
                    }
                    104 => {
                        assert_eq!(d.wakes, 0);
                        s.projectiles.clear();
                        if dust {
                            assert_eq!(d.queued, vec![(1, 10)]);
                            s.units[1].hp -= d.queued[0].1;
                        }
                        s.players[3].2.0 = 60;
                        if hit_a_again {
                            s.units[1].hp -= 90;
                        } else {
                            s.units[5].shields.clear();
                        }
                    }
                    _ => {}
                }
                s.run(|sim| d.on_update(sim, 1, 0, 0));
                s.step();
            }
            let mut wakes: Vec<_> = s.damage.iter().filter(|x| x.3 == 80).map(|x| (x.0, x.2)).collect();
            wakes.sort_unstable();
            let expected = if hit_a_again { vec![(104, 1)] } else { vec![(104, 1), (104, 5)] };
            assert_eq!(wakes, expected, "dust={dust}, hit_a_again={hit_a_again}");
        }
    }

    #[test]
    fn review916e_passing_shot_and_nonprojectile_skill() {
        use shield_mock::{Sim, Unit};

        // 1) P2-1 & Round-6 P2: melee_on_b_while_other_projectile_passes (both same-tick t=103 and delayed t=105 expiry!)
        // Ally #3 (melee) hits awake B (#2) at t=103 (-90 HP) while Ally #4's projectile flies past the side of B
        // at nearest dist 15,000 and continues flying at t=104 (always far from sleeping A #1).
        // Whether A's 300 shield expires on the SAME tick (t=103) or later (t=105), A must stay asleep!
        for shield_expires_at in [103usize, 105usize] {
            let mut s = Sim {
                tick: 100,
                units: vec![
                    Unit { team: 0, x: 50_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                    Unit {
                        team: 1,
                        x: 125_000,
                        y: 100_000,
                        hp: 800,
                        max: 1000,
                        ap: 0,
                        shields: vec![(300, shield_expires_at - 100), (200, 50)],
                        buffs: vec![],
                        ccs: vec![],
                    },
                    Unit { team: 1, x: 175_000, y: 100_000, hp: 800, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                    Unit { team: 0, x: 150_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] }, // #3 melee ally
                    Unit { team: 0, x: 150_000, y: 130_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] }, // #4 other ally
                ],
                players: vec![(0, 0, (0, 0, 0, 0)), (0, 3, (0, 0, 0, 0)), (0, 4, (0, 0, 0, 0))],
                ..Default::default()
            };
            let mut d = Dream::default();
            d.sleepers.push(Sleeper { target: 1, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
            s.run(|sim| d.on_update(sim, 1, 0, 0)); // t=100: A sleeps
            s.step(); // t=101: melee ally #3 AA CD jumps
            s.players[1].2 .0 = 60;
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=102: ally #4's shot approaching side of B
            s.projectiles.push(ProjectileInfoV1 { caster_id: 4, x: 165_000, y: 115_000, is_end: false, ..Default::default() });
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=103: B loses 90 HP from #3 melee AA; #4's shot passes side of B at dist 15,000
            s.units[2].hp = 710;
            s.projectiles[0].x = 175_000;
            s.projectiles[0].y = 115_000;
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=104: #4's shot continues flying past B!
            s.projectiles[0].x = 195_000;
            s.projectiles[0].y = 115_000;
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=105
            s.projectiles[0].x = 215_000;
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            assert_eq!(
                d.wakes, 0,
                "shield_expires_at={shield_expires_at}: passing projectile near B must NOT prevent melee AA consumption or falsely wake A"
            );
            assert!(s.damage.is_empty());
        }

        // 2) Control: real_ranged_on_b_and_melee_on_a — ALL 4 combinations of shot_vanishes_at (103/104) × melee_hits_a_at (103/104)
        for shot_vanishes_at in [103usize, 104usize] {
            for melee_hits_a_at in [103usize, 104usize] {
                let mut s = Sim {
                    tick: 100,
                    units: vec![
                        Unit { team: 0, x: 50_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                        Unit { team: 1, x: 125_000, y: 100_000, hp: 800, max: 1000, ap: 0, shields: vec![(500, 50)], buffs: vec![], ccs: vec![] },
                        Unit { team: 1, x: 175_000, y: 100_000, hp: 800, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                        Unit { team: 0, x: 150_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] }, // #3 melee
                        Unit { team: 0, x: 200_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] }, // #4 ranged
                    ],
                    players: vec![(0, 0, (0, 0, 0, 0)), (0, 3, (0, 0, 0, 0)), (0, 4, (0, 0, 0, 0))],
                    ..Default::default()
                };
                let mut d = Dream::default();
                d.sleepers.push(Sleeper { target: 1, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
                s.run(|sim| d.on_update(sim, 1, 0, 0)); // t=100
                s.step(); // t=101: #3 melee AA and #4 ranged AA start
                s.players[1].2 .0 = 60;
                s.players[2].2 .0 = 60;
                s.run(|sim| d.on_update(sim, 1, 0, 0));
                s.step(); // t=102: #4's shot reaches B
                s.projectiles.push(ProjectileInfoV1 { caster_id: 4, x: 175_000, y: 100_000, is_end: false, ..Default::default() });
                s.run(|sim| d.on_update(sim, 1, 0, 0));
                s.step(); // t=103: #4's shot hits B (hp -90)
                s.units[2].hp = 710;
                if shot_vanishes_at == 103 {
                    s.projectiles.clear();
                }
                if melee_hits_a_at == 103 {
                    s.units[1].shields[0].0 = 400;
                }
                s.run(|sim| d.on_update(sim, 1, 0, 0));
                s.step(); // t=104: shot is gone; deferred wake or t=104 melee hit wakes A once
                s.projectiles.clear();
                if melee_hits_a_at == 104 {
                    s.units[1].shields[0].0 = 400;
                }
                s.run(|sim| d.on_update(sim, 1, 0, 0));
                assert_eq!(
                    d.wakes, 1,
                    "shot_vanishes_at={shot_vanishes_at}, melee_hits_a_at={melee_hits_a_at}: real ranged hit on B + melee hit on A's shield must wake A exactly once"
                );
                assert_eq!(
                    s.damage.iter().filter(|&&(_, _, t, dmg, _)| t == 1 && dmg == 80).count(),
                    1
                );
            }
        }

        // 2b) Control: uncontested second melee ally (#5) wakes A immediately on t=103 even while #3 is held for B!
        {
            let mut s = Sim {
                tick: 100,
                units: vec![
                    Unit { team: 0, x: 50_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                    Unit { team: 1, x: 125_000, y: 100_000, hp: 800, max: 1000, ap: 0, shields: vec![(500, 50)], buffs: vec![], ccs: vec![] },
                    Unit { team: 1, x: 175_000, y: 100_000, hp: 800, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                    Unit { team: 0, x: 155_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] }, // #3 melee near B
                    Unit { team: 0, x: 150_000, y: 130_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] }, // #4 passing shot
                    Unit { team: 0, x: 120_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] }, // #5 uncontested melee near A
                ],
                players: vec![(0, 0, (0, 0, 0, 0)), (0, 3, (0, 0, 0, 0)), (0, 4, (0, 0, 0, 0)), (0, 5, (0, 0, 0, 0))],
                ..Default::default()
            };
            let mut d = Dream::default();
            d.sleepers.push(Sleeper { target: 1, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
            s.run(|sim| d.on_update(sim, 1, 0, 0)); // t=100
            s.step(); // t=101: #3 and #5 start melee AA
            s.players[1].2 .0 = 60;
            s.players[3].2 .0 = 60;
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=102: #4's shot approaches B
            s.projectiles.push(ProjectileInfoV1 { caster_id: 4, x: 165_000, y: 115_000, is_end: false, ..Default::default() });
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            s.step(); // t=103: B loses 90 HP (holds #3), AND #5 hits A's shield -> wakes A IMMEDIATELY on t=103!
            s.units[2].hp = 710;
            s.projectiles[0].x = 175_000;
            s.units[1].shields[0].0 = 400;
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            assert_eq!(d.wakes, 1, "uncontested melee ally #5 must wake A immediately on t=103");
            s.step(); // t=104: #4's shot keeps flying; A must NOT wake a second time
            s.projectiles[0].x = 195_000;
            s.run(|sim| d.on_update(sim, 1, 0, 0));
            assert_eq!(d.wakes, 1);
        }

        // 3) P3: pre_cd_after_nonprojectile_skill & pre_cd_without_skill
        // t=101 ally #3 uses non-projectile skill (cd.1 jumps, NO projectile at t=101..111);
        // t=112..114 ally #3's ranged AA projectile flies (far from A), t=115 blocked, t=116 AA CD jumps,
        // t=118 A's 300 shield naturally expires -> A must stay asleep in BOTH cases!
        for cast_nonproj_skill in [false, true] {
            let mut s = Sim {
                tick: 100,
                units: vec![
                    Unit { team: 0, x: 50_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] },
                    Unit {
                        team: 1,
                        x: 125_000,
                        y: 100_000,
                        hp: 800,
                        max: 1000,
                        ap: 0,
                        shields: vec![(300, 18), (200, 60)], // 300 expires at t=118
                        buffs: vec![],
                        ccs: vec![],
                    },
                    Unit { team: 0, x: 150_000, y: 100_000, hp: 1000, max: 1000, ap: 0, shields: vec![], buffs: vec![], ccs: vec![] }, // #2 ally 25k from A
                ],
                players: vec![(0, 0, (0, 0, 0, 0)), (0, 2, (0, 0, 0, 0))],
                ..Default::default()
            };
            let mut d = Dream::default();
            d.sleepers.push(Sleeper { target: 1, sleep_at: 100, asleep: false, until: 0, vitals: (0, 0, 0), hit_until: 0 });
            s.run(|sim| d.on_update(sim, 1, 0, 0)); // t=100
            for t in 101..=118 {
                s.step();
                if t == 101 && cast_nonproj_skill {
                    s.players[1].2 .1 = 60; // non-projectile skill CD jumps
                }
                if (112..=114).contains(&t) {
                    s.projectiles = vec![ProjectileInfoV1 { caster_id: 2, x: 170_000, y: 100_000, is_end: false, ..Default::default() }];
                } else {
                    s.projectiles.clear();
                }
                if t == 116 {
                    s.players[1].2 .0 = 60; // AA CD jumps after pre-CD ranged shot was blocked
                }
                s.run(|sim| d.on_update(sim, 1, 0, 0));
            }
            assert_eq!(
                d.wakes, 0,
                "cast_nonproj_skill={cast_nonproj_skill}: non-projectile skill at t=101 must NOT excuse t=112..114 ranged AA shot"
            );
            assert!(s.damage.is_empty());
        }
    }
}
