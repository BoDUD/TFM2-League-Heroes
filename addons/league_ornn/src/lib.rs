//! 奥恩附加包（用户 2026-10-21：「技能方案 A」「做附加包」「有连招要做连招」）。主包保持纯数据；`mod.override_info` 把主包的
//! 奥恩换成 `override/` 里的副本（`make_override.py` 用 tools/kit/build_ornn.py 的 `native=1` 生成：技能、时机一字不改，只有下面
//! 几处换成本包的原生效果），本包补数据做不到的事（英雄联盟的规则）：
//!
//! - **熔岩柱是真的地形**（原生效果 `league_ornn:pillar`，火山突堑的裂隙到头时）：柱子立在裂隙的尽头，`Q_LIFE` tick；
//!   立起时站在上面的单位被推开，之后谁（两边的英雄、小兵、野怪，他自己也算）的中心进了柱子（`PILLAR_R` + 单位半径）：走路的
//!   贴着柱子的边绕过去，冲刺的放回上一 tick 的位置。柱子的位置记在他身上的 buff 名里（`league_ornn_pillar@x,y`），被动读它：同一局的两份预模拟各记各的。
//!   主包：柱子只是画面，冲撞读他身上的 `league_ornn_q_pillar`。
//! - **撞上柱子或墙才地震**（原生效果 `league_ornn:from` 记冲撞的起点、`league_ornn:charge` 在撞上目标时判断）：撞上的那一刻
//!   柱子离他不到 `E_QUAKE_R` + `PILLAR_R`，或沿冲撞的方向 `WALL_REACH` 内是墙（卡蜜尔附加包的墙格、5v5 地图的四边；峡谷地图上
//!   是峡谷的墙格，`game_places::terrain`，没有墙体文件时只有地图四边外算墙），就给他挂 1 tick 后数据读的
//!   `league_ornn_e_quake_go`（周围击飞、伤害、易碎），柱子碎掉。主包：Q 后 4 秒内的冲撞都算撞上柱子。
//! - **易碎记在每个英雄身上**（原生效果 `league_ornn:shatter`，普攻打中时）：只有身上带着 `league_ornn_brittle` 的英雄被引爆：
//!   最大生命 `BR_HP`% 真实伤害、击飞 `BR_UP` tick、从他身边击退 `BR_KB_SPEED` x `BR_KB_T`，易碎随之去掉。主包：W / E / R
//!   打中英雄后他的下一下普攻打中任何英雄都引爆。
//! - **活体锻炉照英雄联盟**（被动 `league_ornn:forge`，`forge.rs`；用户：「有装备系统吧 你可以加强装备属性吧」「你也要能兼容mod的装备啊」，
//!   0.4.0：「奥恩锻造会强化所有装备 而不是和lol一样」「4+6 mod兼容吗 创意工坊的」）：每 `FORGE_EVERY` tick 读每个友方选手的装备。
//!   他自己的被动：装备的护甲、魔抗、生命 +`P_ITEM`%，每锻造过一件杰作再 +`P_STEP`%。**锻造杰作**一共 5 件、每人一件：他自己
//!   `P_MASTER_LV` 级（英雄联盟 13 级），队友 10、10、11、12 级（英雄联盟 14–17 级）按下路、中路、打野、上路、辅助的先后；锻造的是
//!   装备栏里第一件**传说装备**，只有这一件的主属性 +`P_MASTER`%。开局就有的东西（4+6 装备 mod 的符文、出门装）不锻造、不算进被动；
//!   传说装备按引擎装备表的阶认（最高两阶），表拿不到时查名单（游戏自带的第 4、5 阶、Riot 装备 mod 的传说装备和 `radiant_` 光辉版）。
//!   装备的属性从身上的装备 buff 读（名字等于 key 的永久 buff；4+6 装备 mod 的是 `item_owned_…`，0.4.4），4+6 的读不到再查它
//!   自带的装备目录，最后才退回游戏的装备表 `ITEMS`（`forge::item_stats`，日志 `SOURCE`）。只补差额的永久 buff（重挂生命会掉血）。
//!   0.3.x 是对全部装备按百分比加（他自己 +20%、9 级满装 +35%，满装的队友 +10%），4+6 装备 mod 的符文也一起加。
//!   主包：护甲、魔抗 +10%、生命 +6%（数据读不到装备）。
//! - **锻造看得见**（`fx.rs`，用户 2026-11-01：「锻造后装备上加点特效？不然看不出啊」，选了样式 2）：比赛下方玩家栏里锻造成杰作的
//!   那一件装备的图标外一圈金色光晕、右下角一个小铁砧（他自己的亮、队友的淡），刚锻造时闪一下金光；按屏幕上的比赛时钟画，
//!   只画屏幕上那一场的（AI 钩子 `league_ornn:screen` 记屏幕在放哪一个模拟）。
//! - **连招**（AI 钩子 `league_ornn:combo`，`combo.rs`）：AI 想放 E 而 Q 好着时先放 Q 立柱（Q → E）；柱子立着、E 好了、
//!   柱子旁边有敌方英雄时替 AI 按 E 撞过去；身边有易碎的英雄时普攻改打他。
//!
//! 数字是主包参数表 P 的同名项（大写）；`make_override.py` 生成副本时核对，不一致就停。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_ornn.log`，每次启动游戏重写，上一次的留在 .prev.log：
//! `SPAWN`、`PILLAR`（立柱、推开）、`HOLD` / `PUSH`（第一次挡住一个单位）、`HELD`（柱子倒了：挡过几个单位、多少 tick）、`CHARGE`（撞柱 / 撞墙 / 没撞）、`BROKEN`（柱子碎了）、
//! `SHATTER`（引爆易碎）、`Q FIRST` / `E PILLAR` / `BRITTLE`（连招），限了条数（整个游戏一个计数）；`ITEMS`（友方玩家的装备：
//! 哪些开局就有、哪些算传说装备、第一件是哪件，变了才记：你看的那场每条都记，预模拟限条数）、`TIERS`（引擎的装备表：几件、几阶）、
//! `MASTERWORK`（锻造了谁的哪一件，第几件）、`FORGE`（加在谁身上多少）；锻造光晕：`STATS`（你看的那场每 30 秒每个选手的队伍、分路、英雄、KDA、补刀）、
//! `FX ROWS`（屏幕上玩家栏每一行的 KDA、补刀和当它是哪条分路，1、3、6 分钟各一次）、`FX DRAW`（第一次画）。

use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, Once};

use game_places::skill_scale::sk;
use game_places::terrain::{self, Map, Walls};
use mod_api_stable::*;

#[allow(dead_code)]
#[path = "../../league_camille_wall/src/maps.rs"]
mod maps;

pub mod combo;
pub mod forge;
pub mod fx;

pub const ID: &str = "league_ornn";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_ornn") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 主包参数表 P 的同名项：柱子留多久；易碎引爆（最大生命 %、击飞、击退速度和 tick）；地震半径；E 的动作长度、射程；Q 的射程。
pub const Q_LIFE: usize = 240;
pub const BR_HP: usize = 8;
pub const BR_UP: usize = 15;
pub const BR_KB_SPEED: usize = 1_500;
pub const BR_KB_T: usize = 8;
pub const E_QUAKE_R: usize = 30_000;
pub const E_ANIM: usize = 20;
pub const E_RANGE: usize = 55_000;
pub const Q_RANGE: usize = 75_000;
/// 活体锻炉（英雄联盟：额外护甲、魔抗、生命 +10%，每升级一件杰作再 +4%）：他的装备的护甲、魔抗、生命 +`P_ITEM`%，每锻造过一件
/// 杰作再 +`P_STEP`%。杰作（英雄联盟：那一件装备加 1000 金币的属性，约四成）：那一件装备的主属性 +`P_MASTER`%；他自己的那件在
/// `P_MASTER_LV` 级（英雄联盟 13 级，TFM2 12 级封顶），队友的见 `forge::UPGRADE_LV`。
pub const P_ITEM: usize = 10;
pub const P_STEP: usize = 4;
pub const P_MASTER: usize = 40;
pub const P_MASTER_LV: usize = 9;
/// 多久按装备重算一次。
pub const FORGE_EVERY: usize = 30;

