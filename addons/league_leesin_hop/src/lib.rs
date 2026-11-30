//! 盲僧 W 位移附加包 v1：手游式 W——直接冲到地上一个点，不用插眼。
//!
//! 主包的李青不能「摸眼」：R 身后没人时直接冲过目标（`RushMoveToBack`）落到他身后回旋踢，W 并进了 E、
//! 不冲刺。英雄联盟手游里李青的 W 不用插眼就能冲到一个点；`mod.override_info` 把主包的李青换成
//! `override/` 里的副本，加两处原生代码：
//!
//! - **回旋踢**（`insec`，换掉 R 第 7 tick 的 `RushMoveToBack`；R 第 17 tick 主包照常踢）——照高手的打法，把他踢回
//!   **自己队伍那边**：踢的方向朝他身边 `ALLY_R` 内己方英雄的重心，没有队友就朝最近的己方塔，都没有才踢回李青这边。
//!   李青**已经站在他背后**（和「背后」差不过 60°）就不 W，直接贴上去（`DIRECT_MIN`..`BEHIND`）摆正了踢；不在就 W 到他
//!   背后 `BEHIND`（墙里往近挪，还不行左右转 15°、30° 找落脚点）；W 在冷却（`HOP_CD`，和下面的 W 共用）就不绕后，
//!   从李青这边贴上去正面踢（v1.8）。从第 7 tick 到踢的那一刻**一路跟着他走**（`follow`：
//!   每 tick 按他当时的位置重算落点，每 tick 最多挪 `INSEC_SPEED`，不用强制位移——它算控制会打断 R），踢完就停。
//!   v1.4 以前只看李青站在哪边、绕到对面去踢：李青本来就在他背后时反而绕过去把他踢回敌方；跟随结束后还会把李青
//!   放回第 7 tick 的旧落点（踢完瞬移一下）。
//! - **W 逃跑 / 追击 / 突进**（被动 `hop`，挂在 `passive_skill2` 上）：每 `AUTO_EVERY` tick 看一次（顺便记下
//!   英雄们在哪、算出每 tick 的速度），`HOP_CD` 一次，**只顺着 AI 自己要走的方向 W**：
//!   - 逃跑：血量低于 `LOW_HP`、`DANGER_R` 内有敌方英雄、**他自己正在往远离敌人的方向跑**——W 冲向
//!     他跑的方向左右 60° 内离敌人最远、路上没有墙的点（`HOP_MIN`..`HOP_RANGE`）；
//!   - 追击：敌方英雄血量低于 `CHASE_HP`、离他 `CHASE_MIN` 以外够得着、**那人正在跑开、李青正在追**——
//!     W 冲到他身前。
//!   - 突进开团（v1.8）：自己血量 `ENGAGE_HP` 以上、连着两次看都正对着一个敌方英雄走（`ENGAGE_COS`）、他站着或横着走
//!     （朝李青走过来的不用冲，跑开的只在残血时追）、离他 `ENGAGE_MIN` 以外 W 够得着——W 冲到他身前接着打；
//!     他站在他们自己的塔下（不残血）、或身边三个敌方英雄而我方没人时不冲。
//!
//!   AI 没在跑（站着打、往回走）就不 W（v1.2 以前满血时会突然冲向远处的残血敌人、残血时往反方向冲，
//!   冲完 AI 又走回去，看起来莫名其妙）。W 一个冷却 `HOP_CD`（12 秒），逃跑、追击、突进、R 绕后共用（v1.8）。
//!
//! 冲的时候李青身上亮 W 的护盾光、播 W 的声音（只是画面，不给护盾），逃跑 / 追击 / 突进时播跑步的动作
//! （`RUN_ANIM`，不借别的技能的动作；R 里绕后不加，他在放 R）。刚出手的
//! 普攻 / Q / E 之后 `AFTER_ATTACK` / `AFTER_SKILL` tick、R 之后 `AFTER_ULT` tick 内不 W（看冷却刚跳起来），
//! 免得把出手到一半的技能拉走打空。冲刺被韧性缩短时每 tick 补一段（`dash`）。墙用内置的 5v5 碰撞墙
//! （见 [`maps`]），别的地图（有单位站在 5v5 的墙里）不查墙。
//!
//! - **Q 的出手**（选手 AI `q`，只接管李青按 Q 的那一下）：主包的 Q 打任何敌方单位、第 16 tick 才发波、方向按下时就定了，
//!   模拟里三分之二的 Q 打空、对英雄只中 3%（小兵走开、野怪先死、英雄早走了）。照高手的打法：对英雄**往他走到的地方打**
//!   （按他的速度预判波飞到时的位置），路上被小兵、野怪挡住或预判后够不着就不放；**不拿 Q 打小兵**；野怪照打，快死的不打。
//!   不放时改成平 A（或走向）原来那个目标。R 里自带的 Q 不经过这里。
//!
//! - **回音击按目标已损失的生命加伤**（0.1.17，用户 2026-11-14 看了「和英雄联盟不一样的地方」清单后说「全改吧」）：英雄联盟的
//!   Q2 "deals physical damage, increased by 0% – 100% (based on target's missing health)"。主包读不到生命，回音击是固定
//!   伤害。副本的每一处回音击（Q 的飞踢、R 连招 QRQ 的追击、RQQ 的回音击）在落地效果的最前面调用各自的原生效果
//!   （[`Q2_SITES`]）：本包读目标这一下之前的生命，补「主包这一下的伤害 × 已损失生命的比例」的物理伤害（生命见底时翻倍）。
//!   普攻一个字节都不动（另一边正在量他的普攻）。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_leesin_hop.log`，每次启动游戏重写，上一次的留在 .prev.log。
//!
//! 2026-11-08 日志审查：
//! - 10:00 前的 W 开团 24% 白冲（10:00 后 4%）：league_lane 在对线期拦下他落地后的普攻（目标在他们塔下 80000 内、李青以少
//!   打多）。对线期 `engage_target` 照 league_lane 的规则挑目标，它会拦的就不冲。2026-11-10 用户把运营钩子（league_lane
//!   在内）删了，这条规则也删了（「删了吧 李青的」）；那次删除没进主分支，2026-11-25（0.1.18）重新删：对线期和之后一样挑。
//! - Q 的「预判」从来没放出去过（两次启动 0 行 `Q AIM`）：主包的 Q 是指向技能（Targeting），方向在按下那一刻朝目标站的地方
//!   定死，方向输入引擎不收，一直悄悄退回了内置 AI 的 Q。现在只决定放不放：朝他现在的位置飞、他照现在的速度走，波飞到时
//!   还在波的宽度里（`Q_RADIUS` + 他的半径）就放（`QPlan::Keep`），会走出波就先不放（`Skip`）。
//! - `Q LANDED` / `Q MISSED` 不再每行都写（一次启动 4660 行，占日志六成）：走 `noted`。
//!
//! 0.1.15（2026-11-08 夜里的日志）：看的那场 360 行里 252 行是 `Q SKIP … no Q on minions`——以前按单位去重，AI 在几个小兵之间
//! 来回挑，每换一个就是一行；现在按理由和 `SKIP_QUIET`（120）tick 去重（`skip_news`）。
//!
//! 召唤师峡谷（2026-11-10，第三方地图 mod `tfm2_lol_map_test`，用户：「要同时兼容原版地图和这个地图」）：塔站在 1000000 以外
//! （`game_places::terrain::map_of_sim`）就是峡谷（[`Ground::Rift`]）：W 和回旋踢的落点在峡谷的 1614545 见方里，墙是作者的
//! 墙体坐标.json；没有这个文件时不知道哪里有墙，只有地图边以外算墙。游戏自己的图照旧（960000 见方、内置的 5v5 墙）。

pub mod maps;

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

// 技能距离、速度用的时候套 sk：大地图版跟着乘 1.3（game_places::skill_scale）
use game_places::skill_scale::sk;
use game_places::terrain::{map_of_sim, rift_status, rift_ground, Map, Walls};
use mod_api_stable::*;

const ID: &str = "league_leesin_hop";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_leesin_hop") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// W 绕后回旋踢：落在目标身后多远（同主包 `RushMoveToBack` 的 15000），落不了脚时最少多远，冲过去的速度。
pub const BEHIND: f64 = 15_000.0;
pub const BEHIND_MIN: f64 = 6_000.0;
const INSEC_SPEED: f64 = 8_000.0;
/// W：最远冲多远、冲的速度、至少冲多远才值得、冷却（逃跑、追击、突进、R 绕后共用，12 秒）。
pub const HOP_RANGE: f64 = 45_000.0;
const HOP_SPEED: f64 = 6_000.0;
pub const HOP_MIN: f64 = 18_000.0;
pub const HOP_CD: usize = 720;
/// 突进开团：自己血量至少这么多（比例）；他身边这么近的敌方英雄算一伙（三个、我方没人在附近就不冲）；
/// 离他们的塔这么近不冲（他残血时照冲）。
pub const ENGAGE_HP: f64 = 0.5;
pub const ENGAGE_CROWD_R: f64 = 35_000.0;
pub const ENGAGE_TOWER_R: f64 = 50_000.0;
/// 突进：离他至少这么远才冲（平 A 射程 23000，近了走两步就到）；「正对着他走」的夹角 cos（约 30°），要连着两次看
/// （`AUTO_EVERY` tick 一次）都这样——AI 真在朝他走，不是路过；冲完 `ENGAGE_WATCH` tick 内李青在他 `ENGAGE_NEAR`
/// 内出手（普攻、技能）算打上了（只记日志）。
pub const ENGAGE_MIN: f64 = 35_000.0;
pub const ENGAGE_COS: f64 = 0.85;
const ENGAGE_WATCH: usize = 90;
const ENGAGE_NEAR: f64 = 30_000.0;
/// 逃跑：血量比例和多近算被追。
pub const LOW_HP: f64 = 0.3;
pub const DANGER_R: f64 = 40_000.0;
/// 追击：敌人血量比例、至少离多远（近了直接打）、停在他身前多远。
pub const CHASE_HP: f64 = 0.25;
pub const CHASE_MIN: f64 = 25_000.0;
pub const CHASE_STOP: f64 = 8_000.0;
/// 被动每隔几 tick 看一次。
const AUTO_EVERY: usize = 6;
/// 在跑：两次看之间每 tick 至少走这么多（英雄走路每 tick 约 1000）；比 `MAX_WALK` 快的（冲刺、闪现）不算走路。
pub const MOVING: f64 = 300.0;
const MAX_WALK: f64 = 2_500.0;
/// 「朝着」：两个方向夹角的 cos 至少这么多（60°）。
pub const ALONG_COS: f64 = 0.5;
/// 逃跑 / 追击冲刺时播的动作。
const RUN_ANIM: &str = "run";
/// 刚出手的技能 / 普攻多久内不 W（免得把出手到一半的 Q 拉走打空）；R 后面主包还有飞踢、天音波连招，等更久。
pub const AFTER_SKILL: usize = 80;
pub const AFTER_ULT: usize = 90;
pub const AFTER_ATTACK: usize = 18;
/// W 冲刺的标记：时长是最晚到达时间；冲刺被韧性缩短时每 tick 补一段。
const DASH: &str = "league_leesin_hop_dash";
/// 刚补过一段强制位移（下一 tick 还没有位移就自己挪）。
const REDO: &str = "league_leesin_hop_redo";
/// 正在自己一步步挪（日志只记一次）。
const STEPPING: &str = "league_leesin_hop_stepping";
/// R 绕后时记下目标（`league_leesin_hop_target:<id>`），给踢的那一刻的检查用。
const TARGET: &str = "league_leesin_hop_target:";
/// 主包在 R 的第 17 tick 踢，绕后在第 7 tick：之后 10 tick。
const KICK_AFTER: usize = 10;
/// 回旋踢时跟着目标走（`league_leesin_hop_follow:<id>:<dx>:<dy>:<离他多远/100>`，dx/dy 是从他指向李青该站的那一侧
/// ×1000），到踢为止。
const FOLLOW: &str = "league_leesin_hop_follow:";
/// 回旋踢往哪边踢：他这么近的己方英雄（不含李青）算「队友那边」；没有就朝最近的己方塔。
pub const ALLY_R: f64 = 100_000.0;
/// 李青已经站在他背后（和「背后」差不过 60°）时不用 W，直接贴上去踢。
pub const BEHIND_COS: f64 = 0.5;
/// 直接踢时离他至少多远（不往后退，太近就停在这）。
pub const DIRECT_MIN: f64 = 9_000.0;
/// W 冲的时候李青身上的光和声音（主包 W 的护盾光，只是画面）。
const W_VIEW: &str = "league_leesin_shield";
const W_SFX: &str = "league_leesin_w_shield";
/// W 位移的冷却标记。
const CD: &str = "league_leesin_hop_cd";

const CELL: f64 = 32_000.0;

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_LEESIN_HOP_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_leesin_hop.log");
        }
    }
    PathBuf::from("league_leesin_hop.log")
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
    format!("[{kind} m={} s={}] t={} leesin#{id}", m(o.match_id), m(o.set_index), sim.tick())
}

fn pt(p: (f64, f64)) -> String {
    format!("({:.0},{:.0})", p.0, p.1)
}

/// `Q SKIP` 的条数：整个游戏一个计数，你看的那场每条都记，服务器的预模拟先记 `LOG_FIRST` 条、之后每 `LOG_EVERY` 条一条
/// （0.1.12 起；以前只跳过和上一行同一个单位的，AI 在两三个小兵之间来回挑，11-01 一次启动的 140 行里 101 行出自同一份预模拟）。
const LOG_FIRST: usize = 40;
const LOG_EVERY: usize = 200;

static COUNTS: LazyLock<Mutex<HashMap<&'static str, usize>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// One more line of `kind` (the count of the whole launch, every sim): its number when it is to be written - the first
/// `LOG_FIRST`, then every `LOG_EVERY`-th, and every one when `shown`.
fn noted(kind: &'static str, shown: bool) -> Option<usize> {
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.entry(kind).or_insert(0);
    *n += 1;
    (shown || *n <= LOG_FIRST || *n % LOG_EVERY == 0).then_some(*n)
}

/// The match on screen (the client's view, spectating, a replay), not a server presim.
fn on_screen(sim: &StableSim<'_>) -> bool {
    sim.sim_origin().and_then(|o| SimOriginKindV1::from_code(o.kind)).is_some_and(|k| {
        matches!(k, SimOriginKindV1::ClientMatchView | SimOriginKindV1::ClientSpectate | SimOriginKindV1::ClientReplay)
    })
}

// ===================== 回音击：按已损失的生命加伤 =====================

/// 副本里的回音击：(原生效果名 `league_leesin_hop:<名字>`, 主包那一下的伤害, 攻击力 %)。`make_override.py` 核对每一处的数字。
pub const Q2_SITES: [(&str, usize, usize); 3] = [("q2", 35, 70), ("q2_qrq", 30, 60), ("q2_rqq", 50, 100)];

/// 回音击补的伤害：主包那一下（`dmg` + `ratio`% 攻击力）× 目标已损失生命的比例（打之前的生命 `hp` / `max`）。
pub fn q2_bonus(dmg: usize, ratio: usize, attack: usize, hp: usize, max: usize) -> usize {
    if max == 0 || hp >= max {
        return 0;
    }
    (dmg + attack * ratio / 100) * (max - hp) / max
}

struct Q2 {
    site: &'static str,
    dmg: usize,
    ratio: usize,
}

impl StableEffectType for Q2 {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, lee: usize, input: InputTargetV1) {
        if InputTargetKindV1::from_code(input.kind) != Some(InputTargetKindV1::Target) {
            return;
        }
        let target = input.target_id;
        let Some((hp, max)) = sim.get_entity(target).filter(|t| t.is_alive() && !t.is_tower()).map(|t| t.hp()) else {
            return;
        };
        let Some(attack) = sim.get_entity(lee).map(|e| e.stat().attack) else { return };
        let bonus = q2_bonus(self.dmg, self.ratio, attack, hp, max);
        if bonus > 0 {
            sim.deal_damage_typed(lee, target, bonus, DamageTypeV1::Ad, AttackTypeV1::Skill);
        }
        if let Some(k) = noted("q2 missing", on_screen(sim)) {
            wlog(format!("{} Q2 {} #{k} on #{target}: {hp}/{max} hp before the strike -> +{bonus} physical ({} + {}% of {attack} \
                          AD, x{}% missing)", head(sim, lee), self.site, self.dmg, self.ratio,
                         (max - hp.min(max)) * 100 / max.max(1)));
        }
    }
}

// ===================== 地图和几何 =====================

/// 5v5 的碰撞墙：`MOBA[y]` 第 x 个字符是 `#` 为墙，每格 32000；地图外也算墙。
pub fn is_wall(x: f64, y: f64) -> bool {
    if x < 0.0 || y < 0.0 {
        return true;
    }
    let (cx, cy) = ((x / CELL) as usize, (y / CELL) as usize);
    maps::MOBA.get(cy).and_then(|row| row.as_bytes().get(cx)).is_none_or(|c| *c == b'#')
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// 这一局的地面：游戏自己的图（`true`：查 5v5 的墙，`scan` 看有没有单位站在它的墙里；`false`：别的图，不查墙）或峡谷
/// （作者的墙体坐标.json，`None`：没有文件，只有地图边以外算墙）。各函数的 `walls` 参数收它，也收 `true` / `false`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ground<'a> {
    Native(bool),
    Rift(Option<&'a Walls>),
}

impl From<bool> for Ground<'static> {
    fn from(walls: bool) -> Self {
        Ground::Native(walls)
    }
}

impl Ground<'_> {
    /// 在地图上（0..地图边长：游戏自己的图 960000，峡谷 1614545）。
    pub fn on_map(&self, p: (f64, f64)) -> bool {
        let side = match self {
            Ground::Native(_) => Map::Native.extent(),
            Ground::Rift(_) => Map::Rift.extent(),
        };
        p.0 >= 0.0 && p.1 >= 0.0 && p.0 < side && p.1 < side
    }

    /// 是墙：游戏自己的图查墙时是 5v5 的墙格（[`is_wall`]，格子外也算）；峡谷是墙体文件的墙格（格子外也算），没有文件时
    /// 只有地图外。
    pub fn wall(&self, p: (f64, f64)) -> bool {
        match self {
            Ground::Native(walls) => *walls && is_wall(p.0, p.1),
            Ground::Rift(walls) => !self.on_map(p) || walls.is_some_and(|w| w.is_wall(p.0, p.1)),
        }
    }
}

/// 这次启动已经在日志里说过峡谷了。
static RIFT_SEEN: AtomicBool = AtomicBool::new(false);

/// a 到 b 的直线上没有墙吗（游戏自己的图 `walls` 关掉时总是没有）。
pub fn path_free<'a>(walls: impl Into<Ground<'a>>, a: (f64, f64), b: (f64, f64)) -> bool {
    let g: Ground = walls.into();
    if matches!(g, Ground::Native(false)) {
        return true;
    }
    let n = (dist(a, b) / 1000.0).ceil().max(1.0) as usize;
    (0..=n).all(|i| {
        let f = i as f64 / n as f64;
        !g.wall((a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f))
    })
}

fn unit_vec(v: (f64, f64)) -> Option<(f64, f64)> {
    let n = v.0.hypot(v.1);
    (n > 1.0).then(|| (v.0 / n, v.1 / n))
}

/// 回旋踢该把他踢向哪（从他出发的单位向量）和为什么：他身边 `ALLY_R` 内己方英雄的重心（`allies`，不含李青）；
/// 没有就最近的己方塔；都没有就踢回李青这边。
pub fn kick_dir(target: (f64, f64), lee: (f64, f64), allies: &[(f64, f64)], towers: &[(f64, f64)]) -> ((f64, f64), &'static str) {
    let near: Vec<&(f64, f64)> = allies.iter().filter(|a| dist(**a, target) <= sk(ALLY_R)).collect();
    if !near.is_empty() {
        let n = near.len() as f64;
        let c = (near.iter().map(|a| a.0).sum::<f64>() / n, near.iter().map(|a| a.1).sum::<f64>() / n);
        if let Some(d) = unit_vec((c.0 - target.0, c.1 - target.1)) {
            return (d, "allies");
        }
    }
    if let Some(t) = towers.iter().min_by(|a, b| dist(**a, target).total_cmp(&dist(**b, target))) {
        if let Some(d) = unit_vec((t.0 - target.0, t.1 - target.1)) {
            return (d, "tower");
        }
    }
    (unit_vec((lee.0 - target.0, lee.1 - target.1)).unwrap_or((1.0, 0.0)), "back")
}

/// 他背后（`back` = 踢的反方向）`BEHIND` 的落脚点和那一侧的方向：墙里就往近挪到 `BEHIND_MIN`，还不行左右各转
/// 15°、30° 找；要在地图上、李青冲过去的路上没有墙。
pub fn behind_spot<'a>(walls: impl Into<Ground<'a>>, lee: (f64, f64), target: (f64, f64), back: (f64, f64))
                       -> Option<((f64, f64), (f64, f64))> {
    let g: Ground = walls.into();
    for deg in [0.0f64, 15.0, -15.0, 30.0, -30.0] {
        let (sn, cs) = deg.to_radians().sin_cos();
        let dir = (back.0 * cs - back.1 * sn, back.0 * sn + back.1 * cs);
        let mut b = BEHIND;
        while b >= BEHIND_MIN {
            let w = (target.0 + dir.0 * b, target.1 + dir.1 * b);
            if g.on_map(w) && !g.wall(w) && path_free(g, lee, w) {
                return Some((w, dir));
            }
            b -= 1_500.0;
        }
    }
    None
}

/// 跟着走时的落点：他现在的位置往 `dir` 走 `keep`，墙里就往近挪，最近 `BEHIND_MIN`。
pub fn follow_spot<'a>(walls: impl Into<Ground<'a>>, target: (f64, f64), dir: (f64, f64), keep: f64) -> (f64, f64) {
    let g: Ground = walls.into();
    let mut b = keep;
    while b >= BEHIND_MIN {
        let w = (target.0 + dir.0 * b, target.1 + dir.1 * b);
        if g.on_map(w) && !g.wall(w) {
            return w;
        }
        b -= 1_500.0;
    }
    (target.0 + dir.0 * keep.min(BEHIND_MIN), target.1 + dir.1 * keep.min(BEHIND_MIN))
}

/// 跟着走的标记：目标、方向（×1000 取整）、离他多远（÷100）。
pub fn follow_name(target: usize, dir: (f64, f64), keep: f64) -> String {
    format!(
        "{FOLLOW}{target}:{}:{}:{}",
        (dir.0 * 1000.0).round() as i64,
        (dir.1 * 1000.0).round() as i64,
        (keep / 100.0).round() as i64
    )
}