/// 装备的主属性（攻击、法强、护甲、生命、魔抗、攻速 %），游戏 0.6.4 的 `asset/base/setting/item_setting`（字典的键和
/// 装备自己的 `key` 都列上：铁剑的两个不一样），到 0.7.4 都是这些数。吸血、暴击、穿透、减伤、韧性、冷却这些副属性不放大。
/// 游戏 0.8.0 起用 [`ITEMS_080`]（[`items`] 按游戏版本挑）。
pub const ITEMS: [(&str, [i32; 6]); 31] = [
    ("iron_blade", [15, 0, 0, 0, 0, 0]),
    ("ironsword", [15, 0, 0, 0, 0, 0]),
    ("soldiers_longsword", [30, 0, 0, 0, 0, 0]),
    ("ruinous_blade", [50, 0, 0, 0, 0, 0]),
    ("conquerors_greatsword", [75, 0, 0, 0, 0, 0]),
    ("warlords_final_judgement", [100, 0, 0, 0, 0, 0]),
    ("dagger", [0, 0, 0, 0, 0, 10]),
    ("wind_dagger", [0, 0, 0, 0, 0, 20]),
    ("twin_stormblade", [0, 0, 0, 0, 0, 30]),
    ("thunderclaw", [0, 0, 0, 0, 0, 45]),
    ("storm_sovereign", [0, 0, 0, 0, 0, 60]),
    ("steel_armor", [0, 0, 20, 0, 0, 0]),
    ("gatekeepers_armor", [0, 0, 40, 0, 0, 0]),
    ("black_knights_heavy_plate", [0, 0, 70, 0, 0, 0]),
    ("eternal_iron_plate", [0, 0, 100, 0, 0, 0]),
    ("impregnable_fortress", [0, 0, 130, 0, 0, 0]),
    ("mystic_cloak", [0, 0, 0, 50, 30, 0]),
    ("night_hood", [0, 0, 0, 150, 60, 0]),
    ("dusk_raven", [0, 0, 0, 200, 100, 0]),
    ("souls_edge", [0, 0, 0, 300, 150, 0]),
    ("veil_of_annihilation", [0, 0, 0, 400, 200, 0]),
    ("arcane_crystal", [0, 30, 0, 0, 0, 0]),
    ("spirit_crystal", [0, 60, 0, 0, 0, 0]),
    ("staff_of_rapture", [0, 100, 0, 0, 0, 0]),
    ("angels_fang", [0, 150, 0, 0, 0, 0]),
    ("prophet_of_the_abyss", [0, 200, 0, 0, 0, 0]),
    ("vital_orb", [0, 0, 0, 100, 0, 0]),
    ("hardened_heart", [0, 0, 0, 200, 0, 0]),
    ("ring_of_reincarnation", [0, 0, 0, 300, 0, 0]),
    ("hourglass_of_eternity", [0, 0, 0, 500, 0, 0]),
    ("giants_horn_shard", [0, 0, 0, 800, 0, 0]),
];

/// 游戏 0.8.0_beta1 的同一张表（2026-12-02，0.8.0 的 `item_setting`）：五件护甲也加生命（50 / 100 / 150 / 200 / 300），
/// 四件斗篷的生命少了（100 / 150 / 200 / 300，以前 150 / 200 / 300 / 400），别的 22 件没变。
pub const ITEMS_080: [(&str, [i32; 6]); 31] = [
    ("iron_blade", [15, 0, 0, 0, 0, 0]),
    ("ironsword", [15, 0, 0, 0, 0, 0]),
    ("soldiers_longsword", [30, 0, 0, 0, 0, 0]),
    ("ruinous_blade", [50, 0, 0, 0, 0, 0]),
    ("conquerors_greatsword", [75, 0, 0, 0, 0, 0]),
    ("warlords_final_judgement", [100, 0, 0, 0, 0, 0]),
    ("dagger", [0, 0, 0, 0, 0, 10]),
    ("wind_dagger", [0, 0, 0, 0, 0, 20]),
    ("twin_stormblade", [0, 0, 0, 0, 0, 30]),
    ("thunderclaw", [0, 0, 0, 0, 0, 45]),
    ("storm_sovereign", [0, 0, 0, 0, 0, 60]),
    ("steel_armor", [0, 0, 20, 50, 0, 0]),
    ("gatekeepers_armor", [0, 0, 40, 100, 0, 0]),
    ("black_knights_heavy_plate", [0, 0, 70, 150, 0, 0]),
    ("eternal_iron_plate", [0, 0, 100, 200, 0, 0]),
    ("impregnable_fortress", [0, 0, 130, 300, 0, 0]),
    ("mystic_cloak", [0, 0, 0, 50, 30, 0]),
    ("night_hood", [0, 0, 0, 100, 60, 0]),
    ("dusk_raven", [0, 0, 0, 150, 100, 0]),
    ("souls_edge", [0, 0, 0, 200, 150, 0]),
    ("veil_of_annihilation", [0, 0, 0, 300, 200, 0]),
    ("arcane_crystal", [0, 30, 0, 0, 0, 0]),
    ("spirit_crystal", [0, 60, 0, 0, 0, 0]),
    ("staff_of_rapture", [0, 100, 0, 0, 0, 0]),
    ("angels_fang", [0, 150, 0, 0, 0, 0]),
    ("prophet_of_the_abyss", [0, 200, 0, 0, 0, 0]),
    ("vital_orb", [0, 0, 0, 100, 0, 0]),
    ("hardened_heart", [0, 0, 0, 200, 0, 0]),
    ("ring_of_reincarnation", [0, 0, 0, 300, 0, 0]),
    ("hourglass_of_eternity", [0, 0, 0, 500, 0, 0]),
    ("giants_horn_shard", [0, 0, 0, 800, 0, 0]),
];

/// 游戏是 0.8.0 或更新（[`register`] 按游戏版本记下）。
static ITEMS_NEW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 这个游戏版本的装备主属性表：0.8.0 起 [`ITEMS_080`]，以前 [`ITEMS`]。
pub fn items() -> &'static [(&'static str, [i32; 6])] {
    if ITEMS_NEW.load(std::sync::atomic::Ordering::Relaxed) {
        &ITEMS_080
    } else {
        &ITEMS
    }
}

/// 柱子的半径（单位半径另算）：英雄联盟的柱子差不多一个英雄那么粗。
pub const PILLAR_R: f64 = 7_000.0;
/// 撞上目标时前方这么近有墙算撞墙。
pub const WALL_REACH: f64 = 14_000.0;
/// 冲撞的起点记多久（E 的动作 + 冲刺最长的时间）。
pub const FROM_T: usize = E_ANIM + 120;
/// 单位半径读不到时用的值。
pub const BODY: f64 = 6_000.0;
/// 一 tick 走了这么远以上算冲刺（走路约 1000，加速后约 1500，冲刺 2500 起）：冲刺撞上柱子停住，走路的绕着柱子走。
/// 大地图版跟着乘 1.3（冲刺也快了 1.3 倍，走路没变）。
pub const DASH_STEP: f64 = 2_200.0;
/// 5v5 地图四边的可走范围（卡蜜尔附加包量的）。
pub const MOBA_BOUNDS: (f64, f64, f64, f64) = (22_500.0, 26_000.0, 937_500.0, 932_000.0);
/// 墙格的边长（世界单位，游戏自己的地图）和查墙的步长。
pub const CELL: f64 = 32_000.0;
pub const STEP: f64 = 1_000.0;

const PILLAR_TAG: &str = "league_ornn_pillar@";
const FROM_TAG: &str = "league_ornn_from@";

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_ORNN_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_ornn.log");
        }
    }
    PathBuf::from("league_ornn.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

pub(crate) fn wlog(msg: impl AsRef<str>) {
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

const LOG_FIRST: usize = 40;
const LOG_EVERY: usize = 200;

static COUNTS: LazyLock<Mutex<HashMap<&'static str, usize>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) fn counted(kind: &'static str) -> Option<usize> {
    noted(kind, false)
}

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

/// Like `counted`, but every line of the match on screen: only the presims capped.
pub(crate) fn tally(sim: &StableSim<'_>, kind: &'static str) -> Option<usize> {
    noted(kind, on_screen(sim))
}

pub(crate) fn head(sim: &StableSim<'_>, id: usize) -> String {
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

pub(crate) fn who(sim: &StableSim<'_>, id: usize) -> String {
    sim.get_entity(id).and_then(|e| e.name()).map_or_else(|| format!("#{id}"), |n| format!("{n}#{id}"))
}

// ===================== 规则（单元测试用） =====================

pub type Pt = (f64, f64);

pub(crate) fn n(name: &str) -> String {
    format!("{ID}_{name}")
}

pub fn dist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

pub fn unit(v: Pt) -> Option<Pt> {
    let l = (v.0 * v.0 + v.1 * v.1).sqrt();
    (l > 1.0).then_some((v.0 / l, v.1 / l))
}

/// 位置写进 buff 名：`<tag>x,y`（整数）。
pub fn tag(prefix: &str, at: Pt) -> String {
    format!("{prefix}{},{}", at.0.round() as i64, at.1.round() as i64)
}

/// buff 名里的位置（不是这个前缀就 None）。
pub fn untag(prefix: &str, name: &str) -> Option<Pt> {
    let rest = name.strip_prefix(prefix)?;
    let (x, y) = rest.split_once(',')?;
    Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?))
}

/// 地图的墙格：游戏自己的三张图（卡蜜尔附加包的内置地图，波比、杰斯、巴德附加包同样用它；每格 `CELL`，从 (0, 0) 起；5v5 地图
/// 另加四边），或峡谷的墙格（[`Grid::rift`]：格子有它自己的边长和起点）。
pub struct Grid {
    pub cells: Vec<Vec<bool>>,
    pub bounds: Option<(f64, f64, f64, f64)>,
    /// 一格的边长、格子 (0, 0) 的角（游戏自己的地图：`CELL`、(0, 0)）。
    pub cell: f64,
    pub origin: Pt,
}