/// 从跟着走的标记读回 (目标, 方向, 离他多远)。
pub fn parse_follow(name: &str) -> Option<(usize, (f64, f64), f64)> {
    let mut it = name.strip_prefix(FOLLOW)?.split(':');
    let id = it.next()?.parse().ok()?;
    let dx = it.next()?.parse::<i64>().ok()? as f64 / 1000.0;
    let dy = it.next()?.parse::<i64>().ok()? as f64 / 1000.0;
    let keep = it.next()?.parse::<i64>().ok()? as f64 * 100.0;
    unit_vec((dx * 1000.0, dy * 1000.0)).map(|d| (id, d, keep))
}

fn follow_of(sim: &StableSim<'_>, lee: usize) -> Option<(usize, (f64, f64), f64)> {
    let me = sim.get_entity(lee)?;
    (0..me.buff_count()).filter_map(|i| me.buff_at(i)).find_map(|b| parse_follow(b.name()))
}

fn nearest(p: (f64, f64), foes: &[(f64, f64)]) -> f64 {
    foes.iter().map(|f| dist(p, *f)).fold(f64::INFINITY, f64::min)
}

/// a、b 两个方向夹角的 cos（有一个长度为 0 时为 0）。
fn cos(a: (f64, f64), b: (f64, f64)) -> f64 {
    let n = (a.0.hypot(a.1) * b.0.hypot(b.1)).max(1e-9);
    (a.0 * b.0 + a.1 * b.1) / n
}

/// 他正在跑开吗：速度 `v` 至少 `MOVING`，方向和「`from` 指向 `at`」差不过 60°。
pub fn moving_away(at: (f64, f64), v: (f64, f64), from: (f64, f64)) -> bool {
    v.0.hypot(v.1) >= MOVING && cos(v, (at.0 - from.0, at.1 - from.1)) >= ALONG_COS
}

/// 李青在追他吗：两人都在跑，他跑开（远离李青）、李青朝他跑。
pub fn chasing(lee: (f64, f64), v_lee: (f64, f64), him: (f64, f64), v_him: (f64, f64)) -> bool {
    moving_away(him, v_him, lee) && v_lee.0.hypot(v_lee.1) >= MOVING && cos(v_lee, (him.0 - lee.0, him.1 - lee.1)) >= ALONG_COS
}

/// 逃跑的落点：24 个方向里和他正在跑的方向 `heading` 差不过 60° 的，路上没墙、能冲 `HOP_MIN`..`HOP_RANGE`
/// 的点里离敌人最远的，比现在至少远 15000。
pub fn escape_spot<'a>(walls: impl Into<Ground<'a>>, me: (f64, f64), foes: &[(f64, f64)], heading: (f64, f64))
                       -> Option<(f64, f64)> {
    let g: Ground = walls.into();
    let now = nearest(me, foes);
    (0..24)
        .filter_map(|k| {
            let a = k as f64 * std::f64::consts::TAU / 24.0;
            let dir = (a.cos(), a.sin());
            if cos(dir, heading) < ALONG_COS {
                return None;
            }
            let mut run = 0.0;
            while run + 500.0 <= sk(HOP_RANGE) {
                let p = (me.0 + dir.0 * (run + 500.0), me.1 + dir.1 * (run + 500.0));
                if !g.on_map(p) || g.wall(p) {
                    break;
                }
                run += 500.0;
            }
            (run >= sk(HOP_MIN)).then(|| (me.0 + dir.0 * run, me.1 + dir.1 * run))
        })
        .map(|w| (nearest(w, foes), w))
        .filter(|(m, _)| *m >= now + 15_000.0)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, w)| w)
}

/// 追击的落点：他身前（李青这边）`CHASE_STOP`，要够得着（`HOP_MIN`..`HOP_RANGE`）、路上没墙。
pub fn chase_spot<'a>(walls: impl Into<Ground<'a>>, me: (f64, f64), target: (f64, f64)) -> Option<(f64, f64)> {
    let walls: Ground = walls.into();
    let d = dist(me, target);
    if d < CHASE_MIN {
        return None;
    }
    let reach = d - CHASE_STOP;
    let w = (me.0 + (target.0 - me.0) / d * reach, me.1 + (target.1 - me.1) / d * reach);
    ((sk(HOP_MIN)..=sk(HOP_RANGE)).contains(&reach) && path_free(walls, me, w)).then_some(w)
}

// ===================== 模拟里的小工具 =====================

struct Champ {
    id: usize,
    at: (f64, f64),
    team: usize,
    hp: f64,
}

/// 活着、能选中的英雄，和这一局的地面：峡谷（塔站在 1000000 以外），或游戏自己的图——能不能用 5v5 的墙（没有单位站在
/// 它的墙里）。
fn scan(sim: &StableSim<'_>) -> (Vec<Champ>, Ground<'static>) {
    let map = map_of_sim(sim);
    let mut champs = Vec::new();
    let mut walls = true;
    for i in 0..sim.entity_count() {
        let Some(e) = sim.entity_at(i) else { continue };
        if !e.is_alive() {
            continue;
        }
        let (x, y) = e.pos();
        let at = (x as f64, y as f64);
        if map == Map::Native && is_wall(at.0, at.1) {
            walls = false;
        }
        if e.is_champion() && e.is_targetable() {
            let (now, max) = e.hp();
            let hp = if max > 0 { now as f64 / max as f64 } else { 1.0 };
            champs.push(Champ { id: e.id(), at, team: e.team(), hp });
        }
    }
    if map == Map::Native {
        return (champs, Ground::Native(walls));
    }
    if !RIFT_SEEN.swap(true, Ordering::Relaxed) {
        wlog(format!("== Rift: Lee Sin's W and insec land on the Rift's {:.0} square clear of its walls (none known without \
                      the walls file: only its edge); {} ==", Map::Rift.extent(), rift_status()));
    }
    (champs, Ground::Rift(rift_ground()))
}

fn has_buff(sim: &StableSim<'_>, id: usize, name: &str) -> bool {
    sim.get_entity(id).is_some_and(|e| (0..e.buff_count()).any(|i| e.buff_at(i).is_some_and(|b| b.name() == name)))
}

/// Crowd control that holds a unit in place - from game 0.7.0 also when laid by native code ("movement continuing while
/// rooted" fixed): root, stun (a Sleep reaches add-ons as a Stun), knock-up, taunt, fear, charm; not a dash's own
/// ForceMove nor a cast's Animation. A step of our own while one of these is on would move him through it.
const HELD: [CcKindV1; 6] =
    [CcKindV1::Bind, CcKindV1::Stun, CcKindV1::Airborne, CcKindV1::Taunt, CcKindV1::Fear, CcKindV1::Charm];

fn has_cc(sim: &StableSim<'_>, id: usize, kinds: &[CcKindV1]) -> bool {
    sim.get_entity(id)
        .is_some_and(|e| (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| kinds.iter().any(|k| k.code() == c.kind))))
}

/// 用不了 W 的状态：硬控、沉默、禁位移技能、正在位移、正在放带动作的技能。
const BUSY: [CcKindV1; 10] = [
    CcKindV1::Airborne,
    CcKindV1::Stun,
    CcKindV1::Bind,
    CcKindV1::Taunt,
    CcKindV1::Fear,
    CcKindV1::Charm,
    CcKindV1::BlockSkill,
    CcKindV1::BlockMoveSkill,
    CcKindV1::ForceMove,
    CcKindV1::Animation,
];

/// 强制位移到 `to`（速度取整到每 tick 一样长）；返回 tick 数。
fn force_move(sim: &mut StableSim<'_>, lee: usize, from: (f64, f64), to: (f64, f64), speed: f64) -> usize {
    let d = dist(from, to);
    if d < 1.0 {
        return 0;
    }
    let ticks = (d / speed).ceil().max(1.0);
    let mut cc = CcV1::of_kind(CcKindV1::ForceMove, ticks as u64);
    cc.dx = (to.0 - from.0).round() as i64;
    cc.dy = (to.1 - from.1).round() as i64;
    cc.speed = (d / ticks).ceil() as u64;
    sim.apply_cc(lee, &cc);
    // 0.1.21：他自己的冲刺挂上标记（带速度），被眩晕、嘲讽、恐惧、魅惑时 league_dash_cut 只停这一下（用户 2026-11-30：「先做一二层」）
    push_rules::mark_force_dash(sim, lee, cc.speed, ticks as usize);
    ticks as usize
}

/// W 冲到 `spot`（逃跑 / 追击）：李青身上亮 W 的光、播 W 的声音、播跑步的动作（不借别的技能的动作），强制位移
/// 过去，之后每 tick 看一次（`dash`）；返回 tick 数。
fn w_dash(sim: &mut StableSim<'_>, lee: usize, from: (f64, f64), spot: (f64, f64), speed: f64) -> usize {
    let me = InputTargetV1::target(lee);
    sim.play_view_effect(W_VIEW, lee, &me, 0, 0, 0);
    sim.play_sfx(W_SFX, lee, &me);
    let ticks = force_move(sim, lee, from, spot, speed);
    let mut anim = CcV1::of_kind(CcKindV1::Animation, ticks as u64 + 2);
    anim.set_name(RUN_ANIM);
    sim.apply_cc(lee, &anim);
    sim.entity_remove_buff(lee, DASH);
    sim.add_buff(lee, &BuffV1::timed(DASH, ticks + 8));
    let at = InputTargetV1::pos(spot.0.round().max(0.0) as u64, spot.1.round().max(0.0) as u64);
    let name = format!("{ID}:dash");
    sim.queue_effect(&name, AttackTypeV1::Skill, lee, &at, 1);
    ticks
}

// ===================== 两个用法 =====================

/// 活着的防御塔：`ours` 取 `team` 这边的，否则取对面的。
fn towers(sim: &StableSim<'_>, team: usize, ours: bool) -> Vec<(f64, f64)> {
    (0..sim.entity_count())
        .filter_map(|i| sim.entity_at(i))
        .filter(|e| e.is_tower() && e.is_alive() && (e.team() == team) == ours)
        .map(|e| {
            let (x, y) = e.pos();
            (x as f64, y as f64)
        })
        .collect()
}

/// R 第 7 tick（他身后没有别的敌方英雄时）：定好往哪踢（队友 / 己方塔 / 李青这边），已经在他背后就直接贴上去，
/// 不在就 W 到他背后；之后每 tick 跟着他走（`follow`），第 17 tick 主包踢。
fn insec(sim: &mut StableSim<'_>, lee: usize, input: InputTargetV1) {
    let (Some(me), Some(t)) = (sim.get_entity(lee), sim.get_entity(input.target_id)) else { return };
    let (lx, ly) = me.pos();
    let (tx, ty) = t.pos();
    let team = me.team();
    let (from, target) = ((lx as f64, ly as f64), (tx as f64, ty as f64));
    let (champs, walls) = scan(sim);
    let allies: Vec<(f64, f64)> = champs.iter().filter(|c| c.team == team && c.id != lee).map(|c| c.at).collect();
    let (kick, why) = kick_dir(target, from, &allies, &towers(sim, team, true));
    let back = (-kick.0, -kick.1);
    let gap = dist(from, target);
    let side = unit_vec((from.0 - target.0, from.1 - target.1)).unwrap_or(back);
    let direct = (side.0 * back.0 + side.1 * back.1 >= BEHIND_COS).then_some(("DIRECT: already behind him", back));
    let w_ready = !has_buff(sim, lee, CD);
    let (how, dir, keep) = match direct {
        Some((how, dir)) => (how, dir, gap.clamp(DIRECT_MIN, BEHIND)),
        // W 在冷却：不绕后，从李青站的这边贴上去踢（同主包的正面踢）
        None if !w_ready => ("FRONT: W on cooldown", side, gap.clamp(DIRECT_MIN, BEHIND)),
        None => match behind_spot(walls, from, target, back) {
            Some((w, dir)) => {
                let at = InputTargetV1::target(lee);
                sim.play_view_effect(W_VIEW, lee, &at, 0, 0, 0);
                sim.play_sfx(W_SFX, lee, &at);
                sim.add_buff(lee, &BuffV1::timed(CD, HOP_CD));
                ("W behind him", dir, dist(w, target))
            }
            // 他背后没地方落脚：就从李青站的这边踢
            None => ("DIRECT: no room behind him", side, gap.clamp(DIRECT_MIN, BEHIND)),
        },
    };
    sim.add_buff(lee, &BuffV1::timed(&follow_name(input.target_id, dir, keep), KICK_AFTER + 1));
    sim.add_buff(lee, &BuffV1::timed(&format!("{TARGET}{}", input.target_id), KICK_AFTER + 2));
    let name = format!("{ID}:follow");
    sim.queue_effect(&name, AttackTypeV1::Skill, lee, &InputTargetV1::target(input.target_id), 1);
    let name = format!("{ID}:kick_check");
    let to = (target.0 - dir.0 * 50_000.0, target.1 - dir.1 * 50_000.0);
    let at = InputTargetV1::pos(to.0.round().max(0.0) as u64, to.1.round().max(0.0) as u64);
    sim.queue_effect(&name, AttackTypeV1::Skill, lee, &at, KICK_AFTER);
    let spot = (target.0 + dir.0 * keep, target.1 + dir.1 * keep);
    wlog(format!(
        "{} INSEC {how}: kick #{} at {} toward {why}; Lee {} ({gap:.0} from him) -> {} ({keep:.0} from him)",
        head(sim, lee),
        input.target_id,
        pt(target),
        pt(from),
        pt(spot)
    ));
}

/// 回旋踢的每一 tick：按他现在的位置重算落点，挪过去（每 tick 最多 `INSEC_SPEED`）；标记到期（踢了）就停。
fn follow(sim: &mut StableSim<'_>, lee: usize) {
    let Some((id, dir, keep)) = follow_of(sim, lee) else { return };
    let Some(me) = sim.get_entity(lee).filter(|e| e.is_alive()) else { return };
    let Some(t) = sim.get_entity(id).filter(|t| t.is_alive()) else { return };
    let (x, y) = me.pos();
    let here = (x as f64, y as f64);
    let (tx, ty) = t.pos();
    let (_, walls) = scan(sim);
    let spot = follow_spot(walls, (tx as f64, ty as f64), dir, keep);
    let off = dist(here, spot);
    // 被放逐（巴德的 R 之类，不可选中）时不挪他：游戏 0.6.4 起放逐中的单位不动。0.1.21 起被眩晕、击飞、嘲讽、恐惧、
    // 魅惑也不挪（英雄联盟：硬控打断冲刺（用户 2026-11-30：「先做一二层」）），挪的时候挂「正在冲刺」的标记
    let cut = push_rules::dash_cut(&me);
    if off > 1.0 && me.is_targetable() && !cut {
        let step = sk(INSEC_SPEED).min(off);
        let next = (here.0 + (spot.0 - here.0) / off * step, here.1 + (spot.1 - here.1) / off * step);
        sim.entity_set_pos(lee, next.0.round().max(0.0) as u64, next.1.round().max(0.0) as u64);
        push_rules::mark_dashing(sim, lee);
    }
    let name = format!("{ID}:follow");
    sim.queue_effect(&name, AttackTypeV1::Skill, lee, &InputTargetV1::target(id), 1);
}

/// W 冲刺的每一 tick：到了就结束；身上没有强制位移了却还没到（韧性把它缩短了）就再补一段；
/// 过了最晚到达时间还差 3000 以上，直接放到落点。
fn dash(sim: &mut StableSim<'_>, lee: usize, input: InputTargetV1) {
    let Some(me) = sim.get_entity(lee) else { return };
    if !me.is_alive() || input.kind != InputTargetKindV1::Pos.code() {
        return;
    }
    let name = format!("{ID}:dash");
    if !me.is_targetable() {
        // 被放逐（巴德的 R 之类）：游戏 0.6.4 起放逐中的单位不动、宿主的强制位移也停下——这里也不挪、不补，等放逐结束再接着冲
        sim.queue_effect(&name, AttackTypeV1::Skill, lee, &input, 1);
        return;
    }
    let (x, y) = me.pos();
    let here = (x as f64, y as f64);
    let spot = (input.x as f64, input.y as f64);
    let off = dist(here, spot);
    if off <= 1_500.0 {
        sim.entity_remove_buff(lee, DASH);
        return;
    }
    if has_cc(sim, lee, &HELD) {
        return; // held (root, stun, knock-up ...: [`HELD`]): the host's stop is the game's, no step or placing of ours
    }
    if !has_buff(sim, lee, DASH) {
        if off > 3_000.0 {
            sim.entity_set_pos(lee, input.x, input.y);
            wlog(format!("{} host did not move him ({off:.0} short): placed on the spot", head(sim, lee)));
        }
        return;
    }
    if !has_cc(sim, lee, &[CcKindV1::ForceMove]) {
        if has_buff(sim, lee, REDO) {
            // 补的那段宿主也没执行：自己一步步挪过去（一直挪到到）
            let step = sk(INSEC_SPEED).min(off);
            let next = (here.0 + (spot.0 - here.0) / off * step, here.1 + (spot.1 - here.1) / off * step);
            sim.entity_set_pos(lee, next.0.round().max(0.0) as u64, next.1.round().max(0.0) as u64);
            sim.entity_remove_buff(lee, REDO);
            sim.add_buff(lee, &BuffV1::timed(REDO, 2));
            if !has_buff(sim, lee, STEPPING) {
                sim.add_buff(lee, &BuffV1::timed(STEPPING, 60));
                wlog(format!("{} host did not move him ({off:.0} to go): stepping to the spot", head(sim, lee)));
            }
        } else {
            force_move(sim, lee, here, spot, sk(HOP_SPEED).max(off / 2.0));
            sim.add_buff(lee, &BuffV1::timed(REDO, 2));
        }
    }
    sim.queue_effect(&name, AttackTypeV1::Skill, lee, &input, 1);
}

/// R 的第 17 tick（主包踢的那一刻）：李青踢他的方向（李青 → 他）和该踢的方向（输入点：他往该踢的方向 50000）差多少，
/// 隔多远，记进日志。
fn kick_check(sim: &mut StableSim<'_>, lee: usize, input: InputTargetV1) {
    let Some(me) = sim.get_entity(lee) else { return };
    let (x, y) = me.pos();
    let here = (x as f64, y as f64);
    let toward = (input.x as f64, input.y as f64);
    let target_id = (0..me.buff_count())
        .filter_map(|i| me.buff_at(i))
        .find_map(|b| b.name().strip_prefix(TARGET).and_then(|id| id.parse::<usize>().ok()));
    let Some(t) = target_id.and_then(|id| sim.get_entity(id)) else { return };
    let (tx, ty) = t.pos();
    let target = (tx as f64, ty as f64);
    let kick = (target.0 - here.0, target.1 - here.1);
    let want = (toward.0 - target.0, toward.1 - target.1);
    let c = (kick.0 * want.0 + kick.1 * want.1) / (kick.0.hypot(kick.1) * want.0.hypot(want.1)).max(1e-9);
    let off = c.clamp(-1.0, 1.0).acos().to_degrees();
    wlog(format!(
        "{} KICK at t+{KICK_AFTER}: Lee {} target {} ({:.0} apart), {off:.0} deg off the planned way: {}",
        head(sim, lee),
        pt(here),
        pt(target),
        dist(here, target),
        if off <= 30.0 { "on target" } else { "OFF" }
    ));
}

/// 一个敌方英雄（突进用）：id、位置、速度、生命比例。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Foe {
    pub id: usize,
    pub at: (f64, f64),
    pub v: (f64, f64),
    pub hp: f64,
}

/// 敌方英雄（带速度）。
fn foes_of(champs: &[Champ], team: usize, vel: &HashMap<usize, (f64, f64)>) -> Vec<Foe> {
    champs
        .iter()
        .filter(|c| c.team != team)
        .map(|c| Foe { id: c.id, at: c.at, v: vel.get(&c.id).copied().unwrap_or_default(), hp: c.hp })
        .collect()
}

/// 李青正对着走的敌方英雄：在走，方向和「李青指向他」差不过 `ENGAGE_COS`。
pub fn walking_at(lee: (f64, f64), v_lee: (f64, f64), foes: &[Foe]) -> Vec<usize> {
    if v_lee.0.hypot(v_lee.1) < MOVING {
        return Vec::new();
    }
    foes.iter().filter(|f| cos(v_lee, (f.at.0 - lee.0, f.at.1 - lee.1)) >= ENGAGE_COS).map(|f| f.id).collect()
}

/// 突进开团的目标和落点：李青这次和上次（`before`）看都正对着他走（`walking_at`）、他离 `ENGAGE_MIN` 以外、
/// 他站着或横着走（朝李青走过来的不用冲；跑开的是追击，只追残血的）、W 够得着（`chase_spot`：落在他身前 `CHASE_STOP`）、
/// 不在他们自己的塔下（`ENGAGE_TOWER_R`，他残血时照冲）、他身边 `ENGAGE_CROWD_R` 内的敌方英雄不到三个
/// （或我方 `allies` 也有人在附近）。几个都行时挑李青最正对着走的那个。对线期（10:00 前）和之后一样挑（0.1.18：以前照
/// 对线纪律附加包 league_lane 的规则少冲，用户把运营钩子连同这条规则一起删了：「删了吧 李青的」）。
#[allow(clippy::too_many_arguments)]
pub fn engage_target<'a>(
    walls: impl Into<Ground<'a>>,
    lee: (f64, f64),
    v_lee: (f64, f64),
    foes: &[Foe],
    before: &[usize],
    allies: &[(f64, f64)],
    their_towers: &[(f64, f64)],
) -> Option<(usize, (f64, f64))> {
    let walls: Ground = walls.into();
    let now = walking_at(lee, v_lee, foes);
    let under = |at: (f64, f64)| their_towers.iter().any(|t| dist(*t, at) <= ENGAGE_TOWER_R);
    foes.iter()
        .filter(|f| now.contains(&f.id) && before.contains(&f.id) && dist(lee, f.at) >= ENGAGE_MIN)
        .filter(|f| !moving_away(lee, f.v, f.at) && !moving_away(f.at, f.v, lee))
        .filter(|f| f.hp <= CHASE_HP || !under(f.at))
        .filter(|f| {
            let crowd = foes.iter().filter(|o| dist(o.at, f.at) <= sk(ENGAGE_CROWD_R)).count();
            crowd < 3 || allies.iter().any(|a| dist(*a, f.at) <= sk(ENGAGE_CROWD_R + 15_000.0))
        })
        .filter_map(|f| chase_spot(walls, lee, f.at).map(|w| (cos(v_lee, (f.at.0 - lee.0, f.at.1 - lee.1)), f.id, w)))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id, w)| (id, w))
}