impl Grid {
    pub fn from_rows(rows: &[&str], bounds: Option<(f64, f64, f64, f64)>) -> Grid {
        Grid { cells: rows.iter().map(|r| r.chars().map(|c| c == '#').collect()).collect(), bounds, cell: CELL, origin: (0.0, 0.0) }
    }

    /// 0 = 5v5（四边也是墙），1 = 单线，2 = 死斗。
    pub fn builtin() -> [Grid; 3] {
        [
            Grid::from_rows(&maps::MOBA, Some(MOBA_BOUNDS)),
            Grid::from_rows(&maps::SINGLE_LANE, None),
            Grid::from_rows(&maps::DEATH_MATCH, None),
        ]
    }

    /// 峡谷的墙格（`game_places::terrain`）：读到墙体文件就用它的格子（格子外算墙）；没有文件时不知道哪里是墙，只有地图四边外
    /// 算墙（整张图一格空地）——冲撞在峡谷上只有撞柱子才地震，不会像以前拿游戏自己的墙格那样把 960000 以外全当成墙。
    pub fn rift(walls: Option<&Walls>) -> Grid {
        match walls {
            Some(w) => Grid { cells: w.cells.clone(), bounds: Some((0.0, 0.0, w.extent.0, w.extent.1)), cell: w.cell, origin: w.origin },
            None => {
                let e = terrain::RIFT_EXTENT;
                Grid { cells: vec![vec![false]], bounds: Some((0.0, 0.0, e, e)), cell: e, origin: (0.0, 0.0) }
            }
        }
    }

    /// 世界坐标落在墙里吗（地图外、5v5 的四边外、格子外都算墙）。
    pub fn is_wall(&self, x: f64, y: f64) -> bool {
        if x < 0.0 || y < 0.0 {
            return true;
        }
        if let Some((x0, y0, x1, y1)) = self.bounds {
            if x < x0 || y < y0 || x > x1 || y > y1 {
                return true;
            }
        }
        let (fx, fy) = ((x - self.origin.0) / self.cell, (y - self.origin.1) / self.cell);
        if fx < 0.0 || fy < 0.0 {
            return true;
        }
        self.cells.get(fy as usize).and_then(|r| r.get(fx as usize)).copied().unwrap_or(true)
    }

    pub fn walls(&self) -> usize {
        self.cells.iter().flatten().filter(|w| **w).count()
    }
}

/// 当前对局的地图：英雄站进墙里最少的那张（同波比、杰斯、巴德附加包）。
pub fn current(grids: &[Grid], champions: &[Pt]) -> Option<usize> {
    grids
        .iter()
        .enumerate()
        .min_by_key(|(_, g)| {
            let inside = champions.iter().filter(|&&(x, y)| g.is_wall(x, y)).count();
            (inside, std::cmp::Reverse(g.walls()))
        })
        .map(|(i, _)| i)
}

/// 从 `at` 沿 `dir` 往前 `reach`（身体半径 `body`）内有墙吗。
pub fn wall_ahead(grid: &Grid, at: Pt, dir: Pt, reach: f64, body: f64) -> bool {
    let mut s = STEP;
    while s <= reach + body + 0.5 {
        if grid.is_wall(at.0 + dir.0 * s, at.1 + dir.1 * s) {
            return true;
        }
        s += STEP;
    }
    false
}

/// 撞上目标的那一刻：撞上柱子（离他够近的那根）还是墙，还是什么都没撞到。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Pillar(Pt),
    Wall,
    Nothing,
}

pub fn charge_hit(at: Pt, body: f64, pillars: &[Pt], wall: impl Fn() -> bool) -> Hit {
    let reach = sk(E_QUAKE_R) as f64 + PILLAR_R + body;
    if let Some(p) = pillars.iter().copied().filter(|&p| dist(p, at) <= reach).min_by(|a, b| dist(*a, at).total_cmp(&dist(*b, at)))
    {
        return Hit::Pillar(p);
    }
    if wall() {
        Hit::Wall
    } else {
        Hit::Nothing
    }
}

/// 半径 `r` 的单位站在 `at` 时压着的柱子。
pub fn pillar_at(pillars: &[Pt], at: Pt, r: f64) -> Option<Pt> {
    pillars.iter().copied().find(|&p| dist(p, at) < PILLAR_R + r)
}

/// 柱子挡路：这一 tick 单位该在哪。上一 tick 在柱子外、这一 tick 走进了柱子：走路的贴着柱子的边绕过去，这一步的长度全用来绕
/// （往他这一步偏的那一边，正对着柱心走就固定往一边）；一 tick 走了 `DASH_STEP` 以上（冲刺）就回到上一 tick 的位置。游戏的寻路不知道
/// 柱子，会一直往里走：原来走路的也放回上一 tick 的位置，就一直卡到柱子倒（2026-11-02 复查 11-01 的日志：一次启动挡了 227 万次，
/// 四分之一是英雄）。上一 tick 也在柱子里（柱子刚立起来压在他身上）就沿柱心到他的方向推到柱子外。
pub fn hold(pillars: &[Pt], last: Option<Pt>, now: Pt, r: f64) -> Option<Pt> {
    let p = pillar_at(pillars, now, r)?;
    let k = PILLAR_R + r + 1.0;
    match last {
        Some(l) if dist(p, l) >= PILLAR_R + r => {
            let step = dist(l, now);
            if step >= sk(DASH_STEP) {
                return Some(l);
            }
            let side = (l.0 - p.0) * (now.1 - l.1) - (l.1 - p.1) * (now.0 - l.0);
            let a = (l.1 - p.1).atan2(l.0 - p.0) + if side < 0.0 { -step / k } else { step / k };
            Some((p.0 + a.cos() * k, p.1 + a.sin() * k))
        }
        _ => {
            let d = unit((now.0 - p.0, now.1 - p.1)).unwrap_or((-1.0, 0.0));
            Some((p.0 + d.0 * k, p.1 + d.1 * k))
        }
    }
}

/// 这些 buff 里无视地形的那个（`ignore_wall`）的名字：英雄联盟里英雄造的墙也是地形，斯卡纳的以绪塔尔冲击、凯隐的掠影步这类
/// 无视地形的位移穿得过去（2026-11-12，用户：「我们的蝎子能穿墙吗」「不能的话就改 联盟的可以穿墙」）。
pub fn ghost_of(buffs: impl IntoIterator<Item = BuffV1>) -> Option<String> {
    buffs.into_iter().find(|b| b.ignore_wall).map(|b| b.name().to_string())
}

/// 易碎引爆的伤害：目标最大生命的 `BR_HP`%。
pub fn shatter_damage(max_hp: usize) -> usize {
    max_hp * BR_HP / 100
}

/// 一个人身上装备的主属性加起来（不认识的装备不算）。
pub fn item_stats<S: AsRef<str>>(keys: &[S]) -> [i32; 6] {
    let mut sum = [0; 6];
    for k in keys {
        if let Some((_, s)) = items().iter().find(|(name, _)| *name == k.as_ref()) {
            for i in 0..6 {
                sum[i] += s[i];
            }
        }
    }
    sum
}

/// 一条 buff 的主属性（攻击、法强、护甲、生命、魔抗、攻速 %）。
pub fn main_stats(b: &BuffV1) -> [i32; 6] {
    [b.attack, b.magic_power, b.defence, b.hp, b.magic_resistance, b.attack_speed_mult]
}

/// 装备 buff 是哪些：永久、名字等于他身上某件装备的 key（引擎用装备的 `key` 给它的属性 buff 起名：铁剑是 "ironsword"，
/// 经典引擎的模拟里看过；英雄身上另有些名字是空的 buff，不是装备，不算）。
/// 游戏的装备、数据 mod 的装备（装备表合并进来）、原生 mod 的装备（`StableItem::stat`）都是这样挂在英雄身上的属性 buff，
/// 所以从 buff 读能兼容任何 mod 的装备。一条都认不出来就 None（调用的地方退回 `ITEMS` 表）。
pub fn item_buff_stats<S: AsRef<str>>(buffs: &[(String, bool, [i32; 6])], keys: &[S]) -> Option<[i32; 6]> {
    let mut sum = [0; 6];
    let mut any = false;
    for (name, permanent, s) in buffs {
        if *permanent && !name.is_empty() && keys.iter().any(|k| k.as_ref() == name) {
            any = true;
            for i in 0..6 {
                sum[i] += s[i];
            }
        }
    }
    any.then_some(sum)
}

/// 已经加上的 `have` 要变成 `want`：只多不少就补一个差额 buff（不动已有的，免得重挂生命时掉血），否则整个换掉。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Keep,
    Add([i32; 6]),
    Replace([i32; 6]),
}