/// 被动：残血、正在逃的时候 W 顺着逃的方向冲走；追着残血逃跑的敌人时 W 追上去；血量一半以上、一直正对着一个
/// 站着（或横着走）的敌人走时 W 突进开团。`before`：上次看时李青正对着走的敌方英雄。突进了返回目标。
fn hop(
    sim: &mut StableSim<'_>,
    lee: usize,
    champs: &[Champ],
    walls: Ground<'static>,
    foes: &[Foe],
    v_lee: (f64, f64),
    before: &[usize],
) -> Option<usize> {
    let me = sim.get_entity(lee)?;
    if !me.is_alive() || has_buff(sim, lee, CD) || has_cc(sim, lee, &BUSY) {
        return None;
    }
    let team = me.team();
    let mine = champs.iter().find(|c| c.id == lee)?;
    let here = mine.at;
    let foe_at: Vec<(f64, f64)> = foes.iter().map(|c| c.at).collect();
    let closest = foe_at.iter().copied().min_by(|a, b| dist(here, *a).total_cmp(&dist(here, *b)));
    let (spot, why, target) = if mine.hp <= LOW_HP && nearest(here, &foe_at) <= sk(DANGER_R) {
        // 只在他自己正往远离最近那个敌人的方向跑时 W
        let fleeing = closest.is_some_and(|c| moving_away(here, v_lee, c));
        (fleeing.then(|| escape_spot(walls, here, &foe_at, v_lee)).flatten(), "ESCAPE", None)
    } else {
        let prey = foes
            .iter()
            .filter(|c| c.hp <= CHASE_HP && chasing(here, v_lee, c.at, c.v))
            .filter_map(|c| chase_spot(walls, here, c.at).map(|w| (dist(here, c.at), w)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match prey {
            Some((_, w)) => (Some(w), "CHASE", None),
            None if mine.hp >= ENGAGE_HP => {
                let allies: Vec<(f64, f64)> = champs.iter().filter(|c| c.team == team && c.id != lee).map(|c| c.at).collect();
                let hit = engage_target(walls, here, v_lee, foes, before, &allies, &towers(sim, team, false));
                (hit.map(|(_, w)| w), "ENGAGE", hit.map(|(id, _)| id))
            }
            None => (None, "CHASE", None),
        }
    };
    let w = spot?;
    sim.add_buff(lee, &BuffV1::timed(CD, HOP_CD));
    let ticks = w_dash(sim, lee, here, w, sk(HOP_SPEED));
    let what = target.map_or_else(|| why.to_string(), |id| format!("{why} #{id}"));
    wlog(format!(
        "{} {what} W to {} ({:.0} away, {ticks} ticks), hp {:.0}%, running {:.0}/tick, nearest enemy {:.0} -> {:.0}",
        head(sim, lee),
        pt(w),
        dist(here, w),
        mine.hp * 100.0,
        v_lee.0.hypot(v_lee.1),
        nearest(here, &foe_at),
        nearest(w, &foe_at)
    ));
    target
}

// ===================== Q 的出手（选手 AI） =====================

/// 主包的 Q「天音波」：出手第 `Q_WIND` tick 发波，每 tick 飞 `Q_SPEED`、半径 `Q_RADIUS`、飞 `Q_RANGE`，碰到第一个敌人就停。
/// 方向在按下 Q 的那一刻就定了，所以对走动的人要预判。
pub const Q_WIND: f64 = 16.0;
pub const Q_SPEED: f64 = 4_500.0;
pub const Q_RADIUS: f64 = 7_000.0;
pub const Q_RANGE: f64 = 75_000.0;
/// 预判最多往前算多远。
pub const Q_LEAD_CAP: f64 = 30_000.0;
/// 野怪剩这么少血（比例）就不 Q：波到之前它就被打死了。
pub const Q_MONSTER_LOW: f64 = 0.2;
/// 认内置 AI 想 Q 谁：离出手方向那条线（或出手点）这么近的敌人。
pub const Q_PICK_OFF: f64 = 20_000.0;
/// 两次看之间走得比这快的（冲刺、闪现、被击飞）不算走路。
const AI_MAX_WALK: f64 = 2_500.0;

/// 一个敌方单位是什么。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Champion,
    Minion,
    Monster,
}

/// Q 眼里的一个敌方单位：位置、每 tick 的速度、碰撞半径、种类、生命比例。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub id: usize,
    pub at: (f64, f64),
    pub v: (f64, f64),
    pub r: f64,
    pub kind: Kind,
    pub hp: f64,
}

/// Q 怎么处理内置 AI 这一下：照放、改方向（往这个点打）、不放（改成打 / 走向那个目标）、
/// 不放（那条线上什么都没有：改成朝那个方向走——内置 AI 把带冲刺的 Q 当位移用，赶路时会朝走的方向放）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum QPlan {
    Keep,
    Skip(&'static str),
    Wander((f64, f64)),
}

/// 改成走的时候往那个方向走多远。
const WANDER: f64 = 20_000.0;

fn sub(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0 - b.0, a.1 - b.1)
}

/// 点 `p` 在从 `from` 朝单位方向 `d` 的线上：沿线多远、离线多远。
fn along_off(from: (f64, f64), d: (f64, f64), p: (f64, f64)) -> (f64, f64) {
    let v = sub(p, from);
    (v.0 * d.0 + v.1 * d.1, (v.0 * d.1 - v.1 * d.0).abs())
}

/// 内置 AI 的 Q 想打谁：输入是单位就是他；是方向就找离那条线最近的（射程内、`Q_PICK_OFF` 内）；是点就找离那点最近的。
pub fn intended(input: &InputTargetV1, me: (f64, f64), marks: &[Mark]) -> Option<Mark> {
    match InputTargetKindV1::from_code(input.kind) {
        Some(InputTargetKindV1::Target) => marks.iter().find(|m| m.id == input.target_id).copied(),
        Some(InputTargetKindV1::Dir) => {
            let n = (input.dir_x as f64).hypot(input.dir_y as f64);
            if n < 1.0 {
                return None;
            }
            let d = (input.dir_x as f64 / n, input.dir_y as f64 / n);
            marks
                .iter()
                .filter_map(|m| {
                    let (along, off) = along_off(me, d, m.at);
                    (along > 0.0 && along <= sk(Q_RANGE) + m.r && off <= Q_PICK_OFF).then_some((off, m))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, m)| *m)
        }
        Some(InputTargetKindV1::Pos) => {
            let p = (input.x as f64, input.y as f64);
            marks
                .iter()
                .map(|m| (dist(m.at, p), m))
                .filter(|(d, _)| *d <= Q_PICK_OFF)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, m)| *m)
        }
        _ => None,
    }
}

/// 预判：他照现在的速度走，波飞到时他在哪（飞多久看距离，迭代三次；最多往前算 `Q_LEAD_CAP`）。
pub fn lead(me: (f64, f64), m: &Mark) -> (f64, f64) {
    let mut p = m.at;
    for _ in 0..3 {
        let t = Q_WIND + dist(me, p) / sk(Q_SPEED);
        let (mut dx, mut dy) = (m.v.0 * t, m.v.1 * t);
        let n = dx.hypot(dy);
        if n > Q_LEAD_CAP {
            (dx, dy) = (dx * Q_LEAD_CAP / n, dy * Q_LEAD_CAP / n);
        }
        p = (m.at.0 + dx, m.at.1 + dy);
    }
    p
}

/// 从 `me` 往 `aim` 打，在打到 `target` 之前会不会先被别的小兵、野怪挡住（不穿透；挡的是别的英雄就算打中他）。
pub fn blocked(me: (f64, f64), aim: (f64, f64), target: usize, marks: &[Mark]) -> Option<Mark> {
    let n = dist(me, aim).max(1.0);
    let d = ((aim.0 - me.0) / n, (aim.1 - me.1) / n);
    marks
        .iter()
        .filter(|m| m.id != target && m.kind != Kind::Champion)
        .filter_map(|m| {
            let (along, off) = along_off(me, d, m.at);
            (along > 0.0 && along < n && off <= sk(Q_RADIUS) + m.r).then_some((along, m))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, m)| *m)
}

/// 照高手的打法处理内置 AI 这一下 Q：英雄——往他走到的地方打（预判），被小兵挡住或预判后够不着就不放；
/// 小兵——不放（不拿 Q 打走动的兵）；野怪——照放，快死的不放。认不出打谁就照放。
pub fn plan_q(input: &InputTargetV1, me: (f64, f64), marks: &[Mark]) -> (QPlan, Option<Mark>) {
    let Some(t) = intended(input, me, marks) else {
        let n = (input.dir_x as f64).hypot(input.dir_y as f64);
        if InputTargetKindV1::from_code(input.kind) == Some(InputTargetKindV1::Dir) && n >= 1.0 {
            return (QPlan::Wander((input.dir_x as f64 / n, input.dir_y as f64 / n)), None);
        }
        return (QPlan::Keep, None);
    };
    let plan = match t.kind {
        Kind::Champion => {
            // the Q flies toward where he stands now (a Targeting skill: its direction is set at the press)
            let p = lead(me, &t);
            let n = dist(me, t.at).max(1.0);
            let d = ((t.at.0 - me.0) / n, (t.at.1 - me.1) / n);
            if dist(me, p) > sk(Q_RANGE) + t.r {
                QPlan::Skip("he will be out of reach")
            } else if blocked(me, t.at, t.id, marks).is_some() {
                QPlan::Skip("a minion or monster is in the way")
            } else if along_off(me, d, p).1 > sk(Q_RADIUS) + t.r {
                QPlan::Skip("he walks out of the wave")
            } else {
                QPlan::Keep
            }
        }
        Kind::Monster if t.hp <= Q_MONSTER_LOW => QPlan::Skip("the monster dies before the wave lands"),
        Kind::Monster => QPlan::Keep,
        Kind::Minion => QPlan::Skip("no Q on minions"),
    };
    (plan, Some(t))
}

/// 0.1.15: a `Q SKIP` for the same reason within this many ticks of the last one written is the same run (one line).
pub const SKIP_QUIET: usize = 120;

/// 0.1.15: a `Q SKIP` for `why` at `tick` is news - another reason than the last written (`last`: its reason and tick), or
/// `SKIP_QUIET` ticks past it (a tick before it is another match). 0.1.12-0.1.14 went by the unit: the AI alternates
/// between minions, and 252 of the 360 view lines of 11-08 were "no Q on minions".
pub fn skip_news(last: Option<(&'static str, usize)>, why: &'static str, tick: usize) -> bool {
    last.is_none_or(|(w, t0)| w != why || tick < t0 || tick >= t0 + SKIP_QUIET)
}

/// 每个李青一份：上次看到的敌方单位（算速度）。
#[derive(Clone, Default)]
struct LeeAi {
    seen: HashMap<usize, (f64, f64, usize)>,
    /// The last `Q SKIP` written: its reason and tick (0.1.15, `skip_news`; before, the unit: the 10-29 log was 63 %
    /// "Q SKIP ... no Q on minions", every 4 ticks on the same minion); the lines also go by the launch's count (`noted`).
    skipped: Option<(&'static str, usize)>,
}

impl LeeAi {
    /// 场上活着、能选中的敌方单位（英雄、小兵、野怪；不含塔），带上和上次比的速度。
    fn marks(&mut self, sim: &StableSim<'_>, team: usize, tick: usize) -> Vec<Mark> {
        let mut out = Vec::new();
        let mut seen = HashMap::new();
        for i in 0..sim.entity_count() {
            let Some(e) = sim.entity_at(i) else { continue };
            if !e.is_alive() || !e.is_targetable() || e.team() == team || e.is_tower() {
                continue;
            }
            let (x, y) = e.pos();
            let at = (x as f64, y as f64);
            let mut v = (0.0, 0.0);
            if let Some(&(px, py, t)) = self.seen.get(&e.id()) {
                let dt = tick.saturating_sub(t).max(1) as f64;
                let w = ((at.0 - px) / dt, (at.1 - py) / dt);
                if w.0.hypot(w.1) <= AI_MAX_WALK {
                    v = w;
                }
            }
            seen.insert(e.id(), (at.0, at.1, tick));
            let kind = if e.is_champion() {
                Kind::Champion
            } else if e.is_minion() {
                Kind::Minion
            } else {
                Kind::Monster
            };
            let (now, max) = e.hp();
            let hp = if max > 0 { now as f64 / max as f64 } else { 1.0 };
            out.push(Mark { id: e.id(), at, v, r: e.radius() as f64, kind, hp });
        }
        self.seen = seen;
        out
    }
}

impl StablePlayerAi for LeeAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:q")
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name == "league_leesin"
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        let tick = ctx.tick();
        let me_id = ctx.player_id();
        // 先把要用的读出来（sim 借着 ctx，后面还要用 ctx 验输入）
        let (plan, t, me, head_line, shown) = {
            let sim = ctx.sim()?;
            let player = sim.get_player(me_id)?;
            let lee = player.champion()?;
            let (lx, ly) = lee.pos();
            let me = (lx as f64, ly as f64);
            let team = lee.team();
            let lee_id = lee.id();
            let marks = self.marks(&sim, team, tick);
            let base = base?;
            if base.kind != InputKindV1::Skill.code() {
                return None;
            }
            let (plan, t) = plan_q(&base.target, me, &marks);
            (plan, t, me, head(&sim, lee_id), on_screen(&sim))
        };
        match plan {
            QPlan::Keep => {
                // a throw ends a skip: the next skip on him is news
                self.skipped = None;
                if let Some(t) = t.filter(|t| t.kind == Kind::Champion) {
                    if let Some(n) = noted("q throw", shown) {
                        wlog(format!(
                            "{head_line} Q THROW at #{} at {} walking {:.0}/tick: the wave meets him #{n}",
                            t.id,
                            pt(t.at),
                            t.v.0.hypot(t.v.1)
                        ));
                    }
                }
                None
            }
            QPlan::Wander(d) => {
                let to = (me.0 + d.0 * WANDER, me.1 + d.1 * WANDER);
                if noted("q wander", shown).is_some() {
                    wlog(format!("{head_line} Q SKIP: nothing on that line, walks on toward {}", pt(to)));
                }
                Some(InputV1::move_to(to.0.round().max(0.0) as u64, to.1.round().max(0.0) as u64))
            }
            QPlan::Skip(why) => {
                let t = t?;
                let attack = InputV1::action(InputKindV1::Attack, InputTargetV1::target(t.id));
                let input = if ctx.is_valid_input(&attack) {
                    attack
                } else {
                    InputV1::move_to(t.at.0.round().max(0.0) as u64, t.at.1.round().max(0.0) as u64)
                };
                // 0.1.15: one line per reason and SKIP_QUIET ticks, whichever unit the AI picked this time
                if skip_news(self.skipped, why, tick) {
                    self.skipped = Some((why, tick));
                    if noted("q skip", shown).is_some() {
                        wlog(format!("{head_line} Q SKIP #{} {:?} at {}: {why}", t.id, t.kind, pt(t.at)));
                    }
                }
                Some(input)
            }
        }
    }
}

// ===================== 注册 =====================

struct Insec;
impl StableEffectType for Insec {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        insec(sim, caster, input);
    }
}

struct Follow;
impl StableEffectType for Follow {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, _: InputTargetV1) {
        follow(sim, caster);
    }
}

struct KickCheck;
impl StableEffectType for KickCheck {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        kick_check(sim, caster, input);
    }
}

struct Dash;
impl StableEffectType for Dash {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        dash(sim, caster, input);
    }
}

/// 每个李青一份：上一 tick 的冷却（普攻、Q、E、R）、最近一次出手后多久内不 W、上次看到英雄们在哪。
#[derive(Clone, Default)]
struct Hop {
    last: Option<(usize, usize, usize, usize)>,
    quiet_until: usize,
    seen: HashMap<usize, (f64, f64, usize)>,
    /// 按了 Q 的那一 tick（还没看到 Q2 飞踢 = 还不知道打没打中）。
    q_cast: Option<usize>,
    /// 上次看时李青正对着走的敌方英雄（突进要连着两次）。
    walking_at: Vec<usize>,
    /// 突进的目标和那一 tick（还没看到李青在他身边出手）。
    engage: Option<(usize, usize)>,
}

/// Q 按下后这么久还没飞踢（Q2）就算打空：第 16 tick 发波，飞满射程 17 tick，打中后 12 tick 飞踢。
pub const Q_VERDICT: usize = 50;

fn anim_playing(sim: &StableSim<'_>, id: usize, name: &str) -> bool {
    sim.get_entity(id).is_some_and(|e| {
        (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| c.kind == CcKindV1::Animation.code() && c.name() == name))
    })
}

impl Hop {
    /// 记下活着的英雄们在哪，返回和上次比每 tick 的速度（冲刺、闪现那种不算）。
    fn track(&mut self, sim: &StableSim<'_>, tick: usize) -> HashMap<usize, (f64, f64)> {
        let mut vel = HashMap::new();
        let mut seen = HashMap::new();
        for i in 0..sim.entity_count() {
            let Some(e) = sim.entity_at(i) else { continue };
            if !e.is_champion() || !e.is_alive() {
                continue;
            }
            let (x, y) = e.pos();
            let at = (x as f64, y as f64);
            if let Some(&(px, py, t)) = self.seen.get(&e.id()) {
                let dt = tick.saturating_sub(t);
                let v = ((at.0 - px) / dt.max(1) as f64, (at.1 - py) / dt.max(1) as f64);
                if (1..=2 * AUTO_EVERY).contains(&dt) && v.0.hypot(v.1) <= MAX_WALK {
                    vel.insert(e.id(), v);
                }
            }
            seen.insert(e.id(), (at.0, at.1, tick));
        }
        self.seen = seen;
        vel
    }
}

/// 冷却从上一 tick 跳高了 = 这一 tick 刚出手；返回之后多久内不 W。
pub fn cast_quiet(last: (usize, usize, usize, usize), now: (usize, usize, usize, usize)) -> usize {
    let started = |a: usize, b: usize| b > a;
    let mut quiet = 0;
    if started(last.0, now.0) {
        quiet = quiet.max(AFTER_ATTACK);
    }
    if started(last.1, now.1) || started(last.2, now.2) {
        quiet = quiet.max(AFTER_SKILL);
    }
    if started(last.3, now.3) {
        quiet = quiet.max(AFTER_ULT);
    }
    quiet
}

impl StablePassive for Hop {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, player: usize, entity: usize) {
        let tick = sim.tick();
        // 这一 tick 刚出手（普攻、Q、E、R）
        let mut struck = false;
        if let Some(now) = sim.get_player(player).and_then(|p| p.cooldowns()) {
            if let Some(last) = self.last {
                let quiet = cast_quiet(last, now);
                if quiet > 0 {
                    self.quiet_until = self.quiet_until.max(tick + quiet);
                    struck = true;
                }
                // 按了 Q（R 里自带的那一下不算：R 的冷却同时跳）
                if now.1 > last.1 && now.3 <= last.3 {
                    self.q_cast = Some(tick);
                }
            }
            self.last = Some(now);
        }
        // Q 打中没有：出了 Q2 飞踢就是打中了，`Q_VERDICT` tick 还没有就是打空
        if let Some(t0) = self.q_cast {
            if anim_playing(sim, entity, "q2") {
                self.q_cast = None;
                if let Some(n) = noted("q landed", false) {
                    wlog(format!("{} Q LANDED (Q2 after {} ticks) #{n}", head(sim, entity), tick - t0));
                }
            } else if tick > t0 + Q_VERDICT {
                self.q_cast = None;
                if let Some(n) = noted("q missed", false) {
                    wlog(format!("{} Q MISSED #{n}", head(sim, entity)));
                }
            }
        }
        // 突进之后：李青在他身边出手了就算打上了，`ENGAGE_WATCH` tick 还没有就是白冲了
        if let Some((id, t0)) = self.engage {
            let gap = match (sim.get_entity(entity), sim.get_entity(id).filter(|t| t.is_alive())) {
                (Some(me), Some(t)) => {
                    let ((ax, ay), (bx, by)) = (me.pos(), t.pos());
                    Some(dist((ax as f64, ay as f64), (bx as f64, by as f64)))
                }
                _ => None,
            };
            let verdict = match gap {
                None => Some(format!("ENGAGE #{id}: he is dead or gone after {} ticks", tick - t0)),
                Some(d) if struck && d <= ENGAGE_NEAR => Some(format!("ENGAGE FOUGHT #{id} after {} ticks ({d:.0} apart)", tick - t0)),
                Some(d) if tick > t0 + ENGAGE_WATCH => Some(format!("ENGAGE WASTED #{id}: no hit in {ENGAGE_WATCH} ticks, {d:.0} from him")),
                _ => None,
            };
            if let Some(v) = verdict {
                self.engage = None;
                wlog(format!("{} {v}", head(sim, entity)));
            }
        }
        if tick % AUTO_EVERY == 0 {
            let vel = self.track(sim, tick);
            let (champs, walls) = scan(sim);
            let v_lee = vel.get(&entity).copied().unwrap_or_default();
            let foes = sim.get_entity(entity).map(|e| foes_of(&champs, e.team(), &vel)).unwrap_or_default();
            let here = champs.iter().find(|c| c.id == entity).map(|c| c.at);
            let now_at = here.map(|h| walking_at(h, v_lee, &foes)).unwrap_or_default();
            let before = std::mem::replace(&mut self.walking_at, now_at);
            if tick >= self.quiet_until {
                if let Some(id) = hop(sim, entity, &champs, walls, &foes, v_lee, &before) {
                    self.engage = Some((id, tick));
                }
            }
        }
    }
}