pub fn change(have: [i32; 6], want: [i32; 6]) -> Change {
    if have == want {
        Change::Keep
    } else if (0..6).all(|i| want[i] >= have[i]) {
        Change::Add(std::array::from_fn(|i| want[i] - have[i]))
    } else {
        Change::Replace(want)
    }
}

fn stat_buff(name: &str, s: [i32; 6]) -> BuffV1 {
    let mut b = BuffV1::named(name);
    b.duration_kind = BuffDurationV1::Permanent.code();
    b.attack = s[0];
    b.magic_power = s[1];
    b.defence = s[2];
    b.hp = s[3];
    b.magic_resistance = s[4];
    b.attack_speed_mult = s[5];
    b
}

// ===================== 游戏里 =====================

fn buffs(sim: &StableSim<'_>, id: usize) -> Vec<BuffV1> {
    sim.get_entity(id).map_or_else(Vec::new, |e| (0..e.buff_count()).filter_map(|i| e.buff_at(i)).collect())
}

pub(crate) fn has_buff(sim: &StableSim<'_>, id: usize, name: &str) -> bool {
    buffs(sim, id).iter().any(|b| b.name() == name)
}

fn cc_immune(sim: &StableSim<'_>, id: usize) -> bool {
    buffs(sim, id).iter().any(|b| b.cc_immune)
}

pub(crate) fn pos(sim: &StableSim<'_>, id: usize) -> Option<Pt> {
    sim.get_entity(id).map(|e| (e.pos().0 as f64, e.pos().1 as f64))
}

fn pt(p: Pt) -> String {
    format!("({:.0}, {:.0})", p.0, p.1)
}

/// 他身上记着的柱子（buff 名里的位置），和那条 buff 的名字。
pub(crate) fn pillars_of(sim: &StableSim<'_>, me: usize) -> Vec<(String, Pt)> {
    buffs(sim, me).iter().filter_map(|b| untag(PILLAR_TAG, b.name()).map(|p| (b.name().to_string(), p))).collect()
}

fn from_of(sim: &StableSim<'_>, me: usize) -> Option<Pt> {
    buffs(sim, me).iter().find_map(|b| untag(FROM_TAG, b.name()))
}

/// 猜地图用的点：所有活着的单位（英雄、小兵、野怪、塔……）。只看英雄的话，大家都站在三张图都空着的那条斜带上
/// （中路、两边泉水）时打平，平手偏向墙多的单线 / 死斗图，5v5 就猜错了（2026-11-01 复查：波比的 R 有 7 次退回击退）；
/// 5v5 边路的兵和野区的野怪几乎一直在，正好落在另两张图的墙里。
fn unit_points(sim: &StableSim<'_>) -> Vec<Pt> {
    (0..sim.entity_count())
        .filter_map(|i| sim.entity_at(i))
        .filter(|u| u.is_alive())
        .map(|u| (u.pos().0 as f64, u.pos().1 as f64))
        .collect()
}

/// 游戏自己的三张图（建一次）；峡谷的墙格（第一次用时读墙体文件，建一次：近 9 万格，不每 tick 重建）。
static BUILTIN: LazyLock<[Grid; 3]> = LazyLock::new(Grid::builtin);
static RIFT: LazyLock<Grid> = LazyLock::new(|| Grid::rift(terrain::rift_ground()));
/// 这次启动第一次碰到峡谷时在日志里记一行。
static RIFT_SEEN: Once = Once::new();

/// 当前对局的墙格：峡谷（塔、水晶站在游戏自己的地图外，`terrain::map_of_sim`）用峡谷的墙格；游戏自己的地图照旧在三张内置图
/// 里挑单位站进墙里最少的那张。
fn grid_now(sim: &StableSim<'_>) -> Option<&'static Grid> {
    match terrain::map_of_sim(sim) {
        Map::Rift => {
            RIFT_SEEN.call_once(|| {
                wlog(format!("== Rift: the charge quakes on the Rift's walls (and on the pillar); {} ==", terrain::rift_status()))
            });
            Some(&*RIFT)
        }
        Map::Native => current(&*BUILTIN, &unit_points(sim)).map(|i| &BUILTIN[i]),
    }
}

fn target_of(input: &InputTargetV1) -> Option<usize> {
    (InputTargetKindV1::from_code(input.kind) == Some(InputTargetKindV1::Target)).then_some(input.target_id)
}

/// 裂隙到头：在尽头立柱子（他身上记一条 `Q_LIFE` tick 的 buff，旧的柱子换掉）。
fn pillar(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    let at = match InputTargetKindV1::from_code(input.kind) {
        Some(InputTargetKindV1::Pos) => (input.x as f64, input.y as f64),
        Some(InputTargetKindV1::Target) => match pos(sim, input.target_id) {
            Some(p) => p,
            None => return,
        },
        _ => return,
    };
    for (name, _) in pillars_of(sim, me) {
        sim.entity_remove_buff(me, &name);
    }
    sim.add_buff(me, &BuffV1::timed(&tag(PILLAR_TAG, at), Q_LIFE));
    if let Some(k) = counted("pillar") {
        wlog(format!("{} PILLAR at {} for {Q_LIFE} ticks #{k}", head(sim, me), pt(at)));
    }
}

/// E 出手：记下冲撞的起点。
fn from(sim: &mut StableSim<'_>, me: usize, _input: InputTargetV1) {
    let Some(at) = pos(sim, me) else { return };
    for b in buffs(sim, me).iter().filter(|b| b.name().starts_with(FROM_TAG)) {
        sim.entity_remove_buff(me, b.name());
    }
    sim.add_buff(me, &BuffV1::timed(&tag(FROM_TAG, at), FROM_T));
}

/// 冲撞撞上目标：柱子够近或前方是墙就地震（数据 1 tick 后读 `e_quake_go`），柱子碎掉。
fn charge(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    let Some(at) = pos(sim, me) else { return };
    let body = sim.get_entity(me).map_or(BODY, |e| match e.radius() as f64 { r if r > 0.0 => r, _ => BODY });
    let pillars = pillars_of(sim, me);
    let points: Vec<Pt> = pillars.iter().map(|(_, p)| *p).collect();
    let dir = from_of(sim, me)
        .and_then(|f| unit((at.0 - f.0, at.1 - f.1)))
        .or_else(|| target_of(&input).and_then(|t| pos(sim, t)).and_then(|t| unit((t.0 - at.0, t.1 - at.1))));
    let grid = grid_now(sim);
    let hit = charge_hit(at, body, &points, || match (grid, dir) {
        (Some(g), Some(d)) => wall_ahead(g, at, d, sk(WALL_REACH), body),
        _ => false,
    });
    match hit {
        Hit::Pillar(p) => {
            for (name, q) in &pillars {
                if *q == p {
                    sim.entity_remove_buff(me, name);
                }
            }
            sim.entity_remove_buff(me, &n("q_pillar"));
            sim.add_buff(me, &BuffV1::timed(&n("e_quake_go"), 3));
            if let Some(k) = counted("charge pillar") {
                wlog(format!("{} CHARGE into the pillar at {} ({:.0} away): quake #{k}", head(sim, me), pt(p), dist(p, at)));
            }
        }
        Hit::Wall => {
            sim.add_buff(me, &BuffV1::timed(&n("e_quake_go"), 3));
            if let Some(k) = counted("charge wall") {
                wlog(format!("{} CHARGE into a wall at {}: quake #{k}", head(sim, me), pt(at)));
            }
        }
        Hit::Nothing => {
            if let Some(k) = counted("charge none") {
                wlog(format!("{} CHARGE at {}: no pillar or wall, no quake #{k}", head(sim, me), pt(at)));
            }
        }
    }
    for b in buffs(sim, me).iter().filter(|b| b.name().starts_with(FROM_TAG)) {
        sim.entity_remove_buff(me, b.name());
    }
}

/// 普攻打中一个带易碎的英雄：引爆（数据 1 tick 后读 `br_now` 播画面和声音）。
fn shatter(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    let Some(target) = target_of(&input) else { return };
    let brittle = n("brittle");
    let Some(max) = sim.get_entity(target).filter(|e| e.is_alive() && e.is_champion()).map(|e| e.hp().1) else { return };
    if !has_buff(sim, target, &brittle) {
        return;
    }
    sim.entity_remove_buff(target, &brittle);
    let dmg = shatter_damage(max);
    sim.deal_damage_typed(me, target, dmg, DamageTypeV1::Fixed, AttackTypeV1::BaseAttack);
    if !cc_immune(sim, target) {
        sim.apply_cc(target, &CcV1::of_kind(CcKindV1::Airborne, BR_UP as u64));
        sim.entity_knockback(me, target, BR_KB_SPEED, BR_KB_T);
    }
    sim.add_buff(me, &BuffV1::timed(&n("br_now"), 3));
    if let Some(k) = counted("shatter") {
        wlog(format!("{} SHATTER {}: {dmg} true damage ({BR_HP}% of {max}), knocked up #{k}", head(sim, me), who(sim, target)));
    }
}

struct Step(fn(&mut StableSim<'_>, usize, InputTargetV1));
impl StableEffectType for Step {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        (self.0)(sim, caster, input);
    }
}

// ===================== 被动：柱子挡路 =====================

const DEAD_CAP: usize = 64;
static NEXT_DEAD: AtomicU64 = AtomicU64::new(1);
static DEAD: LazyLock<Mutex<HashMap<u64, Forge>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

struct PulseFx;

impl StableEffectType for PulseFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        let id = input.x;
        let Some(mut f) = DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) else { return };
        let now = sim.tick();
        let me = f.me;
        let fallen: Vec<Pt> = f.up.iter().filter(|&&(_, until)| now >= until).map(|&(q, _)| q).collect();
        f.up.retain(|&(_, until)| now < until);
        for q in fallen {
            f.settle(sim, me, q);
        }
        f.block(sim);
        if now % FORGE_EVERY == 0 && !f.forged_players.is_empty() {
            f.forge(sim, me, false);
        }
        if !f.up.is_empty() || !f.forged_players.is_empty() {
            let delay = if !f.up.is_empty() { 1 } else { FORGE_EVERY - (now % FORGE_EVERY) };
            let mut map = DEAD.lock().unwrap_or_else(|e| e.into_inner());
            if map.len() >= DEAD_CAP {
                if let Some(&old) = map.keys().min() {
                    map.remove(&old);
                }
            }
            map.insert(id, f);
            drop(map);
            let _ = sim.queue_effect(&format!("{ID}:pulse"), AttackTypeV1::Skill, caster, &InputTargetV1::pos(id, 0), delay);
        }
    }
}

#[derive(Clone, Default)]
struct Forge {
    me: usize,
    player: usize,
    team: usize,
    dead_id: Option<u64>,
    /// 立着的柱子：位置、倒下的 tick（他阵亡时 buff 停住不走，柱子照样按时倒）。
    up: Vec<(Pt, usize)>,
    /// 柱子立着时每个单位上一 tick 的位置。
    last_pos: HashMap<usize, Pt>,
    /// 每根柱子挡过谁：单位编号 -> (挡了几 tick, 是不是英雄)；柱子倒了记一行 `HELD`。
    held: Vec<(Pt, HashMap<usize, (usize, bool)>)>,
    /// 锻造已经加在每个单位身上的属性：(单位编号, `forged` 他自己的活体锻炉 / `masterwork` 杰作) -> 主属性。
    applied: HashMap<(usize, &'static str), [i32; 6]>,
    /// 每个友方选手（玩家编号）开局就有的东西（4+6 装备 mod 的符文、出门装）：不锻造、不算进他的被动。
    start: HashMap<usize, HashSet<String>>,
    /// 锻造过杰作的选手（玩家编号），按先后；一局一人一次，最多 `forge::UPGRADE_LV` 件（他自己的也在里面）。
    forged_players: Vec<usize>,
    /// 日志里每个友方玩家（玩家编号）上一次记下的装备和第一件传说装备：变了才再记 `ITEMS`。
    items_shown: HashMap<usize, (Vec<String>, Option<String>)>,
}

/// 活体锻炉读到的一个友方选手：玩家编号、英雄的单位编号、活着没有、分路、装备栏（顺序就是格子的顺序）、身上的 buff
/// （名字、永久不永久、主属性），和他装备栏里第一件传说装备（位置、key）。
struct Row {
    pid: usize,
    id: usize,
    alive: bool,
    lane: Option<LaneV1>,
    keys: Vec<String>,
    on: Vec<(String, bool, [i32; 6])>,
    first: Option<(usize, String)>,
}

/// 日志 `SOURCE` 记过的装备 key（整个游戏进程里一个 key 记一次）。
static SOURCES: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
/// 预模拟里最多记这么多个 key 的 `SOURCE`（屏幕上那一场的都记）；一行里最多列这么多个 buff。
const SOURCE_PRESIM: usize = 40;
const SOURCE_BUFFS: usize = 48;

/// 日志 `SOURCE`：这件装备的主属性是从哪里读到的（`forge::item_stats`），一个 key 记一次。不是从带着主属性的 buff 读到的
/// （4+6 装备 mod 的装备目录、游戏的装备表、哪里都没有），再记下这个人身上有名字的永久 buff（主属性不全是 0 的带着数）：
/// 4+6 装备 mod 到底把属性挂在哪里，看这一行。
fn source_line(sim: &StableSim<'_>, me: usize, r: &Row, key: &str, catalog: Option<&forge::Catalog>) {
    let n = {
        let mut seen = SOURCES.lock().unwrap_or_else(|e| e.into_inner());
        if seen.contains(key) || (!on_screen(sim) && seen.len() >= SOURCE_PRESIM) {
            return;
        }
        seen.insert(key.to_string());
        seen.len()
    };
    let found = forge::item_stats(&r.on, key, &[], catalog);
    let what = match &found {
        Some((s, source, at)) => {
            format!("{source:?} {s:?}{}", at.map_or(String::new(), |i| format!(" (his buff `{}`)", r.on[i].0)))
        }
        None => "nowhere".to_string(),
    };
    let from_a_buff = found.is_some_and(|(s, source, _)| {
        source == forge::Source::Named || (source == forge::Source::Owned && s != [0; 6])
    });
    let buffs = if from_a_buff {
        String::new()
    } else {
        let named: Vec<&(String, bool, [i32; 6])> = r.on.iter().filter(|(name, permanent, _)| *permanent && !name.is_empty()).collect();
        let list: Vec<String> = named
            .iter()
            .take(SOURCE_BUFFS)
            .map(|(name, _, s)| if *s == [0; 6] { name.clone() } else { format!("{name} {s:?}") })
            .collect();
        format!("; no buff of his carries them - his {} named permanent buffs: {list:?}", named.len())
    };
    wlog(format!("{} SOURCE {key} of {}: {what}{buffs} #{n}", head(sim, me), who(sim, r.id)));
}

/// 屏幕上那一场每 `fx::STATS_EVERY` tick：每个选手的队伍、分路、英雄、KDA、补刀（日志 `STATS`，和客户端的 `FX ROWS` 对玩家栏的行）。
fn stats(sim: &StableSim<'_>, me: usize) {
    let mut parts = Vec::new();
    for i in 0..sim.player_count() {
        let Some(pl) = sim.player_at(i) else { continue };
        let lane = pl.lane().map_or("?".to_string(), |l| l.code().to_string());
        let champ = pl.champion().map_or("-".to_string(), |c| who(sim, c.id()));
        parts.push(format!("team {} lane {lane} {champ} {}/{}/{} cs {}", pl.team(), pl.kills(), pl.deaths(), pl.assists(),
                           pl.cs()));
    }
    if let Some(k) = tally(sim, "stats") {
        wlog(format!("{} STATS {} #{k}", head(sim, me), parts.join(" | ")));
    }
}

impl Forge {
    /// 活体锻炉（`forge.rs`）：每 `FORGE_EVERY` tick 读每个友方选手的装备，到了等级就锻造杰作（一人一件：装备栏里第一件传说装备），
    /// 补上他自己的被动（护甲、魔抗、生命）和每件杰作加的属性。
    fn forge(&mut self, sim: &mut StableSim<'_>, me: usize, alive: bool) {
        let team = sim.get_entity(me).map_or(self.team, |e| e.team());
        let now = sim.tick();
        let tiers = forge::tiers();
        let mut level = 1;
        let mut mine = None;
        let mut rows: Vec<Row> = Vec::new();
        for i in 0..sim.player_count() {
            let Some(pl) = sim.player_at(i) else { continue };
            if pl.team() != team {
                continue;
            }
            let Some(c) = pl.champion() else { continue };
            let keys = pl.item_keys();
            if c.id() == me || pl.id() == self.player {
                level = pl.level();
                mine = Some(pl.id());
            }
            // what one has from the start (a starting item) is never forged, and neither are the 4+6 item mod's runes
            // whenever they come (a rune slot is upgraded through its tiers during the match)
            if now < forge::START_T || keys.iter().any(|k| forge::is_rune(k)) {
                let start = self.start.entry(pl.id()).or_default();
                for k in keys.iter().filter(|k| now < forge::START_T || forge::is_rune(k)) {
                    if !start.contains(k.as_str()) {
                        start.insert(k.clone());
                    }
                }
            }
            let on: Vec<(String, bool, [i32; 6])> = (0..c.buff_count())
                .filter_map(|j| c.buff_at(j))
                .map(|b| (b.name().to_string(), BuffDurationV1::from_code(b.duration_kind) == Some(BuffDurationV1::Permanent),
                          main_stats(&b)))
                .collect();
            rows.push(Row { pid: pl.id(), id: c.id(), alive: c.is_alive(), lane: pl.lane(), keys, on, first: None });
        }
        let none = HashSet::new();
        for r in &mut rows {
            let start = self.start.get(&r.pid).unwrap_or(&none);
            r.first = forge::first_legendary(&r.keys, start, |k| forge::is_legendary(tiers.as_ref(), k))
                .map(|(slot, k)| (slot, k.to_string()));
            // a player's items when they change (the presims' capped): what was there from the start, the legendary ones
            let shown = (r.keys.clone(), r.first.as_ref().map(|(_, k)| k.clone()));
            if !r.keys.is_empty() && self.items_shown.get(&r.pid) != Some(&shown) {
                if let Some(k) = tally(sim, "items") {
                    let from_start: Vec<&String> = r.keys.iter().filter(|k| start.contains(k.as_str())).collect();
                    let legendary: Vec<&String> = r
                        .keys
                        .iter()
                        .filter(|k| !start.contains(k.as_str()) && forge::is_legendary(tiers.as_ref(), k))
                        .collect();
                    let alele = r.keys.iter().any(|k| forge::is_rune(k) || forge::alele_tier(k).is_some());
                    let by = match (alele, tiers.is_some()) {
                        (true, true) => "the 4+6 pack's keys, else the engine's tiers, else the list",
                        (true, false) => "the 4+6 pack's keys, else the list",
                        (false, true) => "the engine's tiers, else the list",
                        (false, false) => "the list",
                    };
                    wlog(format!("{} ITEMS of #{} {:?}: from the start {from_start:?}, legendary {legendary:?} (by {by}), \
                                  the first {:?} #{k}", head(sim, me), r.id, r.keys, shown.1));
                }
                self.items_shown.insert(r.pid, shown);
            }
        }
        if alive {
            self.masterworks(sim, me, level, mine, &rows);
        }
        // the 4+6 item pack's own catalog (read once), only when someone holds one of its items: where its items' main
        // stats come from when no buff of theirs carries them
        let alele = rows.iter().any(|r| r.keys.iter().any(|k| forge::alele_tier(k).is_some()));
        let catalog = if alele { forge::catalog() } else { None };
        // the match on screen: the forged item's icon on the scoreboard glows (fx.rs)
        let screen = on_screen(sim) && now >= FORGE_EVERY;
        let gen = fx::screen_gen();
        let made = self.forged_players.len();
        for r in &rows {
            let own = r.id == me;
            let forged = self.forged_players.contains(&r.pid);
            let mw = match (&r.first, forged) {
                (Some((_, k)), true) => {
                    source_line(sim, me, r, k, catalog);
                    forge::key_stats(&r.on, k, catalog).map_or([0; 6], forge::masterwork)
                }
                _ => [0; 6],
            };
            if screen {
                if let Some(lane) = r.lane {
                    // the masterwork's place in his item bar, and among his items (what he had from the start - runes, a
                    // starting item - left out): a scoreboard row is either one slot per place of the item bar or
                    // shows fewer icons than the bar holds (the older 4+6's four runes as one icon)
                    let start = self.start.get(&r.pid);
                    let item = |k: &String| start.is_none_or(|s| !s.contains(k.as_str()));
                    let slot = r.first.as_ref().filter(|_| forged).map(|&(slot, _)| fx::Slot {
                        place: slot,
                        held: r.keys.len(),
                        item: r.keys[..slot].iter().filter(|k| item(k)).count(),
                        items: r.keys.iter().filter(|k| item(k)).count(),
                    });
                    fx::publish(gen, now, (team, lane.code() as usize), slot, own, mw);
                }
            }
            if !r.alive {
                continue;
            }
            if own {
                let start = self.start.get(&r.pid).cloned().unwrap_or_default();
                for k in r.keys.iter().filter(|k| !start.contains(k.as_str())) {
                    source_line(sim, me, r, k, catalog);
                }
                let passive = forge::passive_bonus(forge::sum_stats(&r.on, &r.keys, &start, catalog), made);
                self.apply(sim, me, r.id, "forged", passive);
            }
            self.apply(sim, me, r.id, "masterwork", mw);
        }
        if screen && now % fx::STATS_EVERY == 0 {
            stats(sim, me);
        }
    }