/// Everything this add-on registers, into `module`: its own DLL's (`init`) or league_addons' (all add-ons in one).
pub fn register(host: &StableHost, module: &mut StableMod) {
    // 上一次启动的日志留一份（.prev.log），重启游戏不丢
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (W dash, no ward, Q timing, Resonating Strike by missing health) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_effect(format!("{ID}:insec"), Insec);
    module.add_native_effect(format!("{ID}:dash"), Dash);
    module.add_native_effect(format!("{ID}:kick_check"), KickCheck);
    module.add_native_effect(format!("{ID}:follow"), Follow);
    for (site, dmg, ratio) in Q2_SITES {
        module.add_native_effect(format!("{ID}:{site}"), Q2 { site, dmg, ratio });
    }
    module.add_player_input_ai(LeeAi::default());
    module.add_native_passive(format!("{ID}:hop"), Hop::default());
    host.log(LogLevel::Info, "league_leesin_hop v1 loaded (Lee Sin's W dashes to a spot).");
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

    /// League: Resonating Strike "increased by 0% – 100% (based on target's missing health)".
    #[test]
    fn resonating_strike_grows_with_the_missing_health() {
        // 35 + 70% of 200 AD = 175: a full target takes nothing more, half health +50%, nearly dead almost double
        assert_eq!(q2_bonus(35, 70, 200, 1000, 1000), 0);
        assert_eq!(q2_bonus(35, 70, 200, 500, 1000), 87);
        assert_eq!(q2_bonus(35, 70, 200, 1, 1000), 174);
        assert_eq!(q2_bonus(50, 100, 100, 250, 1000), 112);
        assert_eq!(q2_bonus(35, 70, 200, 1200, 1000), 0);
        assert_eq!(q2_bonus(35, 70, 200, 0, 0), 0);
    }

    /// The copy: every Resonating Strike asks its native first (before the strike's own Attack, whose numbers are
    /// Q2_SITES'), the attack untouched.
    #[test]
    fn the_copy_asks_every_resonating_strike() {
        let copy = include_str!("../override/league_leesin.data_champion").replace("\r\n", "\n");
        for (site, dmg, ratio) in Q2_SITES {
            let r = format!("\"effect_ref\": \"{ID}:{site}\"");
            assert_eq!(copy.matches(&r).count(), 1, "{site}");
            let after = &copy[copy.find(&r).unwrap()..];
            let attack = after.find("\"type\": \"Attack\"").expect("the strike's Attack");
            assert!(after[attack..attack + 300].contains(&format!("\"damage\": {dmg},")) &&
                    after[attack..attack + 300].contains(&format!("\"attack_ratio\": {ratio}")), "{site}: {}", &after[attack..attack + 300]);
        }
        let main = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../league/champion/league_leesin.data_champion"))
            .unwrap().replace("\r\n", "\n");
        let attack_of = |t: &str| {
            let at = t.find("\n  \"attack\": ").unwrap();
            let rest = &t[at + 1..];
            rest[..rest[1..].find("\n  \"").unwrap() + 1].trim_end_matches(['\n', ',']).to_string()
        };
        assert_eq!(attack_of(&main), attack_of(&copy), "the copy's attack differs from the main pack's");
    }

    /// 0.1.15 (the 11-08 logs: 252 of 360 view lines "no Q on minions" - the AI alternates between minions, and the line
    /// was deduped by the unit): one line per reason and `SKIP_QUIET` ticks.
    #[test]
    fn q_skips_dedupe_by_reason_and_window() {
        let minions = "no Q on minions";
        assert!(skip_news(None, minions, 9_000));
        // the AI picks minion #40, #41, #40 ... every 4 ticks: one line
        let last = Some((minions, 9_000));
        assert!((9_004..9_000 + SKIP_QUIET).step_by(4).all(|t| !skip_news(last, minions, t)));
        assert!(skip_news(last, minions, 9_000 + SKIP_QUIET), "a new window");
        assert!(skip_news(last, "he will be out of reach", 9_004), "another reason is news");
        assert!(skip_news(last, minions, 100), "an earlier tick: another match");
    }

    #[test]
    fn the_insec_dash_lands_behind_the_target() {
        // 地图中央是空地：落在目标背后 15000
        let (w, _) = behind_spot(true, (440_000.0, 480_000.0), (480_000.0, 480_000.0), (1.0, 0.0)).unwrap();
        assert!((w.0 - 495_000.0).abs() < 1.0 && (w.1 - 480_000.0).abs() < 1.0, "{w:?}");
        // 目标背靠第 12 行那段横墙（y 384000 起）：背后 15000 在墙里，往近挪
        let target = (272_000.0, 375_000.0);
        let (w, _) = behind_spot(true, (272_000.0, 330_000.0), target, (0.0, 1.0)).unwrap();
        assert!(!is_wall(w.0, w.1) && w.1 < 384_000.0 && dist(w, target) >= BEHIND_MIN, "{w:?}");
        // 贴着墙，背后（转 30° 也）一点地方都没有：落不了脚
        assert!(behind_spot(true, (272_000.0, 340_000.0), (272_000.0, 382_000.0), (0.0, 1.0)).is_none());
        // 别的地图不查墙
        assert!(behind_spot(false, (272_000.0, 340_000.0), (272_000.0, 382_000.0), (0.0, 1.0)).is_some());
    }

    fn mark(id: usize, x: f64, y: f64, kind: Kind) -> Mark {
        Mark { id, at: (x, y), v: (0.0, 0.0), r: 5_000.0, kind, hp: 1.0 }
    }

    #[test]
    fn q_is_thrown_when_the_wave_still_meets_him() {
        let me = (400_000.0, 480_000.0);
        // standing still 50000 east: throw
        let (plan, t) = plan_q(&InputTargetV1::dir(50_000, 0), me, &[mark(7, 450_000.0, 480_000.0, Kind::Champion)]);
        assert_eq!((plan, t.unwrap().id), (QPlan::Keep, 7));
        // walking straight at Lee (along the line): the wave meets him, throw
        let toward = Mark { v: (-600.0, 0.0), ..mark(7, 450_000.0, 480_000.0, Kind::Champion) };
        assert_eq!(plan_q(&InputTargetV1::target(7), me, &[toward]).0, QPlan::Keep);
        // walking across the line fast (north 1000 a tick): he walks out of the wave, wait
        let across = Mark { v: (0.0, -1_000.0), ..mark(7, 450_000.0, 480_000.0, Kind::Champion) };
        assert_eq!(plan_q(&InputTargetV1::target(7), me, &[across]).0, QPlan::Skip("he walks out of the wave"));
        // a minion on the line to him: no
        let minion = mark(9, 425_000.0, 482_000.0, Kind::Minion);
        let (plan, _) = plan_q(&InputTargetV1::dir(50_000, 0), me, &[mark(7, 450_000.0, 480_000.0, Kind::Champion), minion]);
        assert_eq!(plan, QPlan::Skip("a minion or monster is in the way"));
        // running away too fast: out of reach
        let runner = Mark { v: (2_000.0, 0.0), ..mark(7, 465_000.0, 480_000.0, Kind::Champion) };
        assert!(matches!(plan_q(&InputTargetV1::target(7), me, &[runner]).0, QPlan::Skip(_)));
    }

    /// 0.1.18: no lane-phase rule any more (league_lane is gone): the same picks before and after 10:00.
    #[test]
    fn lee_picks_the_same_targets_before_and_after_ten_minutes() {
        let lee = (480_000.0, 480_000.0);
        let him = Foe { id: 7, at: (520_000.0, 480_000.0), v: (0.0, 0.0), hp: 1.0 };
        let go = |foes: &[Foe], allies: &[(f64, f64)], towers: &[(f64, f64)]| {
            engage_target(true, lee, (900.0, 0.0), foes, &[7], allies, towers)
        };
        // his tower 60000 behind him: beyond ENGAGE_TOWER_R - Lee goes (the lane rule stopped him here before 10:00)
        let tower = [(580_000.0, 480_000.0)];
        assert!(go(&[him], &[], &tower).is_some());
        // a second enemy beside him and nobody of ours: still fewer than three, Lee goes
        let mate = Foe { id: 8, at: (530_000.0, 470_000.0), v: (0.0, 0.0), hp: 1.0 };
        assert!(go(&[him, mate], &[], &[]).is_some());
        // right under his tower (inside ENGAGE_TOWER_R) a healthy target is left alone, a low one is not
        let close = [(545_000.0, 480_000.0)];
        assert!(go(&[him], &[], &close).is_none());
        assert!(go(&[Foe { hp: 0.2, ..him }], &[], &close).is_some());
    }

    #[test]
    fn q_leaves_minions_and_dying_monsters_alone() {
        let me = (400_000.0, 480_000.0);
        let (plan, t) = plan_q(&InputTargetV1::dir(1, 0), me, &[mark(3, 440_000.0, 485_000.0, Kind::Minion)]);
        assert_eq!((plan, t.unwrap().id), (QPlan::Skip("no Q on minions"), 3));
        let camp = mark(4, 440_000.0, 480_000.0, Kind::Monster);
        assert_eq!(plan_q(&InputTargetV1::target(4), me, &[camp]).0, QPlan::Keep);
        let dying = Mark { hp: 0.1, ..camp };
        assert!(matches!(plan_q(&InputTargetV1::target(4), me, &[dying]).0, QPlan::Skip(_)));
        // 那条线上什么都没有（内置 AI 赶路时朝走的方向放）：不放，改成朝那边走
        assert_eq!(plan_q(&InputTargetV1::dir(0, 1), me, &[camp]).0, QPlan::Wander((0.0, 1.0)));
        // 对一个认不出的单位放：照放
        assert_eq!(plan_q(&InputTargetV1::target(99), me, &[camp]).0, QPlan::Keep);
        // 认人：方向上离线最近的；点上离点最近的
        let a = mark(1, 450_000.0, 470_000.0, Kind::Champion);
        let b = mark(2, 450_000.0, 489_000.0, Kind::Champion);
        assert_eq!(intended(&InputTargetV1::dir(50_000, -9_000), me, &[a, b]).unwrap().id, 1);
        assert_eq!(intended(&InputTargetV1::pos(450_000, 488_000), me, &[a, b]).unwrap().id, 2);
    }

    #[test]
    fn a_fresh_cast_keeps_w_quiet() {
        let idle = (0, 0, 0, 0);
        assert_eq!(cast_quiet(idle, idle), 0);
        assert_eq!(cast_quiet(idle, (64, 0, 0, 0)), AFTER_ATTACK);
        assert_eq!(cast_quiet(idle, (0, 360, 0, 0)), AFTER_SKILL);
        assert_eq!(cast_quiet(idle, (0, 0, 420, 0)), AFTER_SKILL);
        assert_eq!(cast_quiet(idle, (64, 360, 0, 3000)), AFTER_ULT);
        // 冷却在往下走：没有新的出手
        assert_eq!(cast_quiet((30, 200, 100, 2000), (29, 199, 99, 1999)), 0);
    }

    #[test]
    fn escape_runs_away_and_chase_stops_short() {
        let me = (480_000.0, 480_000.0);
        let foes = [(450_000.0, 480_000.0), (460_000.0, 500_000.0)];
        // 他正往东北跑：W 也往那边（左右 60° 内）
        let w = escape_spot(true, me, &foes, (700.0, -700.0)).unwrap();
        assert!(nearest(w, &foes) >= nearest(me, &foes) + 15_000.0 && w.0 > me.0 && w.1 < me.1, "{w:?}");
        assert!(dist(me, w) >= HOP_MIN && dist(me, w) <= HOP_RANGE + 1.0);
        assert!(cos((w.0 - me.0, w.1 - me.1), (700.0, -700.0)) >= ALONG_COS);
        // 往敌人那边跑（在打）：那个方向没有能逃的点
        assert!(escape_spot(true, me, &foes, (-900.0, 0.0)).is_none());
        // 追：停在他身前 8000
        let target = (530_000.0, 480_000.0);
        let w = chase_spot(true, me, target).unwrap();
        assert!((dist(w, target) - CHASE_STOP).abs() < 1.0);
        // 近了直接打，远了摸不着
        assert!(chase_spot(true, me, (500_000.0, 480_000.0)).is_none());
        assert!(chase_spot(true, me, (560_000.0, 480_000.0)).is_none());
    }

    #[test]
    fn the_kick_sends_him_to_lees_team() {
        let him = (480_000.0, 480_000.0);
        let lee = (520_000.0, 480_000.0);
        // 队友在西边：往西踢；李青在东边 = 已经在他背后
        let (k, why) = kick_dir(him, lee, &[(400_000.0, 470_000.0), (410_000.0, 490_000.0)], &[(480_000.0, 700_000.0)]);
        assert_eq!(why, "allies");
        assert!(k.0 < -0.99, "{k:?}");
        // 队友太远（100000 外）：朝最近的己方塔（南边）
        let (k, why) = kick_dir(him, lee, &[(300_000.0, 480_000.0)], &[(480_000.0, 700_000.0), (900_000.0, 900_000.0)]);
        assert_eq!(why, "tower");
        assert!(k.1 > 0.99, "{k:?}");
        // 都没有：踢回李青这边
        let (k, why) = kick_dir(him, lee, &[], &[]);
        assert_eq!(why, "back");
        assert!(k.0 > 0.99, "{k:?}");
        // 他背后（往北）落脚点；那里是墙就转一点找（第 3 行第 15-21 列是墙：y 96000-128000）
        let (w, dir) = behind_spot(true, (480_000.0, 150_000.0), (560_000.0, 140_000.0), (0.0, -1.0)).unwrap();
        assert!(!is_wall(w.0, w.1) && dist(w, (560_000.0, 140_000.0)) >= BEHIND_MIN - 1.0, "{w:?} {dir:?}");
    }

    #[test]
    fn the_follow_mark_round_trips() {
        let name = follow_name(41, (0.6, -0.8), 12_345.0);
        assert_eq!(name, "league_leesin_hop_follow:41:600:-800:123");
        let (id, dir, keep) = parse_follow(&name).unwrap();
        assert_eq!((id, keep), (41, 12_300.0));
        assert!((dir.0 - 0.6).abs() < 1e-9 && (dir.1 + 0.8).abs() < 1e-9);
        assert!(follow_name(u32::MAX as usize, (-0.999, 0.999), 999_999.0).len() <= BUFF_NAME_CAP);
        assert!(parse_follow("league_leesin_hop_target:41").is_none());
        let w = follow_spot(true, (489_000.0, 480_000.0), (1.0, 0.0), BEHIND);
        assert!((w.0 - (489_000.0 + BEHIND)).abs() < 1.0 && (w.1 - 480_000.0).abs() < 1.0, "{w:?}");
    }

    #[test]
    fn engage_closes_in_on_who_he_walks_at() {
        let lee = (480_000.0, 480_000.0);
        let him = Foe { id: 7, at: (520_000.0, 480_000.0), v: (0.0, 0.0), hp: 1.0 };
        let go = |foes: &[Foe], before: &[usize], allies: &[(f64, f64)], towers: &[(f64, f64)]| {
            engage_target(true, lee, (900.0, 0.0), foes, before, allies, towers)
        };
        // 李青一直往东走、他站着、40000：冲到他身前 8000
        let (id, w) = go(&[him], &[7], &[], &[]).unwrap();
        assert_eq!(id, 7);
        assert!((w.0 - 512_000.0).abs() < 1.0 && (w.1 - 480_000.0).abs() < 1.0, "{w:?}");
        // 他横着走（往北）：照冲
        assert!(go(&[Foe { v: (0.0, -900.0), ..him }], &[7], &[], &[]).is_some());
        // 上次看时还没朝他走（刚转过来 / 路过）：不冲
        assert!(go(&[him], &[], &[], &[]).is_none());
        // 站着不动 / 往回走 / 斜着走（偏 45°）：不冲
        assert!(engage_target(true, lee, (0.0, 0.0), &[him], &[7], &[], &[]).is_none());
        assert!(engage_target(true, lee, (-900.0, 0.0), &[him], &[7], &[], &[]).is_none());
        assert!(engage_target(true, lee, (700.0, 700.0), &[him], &[7], &[], &[]).is_none());
        // 他朝李青走过来（不冲也碰上）/ 他跑开（满血的不追）：不冲
        assert!(go(&[Foe { v: (-900.0, 0.0), ..him }], &[7], &[], &[]).is_none());
        assert!(go(&[Foe { v: (900.0, 0.0), ..him }], &[7], &[], &[]).is_none());
        // 他在他们的塔下：不冲；残血照冲
        let tower = [(545_000.0, 480_000.0)];
        assert!(go(&[him], &[7], &[], &tower).is_none());
        assert!(go(&[Foe { hp: 0.2, ..him }], &[7], &[], &tower).is_some());
        // 他身边还有两个人：不冲；我方也有人在那边：冲（挑最正对着的那个）
        let pack = [him, Foe { id: 8, at: (530_000.0, 470_000.0), ..him }, Foe { id: 9, at: (530_000.0, 495_000.0), ..him }];
        assert!(go(&pack, &[7, 8, 9], &[], &[]).is_none());
        assert_eq!(go(&pack, &[7, 8, 9], &[(515_000.0, 500_000.0)], &[]).map(|h| h.0), Some(7));
        // 近了（出了平 A 射程走几步就到）/ 太远（够不着）：不冲
        assert!(go(&[Foe { at: (510_000.0, 480_000.0), ..him }], &[7], &[], &[]).is_none());
        assert!(go(&[Foe { at: (560_000.0, 480_000.0), ..him }], &[7], &[], &[]).is_none());
    }

    #[test]
    fn w_only_follows_where_he_is_already_going() {
        let lee = (480_000.0, 480_000.0);
        let him = (530_000.0, 480_000.0);
        // 他往东跑开、李青往东追：在追
        assert!(chasing(lee, (900.0, 0.0), him, (900.0, 0.0)));
        // 他朝李青走过来（来打架）、李青站着、李青往回走：都不算
        assert!(!chasing(lee, (900.0, 0.0), him, (-900.0, 0.0)));
        assert!(!chasing(lee, (0.0, 0.0), him, (900.0, 0.0)));
        assert!(!chasing(lee, (-900.0, 0.0), him, (900.0, 0.0)));
        // 走得太慢不算在跑
        assert!(!chasing(lee, (200.0, 0.0), him, (900.0, 0.0)));
        // 逃：李青往远离敌人的方向跑
        let foe = (450_000.0, 480_000.0);
        assert!(moving_away(lee, (900.0, 300.0), foe));
        assert!(!moving_away(lee, (-900.0, 0.0), foe) && !moving_away(lee, (0.0, 900.0), foe));
    }

    /// A Rift-sized walls file as the author lays it out (355 x 356 cells of 60000/11 from x = 30000/11), its own border
    /// cells walls, plus every cell in columns `xs`, rows `ys`.
    fn rift_file(xs: std::ops::Range<usize>, ys: std::ops::Range<usize>) -> Walls {
        let rows: Vec<String> = (0..356)
            .map(|y| {
                (0..355)
                    .map(|x| {
                        let border = x == 0 || y == 0 || x == 354 || y == 355;
                        if border || (xs.contains(&x) && ys.contains(&y)) { '#' } else { '.' }
                    })
                    .collect()
            })
            .collect();
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        let side = Map::Rift.extent();
        Walls::from_rows(&rows, 60_000.0 / 11.0, (30_000.0 / 11.0, 0.0), (side, side))
    }

    #[test]
    fn on_the_rift_the_insec_lands_past_960000_and_short_of_its_walls() {
        // he backs onto a Rift wall from row 240 on (y 1309091), columns 230-245 (x 1257273-1344545)
        let walls = rift_file(230..246, 240..250);
        let (lee, target) = ((1_300_000.0, 1_260_000.0), (1_300_000.0, 1_300_000.0));
        // the game's own map ends at 960000: no room behind him at all out here, walls or not
        assert!(behind_spot(true, lee, target, (0.0, 1.0)).is_none() && behind_spot(false, lee, target, (0.0, 1.0)).is_none());
        let (w, _) = behind_spot(Ground::Rift(Some(&walls)), lee, target, (0.0, 1.0)).unwrap();
        assert!(!walls.is_wall(w.0, w.1) && w.1 < 1_309_091.0 && dist(w, target) >= BEHIND_MIN, "{w:?}");
        assert_eq!(follow_spot(Ground::Rift(Some(&walls)), target, (0.0, 1.0), BEHIND), w);
        // no walls file: nothing known in the way, the whole BEHIND
        let (w, _) = behind_spot(Ground::Rift(None), lee, target, (0.0, 1.0)).unwrap();
        assert!((w.1 - (target.1 + BEHIND)).abs() < 1.0, "{w:?}");
        // the game's own wall at row 12 (y 384000-416000) is open ground on the Rift: the whole BEHIND there too
        let empty = rift_file(0..0, 0..0);
        let (w, _) = behind_spot(Ground::Rift(Some(&empty)), (272_000.0, 330_000.0), (272_000.0, 375_000.0), (0.0, 1.0)).unwrap();
        assert!((w.1 - 390_000.0).abs() < 1.0 && is_wall(w.0, w.1), "{w:?}");
    }

    #[test]
    fn on_the_rift_w_runs_and_chases_by_its_walls() {
        let me = (1_300_000.0, 1_000_000.0);
        let foes = [(1_270_000.0, 1_000_000.0), (1_280_000.0, 1_020_000.0)];
        // the game's own map: past its end, no spot
        assert!(escape_spot(true, me, &foes, (900.0, 0.0)).is_none());
        let w = escape_spot(Ground::Rift(None), me, &foes, (900.0, 0.0)).unwrap();
        assert!(w.0 > me.0 + HOP_MIN - 1.0 && nearest(w, &foes) >= nearest(me, &foes) + 15_000.0, "{w:?}");
        // a Rift wall 33600 east (columns 244-249: x 1333636-1366364): he stops short of it
        let walls = rift_file(244..250, 170..200);
        let w = escape_spot(Ground::Rift(Some(&walls)), me, &foes, (900.0, 0.0)).unwrap();
        assert!(!walls.is_wall(w.0, w.1) && w.0 < 1_333_637.0, "{w:?}");
        // never past the Rift's edge (no walls file: the edge is the only wall)
        let side = Map::Rift.extent();
        let edge = (side - 25_000.0, 800_000.0);
        let w = escape_spot(Ground::Rift(None), edge, &[(side - 50_000.0, 800_000.0)], (900.0, 0.0)).unwrap();
        assert!(Ground::Rift(None).on_map(w) && w.0 < side, "{w:?}");
        // a Rift wall between him and his prey (columns 232-234: x 1268182-1284545): no chase through it
        let walls = rift_file(232..235, 210..230);
        let (lee, prey) = ((1_250_000.0, 1_200_000.0), (1_290_000.0, 1_200_000.0));
        assert!(chase_spot(Ground::Rift(Some(&walls)), lee, prey).is_none());
        assert!(chase_spot(Ground::Rift(None), lee, prey).is_some());
        assert!(!path_free(Ground::Rift(Some(&walls)), lee, prey) && path_free(Ground::Rift(None), lee, prey));
        assert!(!path_free(Ground::Rift(None), (side - 1_000.0, 5_000.0), (side + 1_000.0, 5_000.0)), "off the Rift");
    }
}