    /// 到了等级就锻造杰作：他自己的那件（第一件）要他手上有传说装备，之后每件给一名还没锻造过、手上有传说装备的队友（先后见
    /// `forge::ALLY_ORDER`）；轮到时没人有传说装备就先等着。
    fn masterworks(&mut self, sim: &StableSim<'_>, me: usize, level: usize, mine: Option<usize>, rows: &[Row]) {
        let can = forge::upgrades_at(level);
        let mut new = Vec::new();
        if let Some(p) = mine.filter(|p| can >= 1 && !self.forged_players.contains(p)) {
            if rows.iter().any(|r| r.pid == p && r.first.is_some()) {
                new.push(p);
            }
        }
        let allies_done = self.forged_players.iter().filter(|&&p| Some(p) != mine).count();
        for _ in allies_done..can.saturating_sub(1) {
            let cands: Vec<(usize, Option<u32>)> = rows
                .iter()
                .filter(|r| {
                    Some(r.pid) != mine && r.first.is_some() && !self.forged_players.contains(&r.pid) && !new.contains(&r.pid)
                })
                .map(|r| (r.pid, r.lane.map(|l| l.code())))
                .collect();
            let Some(p) = forge::next_ally(&cands) else { break };
            new.push(p);
        }
        for p in new {
            self.forged_players.push(p);
            let Some(r) = rows.iter().find(|r| r.pid == p) else { continue };
            if let Some(k) = tally(sim, "masterwork") {
                let (slot, key) = r.first.clone().unwrap_or_default();
                let made = self.forged_players.len();
                wlog(format!("{} MASTERWORK {made}/{} at his level {level}: {} (lane {:?}) - {key} in slot {slot} \
                              +{P_MASTER}%; his Living Forge now +{}% armour / MR / health #{k}", head(sim, me),
                             forge::UPGRADE_LV.len(), who(sim, r.id), r.lane.map(|l| l.code()), forge::passive_pct(made)));
            }
        }
    }

    /// 单位 `id` 身上 `which`（`forged` / `masterwork`）的属性变成 `want`：只补差额（重挂生命会掉血）。
    fn apply(&mut self, sim: &mut StableSim<'_>, me: usize, id: usize, which: &'static str, want: [i32; 6]) {
        let name = n(which);
        let have = if has_buff(sim, id, &name) { self.applied.get(&(id, which)).copied().unwrap_or([0; 6]) } else { [0; 6] };
        match change(have, want) {
            Change::Keep => return,
            Change::Add(d) => sim.add_buff(id, &stat_buff(&name, d)),
            Change::Replace(w) => {
                sim.entity_remove_buff(id, &name);
                if w != [0; 6] {
                    sim.add_buff(id, &stat_buff(&name, w));
                }
            }
        }
        self.applied.insert((id, which), want);
        // every one of the match on screen, the presims' capped
        if let Some(k) = tally(sim, if which == "forged" { "forge" } else { "forge masterwork" }) {
            wlog(format!("{} FORGE {} {which}: +{:?} (attack, AP, armour, health, MR, attack speed %) #{k}", head(sim, me),
                         who(sim, id), want));
        }
    }

    /// 他身上新记的柱子加进来；buff 没了（撞碎、被换掉）且他活着就去掉。
    fn sync(&mut self, sim: &StableSim<'_>, me: usize, now: usize, alive: bool) {
        let marked: Vec<Pt> = pillars_of(sim, me).into_iter().map(|(_, p)| p).collect();
        for &p in &marked {
            if !self.up.iter().any(|&(q, _)| q == p) {
                self.up.push((p, now + Q_LIFE));
            }
        }
        if alive {
            let gone: Vec<Pt> = self.up.iter().map(|&(q, _)| q).filter(|q| !marked.contains(q)).collect();
            for q in gone {
                self.up.retain(|&(p, _)| p != q);
                if let Some(k) = counted("broken") {
                    wlog(format!("{} BROKEN: the pillar at {} is gone #{k}", head(sim, me), pt(q)));
                }
                self.settle(sim, me, q);
            }
        }
        let fallen: Vec<Pt> = self.up.iter().filter(|&&(_, until)| now >= until).map(|&(q, _)| q).collect();
        self.up.retain(|&(_, until)| now < until);
        for q in fallen {
            self.settle(sim, me, q);
        }
    }

    /// 柱子 `p` 又挡了 `id` 一 tick；第一次挡他时 true。
    fn note(&mut self, p: Pt, id: usize, champion: bool) -> bool {
        let i = match self.held.iter().position(|(q, _)| *q == p) {
            Some(i) => i,
            None => {
                self.held.push((p, HashMap::new()));
                self.held.len() - 1
            }
        };
        let (ticks, _) = self.held[i].1.entry(id).or_insert((0, champion));
        *ticks += 1;
        *ticks == 1
    }

    /// 柱子 `q` 倒了：它挡过谁（`HELD`：几个单位、几个英雄、一共几 tick、挡得最久的那个几 tick）。
    fn settle(&mut self, sim: &StableSim<'_>, me: usize, q: Pt) {
        let Some(i) = self.held.iter().position(|(p, _)| *p == q) else { return };
        let (_, units) = self.held.swap_remove(i);
        let ticks: usize = units.values().map(|&(t, _)| t).sum();
        let longest = units.values().map(|&(t, _)| t).max().unwrap_or(0);
        let champions = units.values().filter(|&&(_, c)| c).count();
        if let Some(k) = tally(sim, "held") {
            wlog(format!("{} HELD by the pillar at {}: {} units ({champions} champions), {ticks} ticks in all, the longest {longest} #{k}",
                         head(sim, me), pt(q), units.len()));
        }
    }

    fn block(&mut self, sim: &mut StableSim<'_>) {
        if self.up.is_empty() {
            self.last_pos.clear();
            return;
        }
        let pillars: Vec<Pt> = self.up.iter().map(|&(p, _)| p).collect();
        let mut moves = Vec::new();
        let mut seen = HashMap::new();
        for i in 0..sim.entity_count() {
            let Some(e) = sim.entity_at(i) else { continue };
            if !e.is_alive() {
                continue;
            }
            let champion = match e.kind() {
                Some(EntityKindV1::Champion) => true,
                Some(EntityKindV1::Minion | EntityKindV1::Jungle | EntityKindV1::Summon) => false,
                _ => continue,
            };
            let id = e.id();
            let now_pos = (e.pos().0 as f64, e.pos().1 as f64);
            let r = match e.radius() as f64 { r if r > 0.0 => r, _ => BODY };
            let last = self.last_pos.get(&id).copied();
            // ignoring terrain (League: a pillar is terrain - Ixtal's Impact, Shadow Step and the like go through it): not
            // held; one line the tick it walks into a pillar
            if let Some(buff) = ghost_of((0..e.buff_count()).filter_map(|i| e.buff_at(i))) {
                let was_out = last.is_none_or(|l| pillars.iter().all(|&p| dist(p, l) >= PILLAR_R + r));
                if let Some(p) = pillar_at(&pillars, now_pos, r).filter(|_| was_out) {
                    if let Some(k) = tally(sim, "through") {
                        wlog(format!("{} THROUGH #{k}: {} ignores terrain ({buff}) - walks through the pillar at {}",
                                     head(sim, self.me), who(sim, id), pt(p)));
                    }
                }
                seen.insert(id, now_pos);
                continue;
            }
            let at = match (hold(&pillars, last, now_pos, r), pillar_at(&pillars, now_pos, r)) {
                (Some(q), Some(p)) => {
                    moves.push((id, q, last.is_some_and(|l| pillars.iter().all(|&p| dist(p, l) >= PILLAR_R + r)), p, champion));
                    q
                }
                _ => now_pos,
            };
            seen.insert(id, at);
        }
        for (id, (x, y), was_out, p, champion) in moves {
            sim.entity_set_pos(id, x.max(0.0).round() as u64, y.max(0.0).round() as u64);
            // the first tick a pillar holds a unit (a unit walking round one is held every tick); HELD sums it up
            if !self.note(p, id, champion) {
                continue;
            }
            if let Some(k) = tally(sim, if was_out { "hold" } else { "push" }) {
                wlog(format!("{} {} #{k}: {} kept out of the pillar at ({x:.0}, {y:.0})", head(sim, self.me),
                             if was_out { "HOLD" } else { "PUSH" }, who(sim, id)));
            }
        }
        self.last_pos = seen;
    }
}

impl StablePassive for Forge {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        if let Some(id) = self.dead_id.take() {
            if let Some(d) = DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) {
                self.up = d.up;
                self.held = d.held;
                self.applied = d.applied;
                self.start = d.start;
                self.forged_players = d.forged_players;
                self.items_shown = d.items_shown;
            }
        }
        self.me = me;
        self.player = player;
        self.team = sim.get_entity(me).map_or(self.team, |e| e.team());
        self.last_pos.clear();
        if let Some(k) = counted("spawn") {
            let team = self.team;
            wlog(format!("{} SPAWN #{k}: the add-on's Ornn (player {player}, team {team})", head(sim, me)));
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, me: usize) {
        let now = sim.tick();
        let alive = sim.get_entity(me).is_some_and(|e| e.is_alive());
        self.me = me;
        if let Some(e) = sim.get_entity(me) {
            self.team = e.team();
        }
        self.sync(sim, me, now, alive);
        self.block(sim);
        if now % FORGE_EVERY == 0 {
            self.forge(sim, me, alive);
        }
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, _: usize) {
        if let Some(old) = self.dead_id.take() {
            DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&old);
        }
        if self.up.is_empty() && self.forged_players.is_empty() {
            return;
        }
        let id = NEXT_DEAD.fetch_add(1, Ordering::Relaxed);
        let mut d = self.clone();
        d.dead_id = None;
        self.up.clear();
        self.last_pos.clear();
        self.held.clear();
        let now = sim.tick();
        let delay = if !d.up.is_empty() { 1 } else { FORGE_EVERY - (now % FORGE_EVERY) };
        let mut map = DEAD.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() >= DEAD_CAP {
            if let Some(&old) = map.keys().min() {
                map.remove(&old);
            }
        }
        map.insert(id, d);
        drop(map);
        self.dead_id = Some(id);
        let _ = sim.queue_effect(&format!("{ID}:pulse"), AttackTypeV1::Skill, self.me, &InputTargetV1::pos(id, 0), delay);
    }
}

// ===================== 注册 =====================

/// Everything this add-on registers, into `module`: its own DLL's (`init`) or league_addons' (all add-ons in one).
pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    ITEMS_NEW.store((v.major, v.minor) >= (0, 8), std::sync::atomic::Ordering::Relaxed);
    wlog(format!(
        "=== {ID} v{VERSION} (Ornn: a real magma pillar, quakes on pillars and walls, Brittle per champion, the combos) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_effect(format!("{ID}:pillar"), Step(pillar));
    module.add_native_effect(format!("{ID}:from"), Step(from));
    module.add_native_effect(format!("{ID}:charge"), Step(charge));
    module.add_native_effect(format!("{ID}:shatter"), Step(shatter));
    module.add_native_effect(format!("{ID}:pulse"), PulseFx);
    module.add_native_passive(format!("{ID}:forge"), Forge::default());
    // only reads the engine's item table (each item's tier: which ones are legendary); changes no one's build
    module.add_item_build_hook(forge::Watch);
    module.add_player_input_ai(combo::Combo::default());
    module.add_player_input_ai(fx::Screen::default());
    // the forged items' glow: a single league_ornn.dll draws it itself; in league_addons the bundle's one client extension
    // (BundleClient) calls fx::draw
    #[cfg(not(league_bundle))]
    module.set_extension(fx::Overlay);
    host.log(LogLevel::Info, "league_ornn loaded (a real pillar, quakes on pillars and walls, Brittle per champion, the combos, the forged items' glow).");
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
    fn a_place_survives_its_buff_name() {
        let s = tag(PILLAR_TAG, (412_345.4, 98_765.6));
        assert_eq!(s, "league_ornn_pillar@412345,98766");
        assert!(s.len() <= BUFF_NAME_CAP);
        assert_eq!(untag(PILLAR_TAG, &s), Some((412_345.0, 98_766.0)));
        assert_eq!(untag(PILLAR_TAG, "league_ornn_q_pillar"), None);
        assert_eq!(untag(FROM_TAG, &s), None);
    }

    #[test]
    fn a_place_on_the_rift_fits_its_buff_name() {
        // the Rift is 1614545 square: seven digits a side still fit
        let s = tag(PILLAR_TAG, (terrain::RIFT_EXTENT, terrain::RIFT_EXTENT));
        assert!(s.len() <= BUFF_NAME_CAP, "{s}");
        assert_eq!(untag(PILLAR_TAG, &s), Some((terrain::RIFT_EXTENT, terrain::RIFT_EXTENT)));
        assert!(tag(FROM_TAG, (terrain::RIFT_EXTENT, terrain::RIFT_EXTENT)).len() <= BUFF_NAME_CAP);
    }

    #[test]
    fn the_charge_quakes_on_a_near_pillar_first() {
        let at = (500_000.0, 400_000.0);
        let near = (530_000.0, 400_000.0);
        let far = (600_000.0, 400_000.0);
        assert_eq!(charge_hit(at, 6000.0, &[far, near], || true), Hit::Pillar(near));
        assert_eq!(charge_hit(at, 6000.0, &[far], || true), Hit::Wall);
        assert_eq!(charge_hit(at, 6000.0, &[far], || false), Hit::Nothing);
        assert_eq!(charge_hit(at, 6000.0, &[], || false), Hit::Nothing);
    }

    #[test]
    fn the_map_edge_is_a_wall() {
        let g = &Grid::builtin()[0];
        // near the left edge, charging left: the edge is within reach
        assert!(wall_ahead(g, (30_000.0, 480_000.0), (-1.0, 0.0), WALL_REACH, 6000.0));
    }

    /// 峡谷大小的假墙格：355 x 356 格（每格 60000/11，从 x = 30000/11 起，同作者的墙体文件），`walls` 里的格子 (x, y) 是墙。
    fn rift_walls(walls: &[(usize, usize)]) -> Walls {
        let rows: Vec<String> = (0..356).map(|y| (0..355).map(|x| if walls.contains(&(x, y)) { '#' } else { '.' }).collect()).collect();
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        Walls::from_rows(&rows, 60_000.0 / 11.0, (30_000.0 / 11.0, 0.0), (terrain::RIFT_EXTENT, terrain::RIFT_EXTENT))
    }

    /// 一堵 3 格厚、5 格长的墙，左边在 `x` 附近，`y` 那一行在中间：(格子, 墙的左边)。
    fn rift_block(x: f64, y: f64) -> (Vec<(usize, usize)>, f64) {
        let (cell, x0) = (60_000.0 / 11.0, 30_000.0 / 11.0);
        let (cx, cy) = (((x - x0) / cell) as usize, (y / cell) as usize);
        ((cx..cx + 3).flat_map(|x| (cy - 2..=cy + 2).map(move |y| (x, y))).collect(), x0 + cx as f64 * cell)
    }

    #[test]
    fn on_the_rift_its_walls_quake() {
        let (block, left) = rift_block(1_300_000.0, 1_300_000.0);
        let g = Grid::rift(Some(&rift_walls(&block)));
        // charging into a wall of the Rift past 1000000: a quake
        let at = (left - 10_000.0, 1_300_000.0);
        assert_eq!(charge_hit(at, 6000.0, &[], || wall_ahead(&g, at, (1.0, 0.0), WALL_REACH, 6000.0)), Hit::Wall);
        // past 960000 on open ground: none (the game's own grid called it all wall)
        let far = (1_100_000.0, 1_100_000.0);
        assert!(!wall_ahead(&g, far, (1.0, 0.0), WALL_REACH, 6000.0));
        assert!(wall_ahead(&Grid::builtin()[0], far, (1.0, 0.0), WALL_REACH, 6000.0));
        // where the game's own 5v5 has a wall (row 3, columns 15-16) the Rift has none
        let by = (15.5 * CELL, 3.5 * CELL + 20_000.0);
        assert!(wall_ahead(&Grid::builtin()[0], by, (0.0, -1.0), WALL_REACH, 6000.0));
        assert!(!wall_ahead(&g, by, (0.0, -1.0), WALL_REACH, 6000.0));
        // no walls file: no wall known inside, only the map's edges
        let open = Grid::rift(None);
        assert_eq!(charge_hit(at, 6000.0, &[], || wall_ahead(&open, at, (1.0, 0.0), WALL_REACH, 6000.0)), Hit::Nothing);
        assert!(wall_ahead(&open, (terrain::RIFT_EXTENT - 10_000.0, 800_000.0), (1.0, 0.0), WALL_REACH, 6000.0));
    }

    #[test]
    fn units_stay_out_of_the_pillar() {
        let p = [(500_000.0, 400_000.0)];
        let k = PILLAR_R + 6001.0;
        // dashing in from the left (5000 in a tick): back to where it was
        assert_eq!(hold(&p, Some((485_000.0, 400_000.0)), (490_000.0, 400_000.0), 6000.0), Some((485_000.0, 400_000.0)));
        // walking straight at its centre: round its edge (always the same way), the whole step
        let last = (486_500.0, 400_000.0);
        let out = hold(&p, Some(last), (487_500.0, 400_000.0), 6000.0).unwrap();
        assert!((dist(out, p[0]) - k).abs() < 1.0, "{out:?}");
        assert!(out.1 < 400_000.0 - 900.0 && (dist(out, last) - 1_000.0).abs() < 200.0, "{out:?}");
        // walking in at a slant (up the y axis): round its edge that way, out of it
        let out = hold(&p, Some(last), (487_500.0, 401_000.0), 6000.0).unwrap();
        assert!(out.1 > 400_000.0 + 1_000.0 && (dist(out, p[0]) - k).abs() < 1.0, "{out:?}");
        // walking on round it: it gets past the pillar, never through it
        let mut at = last;
        for _ in 0..60 {
            let next = (at.0 + 1_000.0, at.1);
            at = hold(&p, Some(at), next, 6000.0).unwrap_or(next);
            assert!(dist(at, p[0]) >= PILLAR_R + 6000.0, "{at:?}");
        }
        assert!(at.0 > 500_000.0, "still behind the pillar at {at:?}");
        // far away: free
        assert_eq!(hold(&p, Some((450_000.0, 400_000.0)), (455_000.0, 400_000.0), 6000.0), None);
        // standing on it when it rises: pushed straight out from its centre
        let out = hold(&p, None, (503_000.0, 400_000.0), 6000.0).unwrap();
        assert!((out.0 - (500_000.0 + k)).abs() < 1.0 && (out.1 - 400_000.0).abs() < 1.0);
    }

    #[test]
    fn the_games_item_table_still_reads() {
        let s = item_stats(&["giants_horn_shard", "impregnable_fortress", "night_hood", "a_mod_item"]);
        assert_eq!(s, [0, 0, 130, 950, 60, 0]);
        // his Living Forge on them (League: armour, MR, health +10%), no masterwork made yet
        assert_eq!(forge::passive_bonus(s, 0), [0, 0, 13, 95, 6, 0]);
        // both spellings of the iron sword
        assert_eq!(item_stats(&["ironsword"]), item_stats(&["iron_blade"]));
        assert_eq!(ITEMS.len(), 31);
        // 0.8.0 的表：同样的 31 件、同样的顺序，只有 9 件的生命不一样
        assert!(ITEMS.iter().zip(ITEMS_080.iter()).all(|(a, b)| a.0 == b.0));
        assert_eq!(ITEMS.iter().zip(ITEMS_080.iter()).filter(|(a, b)| a.1 != b.1).count(), 9);
        assert!(ITEMS.iter().zip(ITEMS_080.iter()).all(|(a, b)| a.1[..3] == b.1[..3] && a.1[4..] == b.1[4..]));
        // every one of the game's tier 4 / 5 items is in the table
        assert!(forge::BASE_LEGENDARY.iter().all(|k| ITEMS.iter().any(|(n, _)| n == k)));
    }

    #[test]
    fn any_mods_items_come_from_their_buffs() {
        let keys = ["steel_armor", "a_mods_sword"];
        let on = vec![
            ("steel_armor".to_string(), true, [0, 0, 20, 0, 0, 0]),
            ("a_mods_sword".to_string(), true, [40, 0, 0, 0, 0, 15]),
            // an unnamed permanent buff is not an item (some champions carry them), nor his own flags and the forge's buff
            ("".to_string(), true, [0, 0, 0, 100, 0, 0]),
            ("league_ornn_forged".to_string(), true, [0, 0, 4, 0, 0, 0]),
            ("league_ornn_q_slow".to_string(), false, [0, 0, 0, 0, 0, 0]),
            // a timed buff named like an item is not one
            ("steel_armor".to_string(), false, [99, 0, 0, 0, 0, 0]),
        ];
        assert_eq!(item_buff_stats(&on, &keys), Some([40, 0, 20, 0, 0, 15]));
        assert_eq!(item_buff_stats(&on[3..5], &keys), None);
    }

    #[test]
    fn the_forge_only_adds_the_difference() {
        assert_eq!(change([0, 0, 26, 190, 12, 0], [0, 0, 26, 190, 12, 0]), Change::Keep);
        assert_eq!(change([0, 0, 26, 190, 12, 0], [0, 0, 45, 332, 21, 0]), Change::Add([0, 0, 19, 142, 9, 0]));
        assert_eq!(change([0, 0, 26, 190, 12, 0], [0, 0, 30, 100, 12, 0]), Change::Replace([0, 0, 30, 100, 12, 0]));
    }

    #[test]
    fn only_a_buff_ignoring_terrain_goes_through() {
        // Skarner's Ixtal's Impact carries `league_skarner_e_ghost` with ignore_wall; a plain buff lets nobody through
        let mut dash = BuffV1::timed("league_skarner_e_ghost", 44);
        assert_eq!(ghost_of([BuffV1::timed("jungle_move_speed", 60), dash]), None);
        dash.ignore_wall = true;
        assert_eq!(ghost_of([BuffV1::timed("jungle_move_speed", 60), dash]).as_deref(), Some("league_skarner_e_ghost"));
        assert_eq!(ghost_of([]), None);
    }

    #[test]
    fn shatter_is_a_share_of_max_health() {
        assert_eq!(shatter_damage(2000), 2000 * BR_HP / 100);
    }

    #[test]
    fn presim_lines_are_capped_for_the_launch_and_the_match_on_screen_is_not() {
        let logged: Vec<usize> = (0..LOG_EVERY * 3).filter_map(|_| noted("test presim", false)).collect();
        assert_eq!(logged.len(), LOG_FIRST + 3);
        assert_eq!(logged[LOG_FIRST..], [LOG_EVERY, LOG_EVERY * 2, LOG_EVERY * 3]);
        assert!((0..LOG_EVERY * 2).all(|_| noted("test shown", true).is_some()));
    }
}
