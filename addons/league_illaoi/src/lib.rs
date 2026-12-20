//! 俄洛伊附加包（用户 2026-10-23：「俄洛伊不用做附加包吗」「附加包就按这四项做」）：主包的数据做不到的四件事。
//!
//! `mod.override_info` 把主包的俄洛伊换成 `override/` 里的副本（tools/kit/build_illaoi.py 的 native=1）：普攻、W、E、R
//! 和主包一样，只是触手全交给本包：长触手的地方给她挂 2 tick 的信号（`league_illaoi_p_new` 普攻时、`league_illaoi_r_new`
//! 大招落地时），E 的灵魂不再是「受到伤害增加」，W 打中后不再由数据抽打；被动挂本包的 `league_illaoi:prophet`。
//!
//! - **触手贴着墙长**（0.2.0 照英雄联盟，用户 2026-10-23：「俄洛伊触手乱长 和英雄联盟逻辑不一样」，选了「墙边优先，没墙长
//!   身边」）：不再跟着普攻长，按被动自己的冷却长——1 级 `p_cd_1` tick、18 级 `p_cd_18`（英雄联盟 20 – 10 秒），每条活
//!   `t_long`（英雄联盟 60 秒），同时最多 `t_most` 条，新的挤掉最老的（它沉下去）。本包读这局的墙格子（卡密尔附加包内置的
//!   三张地图，`league_camille_wall/src/maps.rs`），在她身边 `p_reach` 内找离她最近的「墙边」——挨着墙的空地格子的中心，
//!   往墙那边靠半格；附近没有墙就长在她身边 `t_place`（朝最近敌人的左右两侧轮着来）。大招：每个 `r_r` 内的敌方英雄身边
//!   各长一条（同样先找墙边）；躯壳：身边长一条。画面分三段在原地接着播：冒出来、摆动（活多久摆多久）、沉下去。
//! - **触手什么时候抽**（选了「照联盟：W、灵魂、躯壳才抽」）：平时不动。严酷训诫打中谁（新挂上 `w_mark`），`t_r` 的 1.5
//!   倍内的每条触手隔 `w_gap` tick 依次抽他一下；`t_r` 内有灵魂被扯出来的英雄或躯壳，每 `t_per` tick 抽一下；Q 并进了被动：
//!   她打中敌人时，离目标最近、够得着的那条触手抽目标一下，`q_cd` tick 一次；她大招期间触手每 `r_per` tick 抽 `t_r` 内的
//!   敌方英雄（先抽带灵魂的和躯壳）。物理伤害 `t_dmg` + `t_ratio`% 攻击力；抽中英雄她回 `p_heal` + `p_heal_r`% 攻击力。
//! - **灵魂分担伤害**：E 打中的英雄挂着 `e_spirit` 时，她打他的每一下（普攻和技能，`on_attack`）多算 `e_echo`%。
//! - **灵魂站在外面、连着线**（用户：「拉灵魂没有特效 完全看不出」，选了「灵魂站在外面+连线」）：灵魂从他身上朝她扯出
//!   `e_pull`，站在那里（`e_soul` 每 36 tick 播一遍，副本里不再画在他身上），每 tick 沿他和灵魂之间铺一串 `e_tether`
//!   （每节 `LINK_STEP` 远，投射物画面会转向）。他走出离灵魂 `e_leash` 外，或灵魂的 `e_t` tick 到了，就去掉
//!   `e_spirit`、挂 `e_vessel`（`e_vt` tick），播灵魂碎裂，身边长一条触手。
//!
//! - **两张 5v5 地图**（2026-11-10，用户：「要同时兼容原版地图和这个地图」）：第一次长触手时按这局的塔和水晶判断是哪张图
//!   （`game_places::terrain::map_of_sim`）。游戏自己的地图照旧（三张内置地图里挑）；Rin 的召唤师峡谷（1614545 见方）用峡谷
//!   作者的墙体文件（`terrain::rift_walls`，295 x 296 格、每格 60000/11：找墙边、贴墙靠的 0.35 格都按它的格子），没有文件时
//!   峡谷上不知道哪里有墙，触手都长在她身边（以前拿内置地图：峡谷近半边贴的是内置地图的墙、那里其实是空地）。
//!   2026-11-28：触手贴的是真墙（`rift_walls`）。以前拿墙往外长一格的那层（`rift_ground`，英雄中心站不住的地方），触手长在
//!   离真墙一格多（日志里 7527 到 8930）的空地上。
//!
//! - **触手有了身体（0.3.0，2026-11-14；用户：「召唤物的全做啊 剩下的一批英雄也做了啊」）**：英雄联盟的触手能被敌人的普攻打掉，
//!   刚长出来的 2 秒选不中，自己不出手（只听她的技能）。这里原来触手是一串画面，打不到。稳定 mod API 的 `spawn_unit`（公用部分
//!   在萨科附加包的 `summon.rs`）：每长一条触手排原生效果 `:tentacle`，在它长的地方生成一个「身体」单位（`league_illaoi_tentacle_body`，
//!   [`tentacle_spec`]：移速 1 不会走、攻击够不着任何人——触手不自己出手，生命是她上限的 `TENTACLE_HP_PCT`%），冒出来的那几 tick
//!   放逐着（看不见、选不中：英雄联盟的 2 秒），这时照旧放冒出来的画面；之后不再放摆动、沉下去的画面（身体自己的动作）。抽打照旧
//!   由本包打（抽打的画面在目标身上），从身体现在站的地方算够不够得着；身体被打掉，这条触手就没了；被新的挤掉时把身体放逐到它的
//!   时间结束（没有让单位消失的接口），照旧放沉下去的画面。生成不了（宿主没有这个接口、失败、测试开关 `unit=off`、读不成单位）
//!   就和以前一样是画面。日志里 `TENTACLE` 开头的行。
//!
//! 每个计时都在被动自己身上（被动跟着单位、每局一份，游戏并行跑的几局互不相干），不用全局变量。
//! 只有单元测试（经典 SDK 跑不了原生代码），要在游戏里看日志。
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_illaoi.log`，每次启动游戏重写，上一次的留在 .prev.log。

use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use game_places::terrain::{self, Map};
use mod_api_stable::*;
// 写死的技能距离 / 速度在大地图版跟着乘 1.3
use game_places::skill_scale::sk;

#[path = "../../league_camille_wall/src/maps.rs"]
mod maps;
pub mod souls;

#[path = "../../league_shaco_backstab/src/summon.rs"]
pub mod summon;

use summon::{Event, Flock};

const ID: &str = "league_illaoi";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_illaoi") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
const HERO: &str = "league_illaoi";
/// 触手画面的三段（tools/art/rig_illaoi.py TENT_PARTS）：冒出来、一次摆动、沉下去，tick。
pub const RISE_T: usize = 13;
pub const SWAY_T: usize = 72;
pub const SINK_T: usize = 18;
/// 灵魂画面（e_spirit，6 帧 x 100 ms）多久重播一次；灵魂线每节多远（tools/art/fx_illaoi_tether.py LENGTH x 1000）。
pub const SOUL_T: usize = 36;
pub const LINK_STEP: f64 = 10_000.0;
/// 本体一 tick 横着走了这么远才算转身（站着打、被推一下不算）。
pub const TURN: f64 = 300.0;
/// 灵魂挨打时飞回本体的鬼手多快（一 tick）。
pub const PULSE_SPEED: u64 = 8_000;
/// 游戏自己的地图的墙格子每格的世界单位（地图的 `walls`，卡密尔附加包同）。
const CELL: f64 = 32000.0;

fn il(x: &str) -> String {
    format!("{HERO}_{x}")
}

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_ILLAOI_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_illaoi.log");
        }
    }
    PathBuf::from("league_illaoi.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

pub(crate) fn wlog(msg: impl AsRef<str>) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // the file stays open (opening it for every line stalled the simulation thread in game, league_talon_vault)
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

/// The line's head: which simulation (kind, match, set - 0.2.52: without them the presims' `WATCH` lines, each its own
/// Illaoi's counts, read as one count climbing), the tick, the unit.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    /// 触手够得着的半径（主包 t_r）。
    pub t_r: u64,
    /// 触手活多少 tick（主包 t_life）。
    pub t_life: usize,
    /// 触手多久抽一下（主包 t_per；她大招期间 r_per）。
    pub t_per: usize,
    pub r_per: usize,
    /// 长出来后多久抽第一下（主包 t_first）。
    pub t_first: usize,
    /// 一下的伤害：t_dmg + t_ratio% 攻击力。
    pub t_dmg: usize,
    pub t_ratio: usize,
    /// 抽中英雄她回的血：p_heal + p_heal_r% 攻击力。
    pub p_heal: usize,
    pub p_heal_r: usize,
    /// 找墙的半径、没墙时长在身前多远（主包 p_reach / t_place）。
    pub p_reach: u64,
    pub t_place: u64,
    /// 大招长触手的半径（主包 r_r）。
    pub r_r: u64,
    /// 灵魂：持续、分担的百分比、拉断的距离、躯壳持续（主包 e_t / e_echo / e_leash / e_vt）。
    pub e_t: usize,
    pub e_echo: usize,
    pub e_leash: u64,
    pub e_vt: usize,
    /// 严酷训诫的标记持续、触手依次抽他的间隔（主包 w_mark_t / w_gap）。
    pub w_mark_t: usize,
    pub w_gap: usize,
    /// 长一条的冷却：1 级、18 级（之间按等级线性），每条活多久，同时最多几条（主包 p_cd_1 / p_cd_18 / t_long / t_most）。
    pub p_cd_1: usize,
    pub p_cd_18: usize,
    pub t_long: usize,
    pub t_most: usize,
    /// 并进被动的 Q：最近的触手抽她打中的目标，多久一次（主包 q_cd）；灵魂从身上扯出多远（e_pull）。
    pub q_cd: usize,
    pub e_pull: u64,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            t_r: 30000,
            t_life: 360,
            t_per: 90,
            r_per: 60,
            t_first: 40,
            t_dmg: 10,
            t_ratio: 35,
            p_heal: 6,
            p_heal_r: 6,
            p_reach: 60000,
            t_place: 15000,
            r_r: 45000,
            e_t: 300,
            e_echo: 15,
            e_leash: 150000,
            e_vt: 240,
            w_mark_t: 240,
            w_gap: 6,
            p_cd_1: 1200,
            p_cd_18: 600,
            t_long: 3600,
            t_most: 4,
            q_cd: 480,
            e_pull: 40000,
        }
    }
}

pub fn parse_params(json: &str) -> Params {
    let mut p = Params::default();
    for part in json.trim().trim_start_matches('{').trim_end_matches('}').split(',') {
        let mut kv = part.splitn(2, ':');
        let (Some(k), Some(v)) = (kv.next(), kv.next()) else { continue };
        let k = k.trim().trim_matches('"');
        let Ok(v) = v.trim().parse::<i64>() else { continue };
        let u = v.max(0) as usize;
        match k {
            "t_r" => p.t_r = u as u64,
            "t_life" => p.t_life = u,
            "t_per" => p.t_per = u.max(1),
            "r_per" => p.r_per = u.max(1),
            "t_first" => p.t_first = u,
            "t_dmg" => p.t_dmg = u,
            "t_ratio" => p.t_ratio = u,
            "p_heal" => p.p_heal = u,
            "p_heal_r" => p.p_heal_r = u,
            "p_reach" => p.p_reach = u as u64,
            "t_place" => p.t_place = u as u64,
            "r_r" => p.r_r = u as u64,
            "e_t" => p.e_t = u,
            "e_echo" => p.e_echo = u,
            "e_leash" => p.e_leash = u as u64,
            "e_vt" => p.e_vt = u,
            "w_mark_t" => p.w_mark_t = u,
            "w_gap" => p.w_gap = u,
            "p_cd_1" => p.p_cd_1 = u.max(1),
            "p_cd_18" => p.p_cd_18 = u.max(1),
            "t_long" => p.t_long = u,
            "t_most" => p.t_most = u.max(1),
            "q_cd" => p.q_cd = u,
            "e_pull" => p.e_pull = u as u64,
            _ => {}
        }
    }
    p
}

// ===================== 墙（单元测试用） =====================

/// 一张墙格子：`cells[y][x]` 为真是墙（`maps.rs` 的 `#`），每格 `cell` 见方，(0, 0) 格的角在 `origin`（游戏自己的地图
/// 32000、(0, 0)；峡谷的墙体文件 60000/11、(30000/11, 0)）。
#[derive(Clone, Debug, PartialEq)]
pub struct Walls {
    pub cells: Vec<Vec<bool>>,
    pub cell: f64,
    pub origin: (f64, f64),
}

impl Walls {
    pub fn from_rows(rows: &[&str]) -> Walls {
        Walls { cells: rows.iter().map(|r| r.chars().map(|c| c == '#').collect()).collect(), cell: CELL, origin: (0.0, 0.0) }
    }

    /// 峡谷的墙：有墙体文件就是文件的墙格；没有就是一格地图大小的空地（不知道哪里有墙：触手都长在她身边）。
    pub fn rift(walls: Option<&terrain::Walls>) -> Walls {
        match walls {
            Some(w) => Walls { cells: w.cells.clone(), cell: w.cell, origin: w.origin },
            None => Walls { cells: vec![vec![false]], cell: terrain::RIFT_EXTENT, origin: (0.0, 0.0) },
        }
    }

    fn wall_at(&self, cx: i64, cy: i64) -> bool {
        if cx < 0 || cy < 0 {
            return false; // 地图外不算（只找地图里的墙）
        }
        self.cells.get(cy as usize).and_then(|r| r.get(cx as usize)).copied().unwrap_or(false)
    }

    /// 世界坐标在墙里吗（地图外算墙）。
    pub fn is_wall(&self, x: f64, y: f64) -> bool {
        let (x, y) = (x - self.origin.0, y - self.origin.1);
        if x < 0.0 || y < 0.0 {
            return true;
        }
        let (cx, cy) = ((x / self.cell) as usize, (y / self.cell) as usize);
        self.cells.get(cy).and_then(|r| r.get(cx)).copied().unwrap_or(true)
    }

    pub fn count(&self) -> usize {
        self.cells.iter().flatten().filter(|c| **c).count()
    }

    /// `at` 附近 `reach` 内离 `at` 最近的墙边：挨着墙（上下左右）的空地格子的中心，往墙那边靠半格（触手贴着墙）。只看
    /// `reach` 以内的格子（峡谷的格子小：60000 的半径约 25 x 25 格）。
    pub fn edge_near(&self, at: (f64, f64), reach: f64) -> Option<(f64, f64)> {
        let (ox, oy, cell) = (self.origin.0, self.origin.1, self.cell);
        let (cx, cy) = (((at.0 - ox) / cell).floor() as i64, ((at.1 - oy) / cell).floor() as i64);
        let k = (reach / cell).ceil() as i64 + 1;
        let mut best: Option<((f64, f64), f64)> = None;
        for y in cy - k..=cy + k {
            for x in cx - k..=cx + k {
                if x < 0 || y < 0 || self.wall_at(x, y) || y as usize >= self.cells.len() {
                    continue;
                }
                if x as usize >= self.cells[y as usize].len() {
                    continue;
                }
                let toward: Vec<(f64, f64)> = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .filter(|(dx, dy)| self.wall_at(x + dx, y + dy))
                    .map(|(dx, dy)| (*dx as f64, *dy as f64))
                    .collect();
                if toward.is_empty() {
                    continue;
                }
                let n = toward.len() as f64;
                let (sx, sy) = toward.iter().fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
                let spot = (ox + (x as f64 + 0.5 + 0.35 * sx / n) * cell, oy + (y as f64 + 0.5 + 0.35 * sy / n) * cell);
                let d = dist(spot, at);
                if d <= reach && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((spot, d));
                }
            }
        }
        best.map(|(s, _)| s)
    }
}

pub fn builtin(mode: GameModeKindV1) -> Walls {
    Walls::from_rows(match mode {
        GameModeKindV1::Moba => &maps::MOBA,
        GameModeKindV1::SingleLane => &maps::SINGLE_LANE,
        GameModeKindV1::DeathMatch => &maps::DEATH_MATCH,
    })
}

/// 这局的地图：站进墙里的单位最少的那张，一样少时墙最多的（卡密尔附加包的 pick_grid）。
pub fn pick(points: &[(f64, f64)]) -> Walls {
    [GameModeKindV1::Moba, GameModeKindV1::SingleLane, GameModeKindV1::DeathMatch]
        .into_iter()
        .map(builtin)
        .map(|w| (points.iter().filter(|p| w.is_wall(p.0, p.1)).count(), w.count(), w))
        .min_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)))
        .map(|(_, _, w)| w)
        .unwrap_or_else(|| builtin(GameModeKindV1::Moba))
}

/// 峡谷的墙（墙体文件每次启动只读、只换一次，第一次到峡谷上才读）。触手长在真墙上，不看英雄站不住的那一圈。
static RIFT_WALLS: LazyLock<Walls> = LazyLock::new(|| Walls::rift(terrain::rift_walls()));

/// 这局的墙：峡谷（`map`）上是峡谷的（`rift`，第一次要时才取），游戏自己的地图照旧按单位的位置挑（[`pick`]）。
pub fn walls_for(map: Map, rift: impl FnOnce() -> &'static Walls, points: &[(f64, f64)]) -> Cow<'static, Walls> {
    match map {
        Map::Rift => Cow::Borrowed(rift()),
        Map::Native => Cow::Owned(pick(points)),
    }
}

pub fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// 没有墙时长在她身边：朝最近敌人的方向转 90 度（`side` 为 1 或 -1，左右轮着），离她 `reach`；没有敌人就在她左右。
pub fn beside(from: (f64, f64), foe: Option<(f64, f64)>, reach: f64, side: f64) -> (f64, f64) {
    let (dx, dy) = match foe {
        Some(t) if dist(from, t) > 1.0 => {
            let d = dist(from, t);
            ((t.0 - from.0) / d, (t.1 - from.1) / d)
        }
        _ => (0.0, 1.0),
    };
    (from.0 - dy * side * reach, from.1 + dx * side * reach)
}

/// 长一条触手的冷却：1 级 `p_cd_1`，18 级 `p_cd_18`，中间按等级线性（英雄联盟 20 – 10 秒）。
pub fn grow_cd(level: usize, p: &Params) -> usize {
    let l = level.clamp(1, 18) as f64;
    let (a, b) = (p.p_cd_1 as f64, p.p_cd_18 as f64);
    (a + (b - a) * (l - 1.0) / 17.0).round() as usize
}

/// 触手从 `start` 长出来，活够 `t_long`：冒出来以后整段整段地摆，到最后一段摆完的那一 tick 沉下去。
pub fn life_end(start: usize, t_long: usize) -> usize {
    let sways = (t_long.saturating_sub(RISE_T) + SWAY_T - 1) / SWAY_T;
    start + RISE_T + sways.max(1) * SWAY_T
}

/// 灵魂的画面名：英雄联盟的英雄有自己的（`souls.rs`；朝左的是镜像 `_l`），别的用通用幽灵 `e_soul`。
pub fn soul_look(champion: &str, left: bool) -> String {
    if souls::SOULS.binary_search(&champion).is_ok() {
        il(&format!("soul_{champion}{}", if left { "_l" } else { "" }))
    } else {
        il("e_soul")
    }
}

/// 本体朝哪边：这一 tick 往左走了 `TURN` 以上就朝左，往右就朝右，没怎么动就照旧（引擎接口读不到朝向）。
pub fn faces_left(was: bool, dx: f64) -> bool {
    if dx < -TURN {
        true
    } else if dx > TURN {
        false
    } else {
        was
    }
}

/// 灵魂站的地方：从他身上朝她扯出 `pull`（她比这还近就站在两人中间）。
pub fn spirit_spot(body: (f64, f64), her: (f64, f64), pull: f64) -> (f64, f64) {
    let d = dist(body, her);
    if d < 1.0 {
        return body;
    }
    let k = pull.min(d / 2.0) / d;
    (body.0 + (her.0 - body.0) * k, body.1 + (her.1 - body.1) * k)
}

/// 灵魂线：从 `a` 到 `b` 每 `step` 一节，每节的中心和方向（单位向量）。
pub fn tether_links(a: (f64, f64), b: (f64, f64), step: f64) -> Vec<((f64, f64), (f64, f64))> {
    let d = dist(a, b);
    if d < step / 2.0 {
        return Vec::new();
    }
    let n = (d / step).ceil() as usize;
    let (ux, uy) = ((b.0 - a.0) / d, (b.1 - a.1) / d);
    let len = d / n as f64;
    (0..n).map(|k| ((a.0 + ux * len * (k as f64 + 0.5), a.1 + uy * len * (k as f64 + 0.5)), (ux, uy))).collect()
}

// ===================== 选目标（单元测试用） =====================

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foe {
    pub id: usize,
    pub pos: (f64, f64),
    pub champion: bool,
    /// 灵魂被扯出来的、躯壳：触手会抽。
    pub marked: bool,
}

/// 触手自己抽谁（严酷训诫和 Q 另算）：够得着的灵魂、躯壳（`marked`），最近的；她大招期间（`fast`）没有就抽英雄。
/// 小兵、野怪和别的英雄平时都不抽（英雄联盟的触手平时不动）。
pub fn choose(foes: &[Foe], from: (f64, f64), reach: f64, fast: bool) -> Option<Foe> {
    let near: Vec<&Foe> = foes.iter().filter(|f| dist(f.pos, from) <= reach).collect();
    let by = |a: &&&Foe, b: &&&Foe| dist(a.pos, from).total_cmp(&dist(b.pos, from));
    near.iter()
        .filter(|f| f.marked)
        .min_by(by)
        .or_else(|| if fast { near.iter().filter(|f| f.champion).min_by(by) } else { None })
        .map(|f| **f)
}

pub fn strike_damage(dmg: usize, ratio: usize, attack: usize) -> usize {
    dmg + ratio * attack / 100
}

// ===================== 被动 =====================

fn fpos(p: (u64, u64)) -> (f64, f64) {
    (p.0 as f64, p.1 as f64)
}

fn at(p: (f64, f64)) -> InputTargetV1 {
    InputTargetV1::pos(p.0.round().max(0.0) as u64, p.1.round().max(0.0) as u64)
}

fn has_buff(sim: &StableSim<'_>, id: usize, name: &str) -> bool {
    sim.get_entity(id).is_some_and(|e| e.any_buff(|b| b.name() == name))
}

/// 一个计时 buff（先去掉再加：同名 buff 会叠）。
fn refresh(sim: &mut StableSim<'_>, id: usize, buff: &BuffV1) {
    sim.entity_remove_buff(id, &buff.name());
    sim.add_buff(id, buff);
}

#[derive(Clone, Debug)]
struct Tentacle {
    pos: (f64, f64),
    /// 沉下去的那一 tick（画面再播 SINK_T 就没了）。
    until: usize,
    /// 下一段摆动画面、自己下一次抽（灵魂、躯壳、大招）的 tick。
    sway: usize,
    next: usize,
    /// 0.3.0: its body (a unit of the flock).
    unit: Option<usize>,
    /// 大招长出来的触手：不占被动 t_most 上限、持续 8 秒（英雄联盟规则）。
    from_ult: bool,
}

/// 大招长出来的触手持续时长（8 秒 = 480 tick，与 build_illaoi.P["r_on"] 一致）。
pub const ULT_TENTACLE_LIFE: usize = 480;
/// 严酷训诫（W）触发触手拍打后的短去重锁（消费掉 w_mark 防止连 W 期间卡 240 拍）。
pub const W_DEDUP_T: usize = 6;
/// 每份模拟的唯一编号（隔离并行预模拟 / 回放的全局表）。
static NEXT_SIM: AtomicU64 = AtomicU64::new(1);
pub const SIM_TAG: &str = "league_illaoi_sim:";
const MAP_CAP: usize = 256;

fn sim_no(sim: &StableSim<'_>, id: usize) -> u64 {
    sim.get_entity(id).map_or(0, |e| {
        e.find_buff(|b| b.name().strip_prefix(SIM_TAG).and_then(|v| v.parse().ok()))
            .unwrap_or(0)
    })
}

// ===================== 触手的身体（0.3.0） =====================

/// The body's unit name: the game draws it from asset/base/aseprite_resources/champions/<name>, which mod.override_info
/// sends to the main pack's league/champions/<name> (tools/art/unit_illaoi_tentacle.py: the tentacle's dense squares as
/// plain frames, the size it has on screen today). Not the effect sheet's name: league.dll finds dense frames by the
/// resource's last name alone, and league_illaoi_tentacle is a registered EFFECTS row.
pub const TENTACLE_BODY: &str = "league_illaoi_tentacle_body";
pub const T_UID: &str = "league_illaoi_t_uid";
/// League (wiki, 2026-11-14): a tentacle dies to enemy basic attacks, a few of them; here a share of her health cap a few
/// champion attacks take, no armour, no magic resistance.
pub const TENTACLE_HP_PCT: usize = 20;
/// Its attack reaches nowhere (a tentacle strikes only on her abilities' word): it never swings on its own.
pub const TENTACLE_REACH: usize = 1;
const UID_TICKS: usize = 6;
/// Bodies on the books at once (t_most and the Leap of Faith's, with room); a body gone within this many ticks was never
/// really there.
const BODY_CAP: usize = 10;
pub const LOST_AGE: usize = 6;

/// The test knobs (`league_illaoi.cfg` beside the log), read once.
static KNOBS: LazyLock<summon::Knobs> = LazyLock::new(|| summon::Knobs::read(&LOG_PATH.with_extension("cfg")));

/// Lines of each kind of the bodies' a launch (league_shaco_backstab's): the server's presims the first 40, then every
/// 200th; the match on screen all.
static COUNTS: LazyLock<Mutex<std::collections::HashMap<&'static str, usize>>> = LazyLock::new(|| Mutex::new(Default::default()));

fn tally(sim: &StableSim<'_>, kind: &'static str) -> Option<usize> {
    let shown = sim.sim_origin().and_then(|o| SimOriginKindV1::from_code(o.kind)).is_some_and(|k| {
        matches!(k, SimOriginKindV1::ClientMatchView | SimOriginKindV1::ClientSpectate | SimOriginKindV1::ClientReplay)
    });
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.entry(kind).or_insert(0);
    *n += 1;
    (shown || *n <= 40 || *n % 200 == 0).then_some(*n)
}

/// A tentacle's body from her numbers now (`stat`, her health cap `max_hp`) for `life` ticks: move speed 1, an attack
/// that reaches nowhere and harms nobody.
pub fn tentacle_spec(stat: &StatV1, max_hp: usize, life: usize) -> summon::Spec {
    summon::Spec {
        name: TENTACLE_BODY.to_string(),
        life,
        stat: StatV1 { attack: 0, magic_power: stat.magic_power, hp: (max_hp * TENTACLE_HP_PCT / 100).max(1), defence: 0, magic_resistance: 0,
                       move_speed: 1, hp_regen: 0, stack: 0, crit_chance: 0 },
        attack: UnitAttackV1 { attack_ratio: 0, attack: 0, range: TENTACLE_REACH, cooltime: 600, duration: 12, start_timing: 6,
                               cancelable: false, attack_type: AttackTypeV1::BaseAttack.code() },
    }
}

/// `:tentacle` - a tentacle's body where it grows (the input), for the life the input's queued delay leaves (the passive
/// hands the ticks over through `LIVES`); banished while its rise picture plays.
struct TentacleFx;

/// The lives the passive asked for, keyed by (sim_no, caster, x, y) so parallel presims never collide.
static LIVES: LazyLock<Mutex<Vec<((u64, usize, u64, u64), usize)>>> = LazyLock::new(|| Mutex::new(Vec::new()));
/// 阵亡期间托管的触手与灵魂（`StablePassive::on_update` 阵亡期间停跑，由 `league_illaoi:pulse` 接力）。
static DEAD: LazyLock<Mutex<HashMap<(u64, usize), DeadProphet>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone)]
struct DeadProphet {
    player: usize,
    team: usize,
    attack: usize,
    prophet: Prophet,
}

impl StableEffectType for TentacleFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        if InputTargetKindV1::from_code(input.kind) != Some(InputTargetKindV1::Pos) {
            return;
        }
        let sid = sim_no(sim, caster);
        let key = (sid, caster, input.x, input.y);
        let life = {
            let mut all = LIVES.lock().unwrap_or_else(|e| e.into_inner());
            let k = all.iter().position(|(k, _)| *k == key);
            k.map(|k| all.remove(k).1)
        };
        let Some(life) = life else { return };
        let Some((team, stat, max)) = sim.get_entity(caster).map(|e| (e.team(), e.stat(), e.hp().1)) else { return };
        let spec = tentacle_spec(&stat, max, life).with(&KNOBS);
        let spot = (input.x as f64, input.y as f64);
        match summon::spawn(sim, caster, team, spot, &spec) {
            Some(id) => {
                sim.add_buff(caster, &BuffV1::timed(&summon::handoff(T_UID, id), UID_TICKS));
                // League's: untargetable while it rises (here the rise picture's RISE_T ticks, unseen too)
                let hidden = sim.entity_banish(caster, id, RISE_T.saturating_sub(1).max(1), "", "");
                if let Some(k) = tally(sim, "body spawn") {
                    wlog(format!("{} TENTACLE SPAWN #{k}: unit #{id} for team {team} at {}, banished while it rises: {}: {}",
                                 head(sim, caster), summon::pt(spot), if hidden { "yes" } else { "REFUSED" }, spec.shown()));
                }
            }
            None => {
                if let Some(k) = tally(sim, "body fail") {
                    wlog(format!("{} TENTACLE SPAWN FAILED #{k}: spawn_unit gave no unit for '{}' at {} - the tentacle's pictures as \
                                  before", head(sim, caster), spec.name, summon::pt(spot)));
                }
            }
        }
    }
}

struct PulseFx;
impl StableEffectType for PulseFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        let sid = if InputTargetKindV1::from_code(input.kind) == Some(InputTargetKindV1::Pos) {
            input.x
        } else {
            sim_no(sim, caster)
        };
        let k = (sid, caster);
        if sim.get_entity(caster).is_some_and(|e| e.is_alive()) {
            return;
        }
        let Some(mut d) = DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&k) else {
            return;
        };
        let pos = sim.get_entity(caster).map(|e| fpos(e.pos())).unwrap_or((0.0, 0.0));
        d.prophet.bodies_tick(sim, caster, d.player, d.team, pos);
        let us = units(sim, d.team);
        d.prophet.spirits(sim, caster, &us, pos);
        d.prophet.pictures(sim, caster);
        d.prophet.fire(sim, caster, &us, d.attack, false);
        let keep = !d.prophet.tentacles.is_empty() || !d.prophet.spirits.is_empty() || !d.prophet.lashes.is_empty();
        if keep {
            let mut dead = DEAD.lock().unwrap_or_else(|e| e.into_inner());
            if dead.len() > MAP_CAP {
                let floor = sid.saturating_sub(MAP_CAP as u64);
                dead.retain(|&(s, _), _| s >= floor);
            }
            dead.insert(k, d);
            drop(dead);
            let _ = sim.queue_effect(
                &format!("{ID}:pulse"),
                AttackTypeV1::Skill,
                caster,
                &InputTargetV1::pos(sid, 0),
                1,
            );
        }
    }
}

/// Her tentacles' bodies, as her passive keeps them.
#[derive(Clone)]
struct Bodies {
    flock: Flock<()>,
}

impl Default for Bodies {
    fn default() -> Self {
        Bodies { flock: Flock::new(T_UID, BODY_CAP, 3_600) }
    }
}

#[derive(Clone, Debug)]
struct Spirit {
    target: usize,
    spot: (f64, f64),
    /// 被扯出灵魂的英雄的 id（选画面：他自己的、朝哪边），本体朝左没有，上一 tick 本体的 x。
    champion: String,
    left: bool,
    last_x: f64,
    until: usize,
    /// 灵魂画面下一次重播的 tick。
    pic: usize,
}

/// 等着抽某个人的一下（严酷训诫、Q）：记住出手的触手，落地时校验触手仍存活且够得着。
#[derive(Clone, Debug)]
struct Lash {
    due: usize,
    target: usize,
    why: &'static str,
    tentacle_unit: Option<usize>,
    origin: (f64, f64),
}

/// 每个俄洛伊一份。
#[derive(Clone, Default)]
struct Prophet {
    p: Params,
    sim: u64,
    player: usize,
    /// 这局的墙（第一次长触手时定下；峡谷的是共用的那一份）。
    walls: Option<Cow<'static, Walls>>,
    tentacles: Vec<Tentacle>,
    spirits: Vec<Spirit>,
    marked: Vec<(usize, usize)>,
    lashes: Vec<Lash>,
    /// 本 tick 触手自己打出的伤害目标（防止 `on_attack` 自递归触发 Q）。
    own_strike_tick: usize,
    own_strikes: Vec<usize>,
    /// 下一条按冷却长的 tick（0：还没定）、下一下 Q 能抽的 tick、身边长时轮到哪一侧。
    next_grow: usize,
    q_next: usize,
    side: bool,
    n_grown: usize,
    n_wall: usize,
    n_strike: usize,
    n_marked: usize,
    n_echo: usize,
    n_vessel: usize,
    n_q: usize,
    n_refused: usize,
    next_report: usize,
    /// 0.3.0: her tentacles' bodies.
    b: Bodies,
}

struct Unit {
    id: usize,
    pos: (f64, f64),
    champion: bool,
    enemy: bool,
    targetable: bool,
}

fn units(sim: &StableSim<'_>, team: usize) -> Vec<Unit> {
    let mut out = Vec::new();
    for i in 0..sim.entity_count() {
        let Some(e) = sim.entity_at(i) else { continue };
        if !e.is_alive() {
            continue;
        }
        let ok = matches!(
            e.kind(),
            Some(EntityKindV1::Champion | EntityKindV1::Minion | EntityKindV1::Jungle | EntityKindV1::Epic | EntityKindV1::Serpen)
        );
        if ok {
            out.push(Unit {
                id: e.id(),
                pos: fpos(e.pos()),
                champion: e.kind() == Some(EntityKindV1::Champion),
                enemy: e.team() != team,
                targetable: e.is_targetable(),
            });
        }
    }
    out
}

/// 一节灵魂线：投射物画面在 `c`、朝 `dir`，1 tick 就飞到头（league_akshan 的绳子）。
fn link(sim: &mut StableSim<'_>, me: usize, c: (f64, f64), dir: (f64, f64)) -> bool {
    let spec = ProjectileSpawnV1 {
        caster_id: me,
        team: sim.get_entity(me).map_or(0, |e| e.team()),
        x: c.0.round().max(0.0) as u64,
        y: c.1.round().max(0.0) as u64,
        radius: 1_000,
        speed: 1_000,
        move_kind: ProjectileMoveKindV1::Linear.code(),
        target_id: 0,
        target_x: (c.0 + dir.0 * 1_000.0).round().max(0.0) as u64,
        target_y: (c.1 + dir.1 * 1_000.0).round().max(0.0) as u64,
        penetrate: true,
        attack_type: AttackTypeV1::Skill.code(),
        casting_type: CastingTypeV1::Position.code(),
        casting_target: CastingTargetV1::None.code(),
    };
    sim.spawn_projectile(&il("e_tether"), &format!("{ID}:noop"), &spec)
}

/// 灵魂挨打（用户：「打灵魂时也没特效啊 别人看了不知道在干嘛」）：灵魂身上一闪（`e_echo`），一道鬼手（`e_grab`）顺着线飞回本体。
fn echo_fx(sim: &mut StableSim<'_>, me: usize, spot: (f64, f64), body: (f64, f64)) {
    sim.play_view_effect(&il("e_echo"), me, &at(spot), 0, 0, 0);
    if dist(spot, body) < 2_000.0 {
        return;
    }
    let spec = ProjectileSpawnV1 {
        caster_id: me,
        team: sim.get_entity(me).map_or(0, |e| e.team()),
        x: spot.0.round().max(0.0) as u64,
        y: spot.1.round().max(0.0) as u64,
        radius: 1_000,
        // 灵魂线在大地图版长 1.3 倍，鬼手跟着快，飞回去的时间不变
        speed: sk(PULSE_SPEED),
        move_kind: ProjectileMoveKindV1::Linear.code(),
        target_id: 0,
        target_x: body.0.round().max(0.0) as u64,
        target_y: body.1.round().max(0.0) as u64,
        penetrate: true,
        attack_type: AttackTypeV1::Skill.code(),
        casting_type: CastingTypeV1::Position.code(),
        casting_target: CastingTargetV1::None.code(),
    };
    sim.spawn_projectile(&il("e_grab"), &format!("{ID}:noop"), &spec);
}

impl Prophet {
    /// 灵魂被扯出来的英雄 `target` 挨了一下：灵魂闪一下、一道鬼手飞回本体。
    fn echoed(&self, sim: &mut StableSim<'_>, me: usize, target: usize) {
        let Some(s) = self.spirits.iter().find(|s| s.target == target) else { return };
        let Some(body) = sim.get_entity(target).map(|e| fpos(e.pos())) else { return };
        echo_fx(sim, me, s.spot, body);
    }

    fn walls(&mut self, sim: &StableSim<'_>, us: &[Unit]) -> &Walls {
        if self.walls.is_none() {
            let map = terrain::map_of_sim(sim);
            if map == Map::Rift {
                static MET: AtomicBool = AtomicBool::new(false);
                if !MET.swap(true, Ordering::Relaxed) {
                    wlog(format!("== Rift: tentacles grow on the Rift's walls' edges (from its walls file; with no file \
                                  no wall is known there and they grow beside her); {} ==", terrain::rift_status()));
                }
            }
            let points: Vec<(f64, f64)> = us.iter().map(|u| u.pos).collect();
            self.walls = Some(walls_for(map, || &*RIFT_WALLS, &points));
        }
        self.walls.as_ref().unwrap()
    }

    /// 在 `near` 附近长一条触手：先找墙边，没有就在 `fallback`；被动/躯壳触手受 `t_most` 上限约束，大招触手可超上限活 8 秒。
    fn grow(&mut self, sim: &mut StableSim<'_>, me: usize, us: &[Unit], near: (f64, f64), fallback: (f64, f64), why: &str) {
        self.grow_kind(sim, me, us, near, fallback, why, false);
    }

    fn grow_kind(&mut self, sim: &mut StableSim<'_>, me: usize, us: &[Unit], near: (f64, f64), fallback: (f64, f64), why: &str, from_ult: bool) {
        let reach = self.p.p_reach as f64;
        let edge = self.walls(sim, us).edge_near(near, reach);
        let pos = edge.unwrap_or(fallback);
        let tick = sim.tick();
        if from_ult {
            while self.tentacles.len() >= BODY_CAP {
                let old = self.tentacles.remove(0);
                sim.play_view_effect(&il("tentacle_sink"), me, &at(old.pos), 0, 0, 0);
                self.put_away(sim, me, &old, "at body cap");
            }
        } else {
            while self.tentacles.iter().filter(|t| !t.from_ult).count() >= self.p.t_most {
                let Some(idx) = self.tentacles.iter().position(|t| !t.from_ult) else { break };
                let old = self.tentacles.remove(idx);
                sim.play_view_effect(&il("tentacle_sink"), me, &at(old.pos), 0, 0, 0);
                self.put_away(sim, me, &old, "pushed out by a new one");
            }
        }
        let dur = if from_ult { ULT_TENTACLE_LIFE } else { self.p.t_long };
        let until = life_end(tick, dur);
        self.tentacles.push(Tentacle { pos, until, sway: tick + RISE_T, next: tick + self.p.t_first, unit: None, from_ult });
        self.ask_body(sim, me, pos, until.saturating_sub(tick) + SINK_T);
        sim.play_view_effect(&il("tentacle_rise"), me, &at(pos), 0, 0, 0);
        sim.play_view_effect(&il("p_spawn"), me, &at(pos), 0, 0, 0);
        sim.play_sfx(&il("p_spawn"), me, &at(pos));
        self.n_grown += 1;
        if edge.is_some() {
            self.n_wall += 1;
        }
        if self.n_grown <= 20 || self.n_grown % 50 == 0 {
            wlog(format!("{} GROW #{} ({why}): at ({:.0}, {:.0}){}, {} standing", head(sim, me), self.n_grown, pos.0, pos.1,
                         if edge.is_some() { " on a wall's edge" } else { " beside her" }, self.tentacles.len()));
        }
    }

    fn ensure_sim_tag(&mut self, sim: &mut StableSim<'_>, me: usize) -> u64 {
        if self.sim == 0 {
            self.sim = NEXT_SIM.fetch_add(1, Ordering::Relaxed);
        }
        if sim_no(sim, me) != self.sim {
            let tag = format!("{SIM_TAG}{}", self.sim);
            sim.entity_remove_buff(me, &tag);
            sim.add_buff(me, &BuffV1::named(&tag));
        }
        self.sim
    }

    /// A body for the tentacle growing at `pos`, living `life` ticks (to the end of its sink): `:tentacle` queued.
    fn ask_body(&mut self, sim: &mut StableSim<'_>, me: usize, pos: (f64, f64), life: usize) {
        if KNOBS.off {
            return;
        }
        let sid = self.ensure_sim_tag(sim, me);
        let input = at(pos);
        {
            let mut all = LIVES.lock().unwrap_or_else(|e| e.into_inner());
            all.push(((sid, me, input.x, input.y), life));
            if all.len() > MAP_CAP {
                all.remove(0);
            }
        }
        if !sim.queue_effect(&format!("{ID}:tentacle"), AttackTypeV1::Skill, me, &input, 1) {
            TentacleFx.apply(sim, 0, me, input);
        }
    }

    /// A tentacle gone before its time (pushed out): its body banished to the end of its life (no API ends a unit).
    fn put_away(&mut self, sim: &mut StableSim<'_>, me: usize, t: &Tentacle, why: &str) {
        let Some(id) = t.unit else { return };
        let tick = sim.tick();
        let left = self.b.flock.get(id).map_or(0, |m| m.unit.left(tick));
        let ok = left > 0 && sim.get_entity(id).is_some_and(|e| e.is_alive()) && sim.entity_banish(me, id, left, "", "");
        if let Some(k) = tally(sim, "body away") {
            wlog(format!("{} TENTACLE AWAY #{k}: {why} - the body #{id} banished for its last {left} ticks: {}", head(sim, me),
                         if ok { "yes" } else { "REFUSED or gone" }));
        }
    }

    /// Where a tentacle's body stands now (its unit alive under its id), if it has one.
    fn body_at(&self, sim: &StableSim<'_>, t: &Tentacle) -> Option<(f64, f64)> {
        let id = t.unit?;
        let m = self.b.flock.get(id)?;
        sim.get_entity(id).filter(|e| e.is_alive() && e.name().unwrap_or_default() == m.unit.name).map(|e| fpos(e.pos()))
    }

    /// The bodies' part of a tick: the flock looked at; a body linked to its tentacle; a destroyed one takes it.
    fn bodies_tick(&mut self, sim: &mut StableSim<'_>, me: usize, player: usize, team: usize, here: (f64, f64)) {
        let tick = sim.tick();
        for ev in self.b.flock.tick(sim, me, team, player, Some(here)) {
            match ev {
                Event::NoUnit { .. } => {}
                Event::Look { id, n, line } => {
                    let (spot, born) = self.b.flock.get(id).map_or(((0.0, 0.0), tick), |m| (m.unit.at, m.unit.born));
                    // the live game (2026-11-14): what is done to a unit on its spawn tick may be overwritten - still seen
                    // while it rises: banished again for the rest of the rise
                    let hide = (born + RISE_T).saturating_sub(tick);
                    let again = hide > 1 && sim.get_entity(id).is_some_and(|e| e.is_targetable()) && sim.entity_banish(me, id, hide - 1, "", "");
                    let t = self.tentacles.iter_mut().filter(|t| t.unit.is_none() && t.until > tick)
                        .min_by(|a, b| dist(a.pos, spot).total_cmp(&dist(b.pos, spot)))
                        .filter(|t| dist(t.pos, spot) <= 3_000.0);
                    let linked = t.map(|t| t.unit = Some(id)).is_some();
                    let wall = self.walls.as_ref().is_some_and(|w| w.is_wall(spot.0, spot.1));
                    if let Some(k) = tally(sim, "body look") {
                        wlog(format!("{} TENTACLE #{n} LOOK #{k}: {line}; in a wall cell: {}{}{}", head(sim, me), if wall { "YES" } else { "no" },
                                     if linked { "" } else { " - NO tentacle of hers stands there: it only stands" },
                                     if again { format!(" - targetable while it rises: banished again for {} ticks", hide - 1) } else { String::new() }));
                    }
                }
                Event::Lost { id, why, .. } => {
                    if let Some(k) = tally(sim, "body lost") {
                        wlog(format!("{} TENTACLE LOST #{k}: the unit #{id} spawn_unit named never read as one in {} ticks ({why}) - \
                                      the tentacle's pictures as before", head(sim, me), summon::FLOCK_LOOKS));
                    }
                }
                Event::Line { n, line, .. } => {
                    if let Some(k) = tally(sim, "body unit") {
                        wlog(format!("{} TENTACLE #{n} #{k}: {line}", head(sim, me)));
                    }
                }
                Event::Over { member, end } => {
                    let id = member.unit.id;
                    let mut then = String::new();
                    if end.fate == summon::Fate::Killed {
                        let before = self.tentacles.len();
                        self.tentacles.retain(|t| t.unit != Some(id));
                        if self.tentacles.len() < before {
                            then = " - the tentacle is gone: it lashes no more".to_string();
                        }
                    }
                    if let Some(k) = tally(sim, "body over") {
                        wlog(format!("{} TENTACLE #{} OVER #{k}: {}{then}", head(sim, me), member.unit.n, end.text));
                    }
                }
                Event::LetGo { member } => {
                    if let Some(k) = tally(sim, "body let go") {
                        wlog(format!("{} TENTACLE #{} LET GO #{k}: {BODY_CAP} bodies on the books - the unit #{} is out there, no \
                                      longer watched", head(sim, me), member.unit.n, member.unit.id));
                    }
                }
                Event::Wake { n, line } => {
                    if let Some(k) = tally(sim, "body wake") {
                        wlog(format!("{} TENTACLE #{n} WAKE #{k}: {line}", head(sim, me)));
                    }
                }
            }
        }
    }

    /// A line for a hook that fired while bodies of hers are out.
    fn hooked(&self, sim: &StableSim<'_>, hook: &str, me: usize, entity: usize, other: usize, damage: Option<usize>) {
        if self.b.flock.live.is_empty() {
            return;
        }
        let who = match self.b.flock.get(entity) {
            Some(m) => format!("the tentacle's body #{}", m.unit.n),
            None if entity == me => "Illaoi".to_string(),
            None => "neither Illaoi nor a tentacle of hers".to_string(),
        };
        if let Some(k) = tally(sim, "body hook") {
            wlog(format!("{} TENTACLE HOOK #{k} {hook}: entity #{entity} ({who}) -> #{other}{}", head(sim, me),
                         damage.map(|d| format!(", damage {d}")).unwrap_or_default()));
        }
    }

    /// 被动的冷却到了：长一条（她活着才长；第一条在开局后半个冷却）。
    fn timer(&mut self, sim: &mut StableSim<'_>, me: usize, us: &[Unit], pos: (f64, f64), level: usize) {
        let tick = sim.tick();
        let cd = grow_cd(level, &self.p);
        if self.next_grow == 0 {
            self.next_grow = tick + cd / 2;
            return;
        }
        if tick < self.next_grow {
            return;
        }
        self.next_grow = tick + cd;
        let foe = us.iter().filter(|u| u.enemy).min_by(|a, b| dist(a.pos, pos).total_cmp(&dist(b.pos, pos))).map(|u| u.pos);
        self.side = !self.side;
        let fallback = beside(pos, foe, self.p.t_place as f64, if self.side { 1.0 } else { -1.0 });
        self.grow(sim, me, us, pos, fallback, "its time");
    }

    /// 触手的画面：摆动一段接一段，到时候沉下去。
    fn pictures(&mut self, sim: &mut StableSim<'_>, me: usize) {
        let tick = sim.tick();
        let mut gone = Vec::new();
        for t in self.tentacles.iter_mut() {
            // with a body: its own sway and sink (the body ends then too)
            if tick >= t.until {
                if t.unit.is_none() {
                    gone.push(t.pos);
                }
            } else if tick >= t.sway {
                t.sway += SWAY_T;
                if t.unit.is_none() {
                    sim.play_view_effect(&il("tentacle_sway"), me, &at(t.pos), 0, 0, 0);
                }
            }
        }
        self.tentacles.retain(|t| tick < t.until);
        for p in gone {
            sim.play_view_effect(&il("tentacle_sink"), me, &at(p), 0, 0, 0);
        }
    }

    /// 一下：伤害、画面、抽中英雄回血。标记自发伤害避免 `on_attack` 自递归触发 Q / 重复回响。
    fn strike(&mut self, sim: &mut StableSim<'_>, me: usize, attack: usize, target: usize, champion: bool, why: &str) {
        let Some(t) = sim.get_entity(target) else { return };
        if !t.is_alive() || !t.is_targetable() {
            return;
        }
        let tp = fpos(t.pos());
        let dmg = strike_damage(self.p.t_dmg, self.p.t_ratio, attack);
        let tick = sim.tick();
        if self.own_strike_tick != tick {
            self.own_strike_tick = tick;
            self.own_strikes.clear();
        }
        self.own_strikes.push(target);
        sim.deal_damage_typed(me, target, dmg, DamageTypeV1::Ad, AttackTypeV1::Skill);
        sim.play_view_effect(&il("lash"), me, &at(tp), 0, 0, 0);
        sim.play_view_effect(&il("p_slam"), me, &at(tp), 0, 0, 0);
        let hit = InputTargetV1::target(target);
        sim.play_view_effect(&il("p_hit"), me, &hit, 0, 0, 0);
        sim.play_sfx(&il("p_hit"), me, &hit);
        if champion && sim.get_entity(me).is_some_and(|e| e.is_alive()) {
            sim.heal(me, me, strike_damage(self.p.p_heal, self.p.p_heal_r, attack));
            refresh(sim, me, &BuffV1::timed(&il("p_heal"), 36));
        }
        self.n_strike += 1;
        if self.n_strike <= 20 || self.n_strike % 100 == 0 {
            wlog(format!("{} STRIKE #{} ({why}): #{target}{} for {dmg}", head(sim, me), self.n_strike,
                         if champion { " (champion)" } else { "" }));
        }
    }

    /// 大招落地：每个 r_r 内的可选中敌方英雄和场内灵魂各长一条 8 秒触手（不顶掉被动触手）。
    fn signals(&mut self, sim: &mut StableSim<'_>, me: usize, us: &[Unit], pos: (f64, f64)) {
        if has_buff(sim, me, &il("r_new")) {
            sim.entity_remove_buff(me, &il("r_new"));
            let r = self.p.r_r as f64;
            let mut near: Vec<(f64, f64)> = us
                .iter()
                .filter(|u| u.enemy && u.champion && u.targetable && dist(u.pos, pos) <= r)
                .map(|u| u.pos)
                .collect();
            for s in &self.spirits {
                if dist(s.spot, pos) <= r {
                    near.push(s.spot);
                }
            }
            for cp in near {
                self.grow_kind(sim, me, us, cp, cp, "leap of faith", true);
            }
        }
    }

    /// 新挂上灵魂的英雄：灵魂朝她扯出来站着；每 tick 画灵魂和线；灵魂到时或拉断：躯壳。
    fn spirits(&mut self, sim: &mut StableSim<'_>, me: usize, us: &[Unit], her: (f64, f64)) {
        let tick = sim.tick();
        let spirit = il("e_spirit");
        for u in us.iter().filter(|u| u.enemy && u.champion) {
            if !self.spirits.iter().any(|s| s.target == u.id) && has_buff(sim, u.id, &spirit) {
                let spot = spirit_spot(u.pos, her, self.p.e_pull as f64);
                let champion = sim.get_entity(u.id).and_then(|e| e.name()).unwrap_or_default();
                // he faces her when she tears it out (he fights her); then the way he walks
                let left = her.0 < u.pos.0;
                self.spirits.push(Spirit { target: u.id, spot, champion, left, last_x: u.pos.0, until: tick + self.p.e_t,
                                           pic: tick });
                wlog(format!("{} SPIRIT: #{} torn out to ({:.0}, {:.0}), {:.0} from its body", head(sim, me), u.id, spot.0,
                             spot.1, dist(spot, u.pos)));
            }
        }
        let mut broken = Vec::new();
        self.spirits.retain(|s| {
            let Some(u) = us.iter().find(|u| u.id == s.target) else { return false };
            let far = dist(u.pos, s.spot) > self.p.e_leash as f64;
            if far || tick >= s.until {
                broken.push((s.target, u.pos, far));
                return false;
            }
            true
        });
        let mut drawn = Vec::new();
        for s in self.spirits.iter_mut() {
            let x = us.iter().find(|u| u.id == s.target).map_or(s.last_x, |u| u.pos.0);
            let left = faces_left(s.left, x - s.last_x);
            s.last_x = x;
            // the ghost faces the way its body does: drawn again at once when he turns (「相反问题解决了啊」)
            if tick >= s.pic || left != s.left {
                s.left = left;
                s.pic = tick + SOUL_T;
                sim.play_view_effect(&soul_look(&s.champion, s.left), me, &at(s.spot), 0, 0, 0);
            }
            if let Some(u) = us.iter().find(|u| u.id == s.target) {
                drawn.push((s.spot, Some(u.pos)));
            }
        }
        for (spot, body) in drawn {
            match body {
                None => {}
                Some(b) => {
                    for (c, dir) in tether_links(spot, b, LINK_STEP) {
                        if !link(sim, me, c, dir) {
                            self.n_refused += 1;
                            if self.n_refused <= 3 {
                                wlog(format!("{} TETHER: a link refused by spawn_projectile", head(sim, me)));
                            }
                        }
                    }
                }
            }
        }
        for (target, tp, far) in broken {
            sim.entity_remove_buff(target, &spirit);
            refresh(sim, target, &BuffV1::timed(&il("e_vessel"), self.p.e_vt));
            sim.play_view_effect(&il("e_break"), me, &InputTargetV1::target(target), 0, 0, 0);
            sim.play_sfx(&il("e_break"), me, &InputTargetV1::target(target));
            self.n_vessel += 1;
            wlog(format!("{} VESSEL: #{target} ({})", head(sim, me), if far { "walked off its spirit" } else { "spirit ran out" }));
            self.grow(sim, me, us, tp, tp, "vessel");
        }
    }

    /// 严酷训诫新打中的人：消费 `w_mark` 并让够得着的触手依次抽他（短锁 6 拍防重，不卡大招期间 1.67s 连 W）。
    fn lessons(&mut self, sim: &mut StableSim<'_>, me: usize, us: &[Unit]) {
        let tick = sim.tick();
        let mark = il("w_mark");
        self.marked.retain(|(_, until)| *until > tick);
        for u in us.iter().filter(|u| u.enemy && u.targetable) {
            if self.marked.iter().any(|(id, _)| *id == u.id) || !has_buff(sim, u.id, &mark) {
                continue;
            }
            sim.entity_remove_buff(u.id, &mark);
            self.marked.push((u.id, tick + W_DEDUP_T));
            self.n_marked += 1;
            let reach = self.p.t_r as f64 * 1.5;
            let in_reach: Vec<(Option<usize>, (f64, f64))> = self
                .tentacles
                .iter()
                .filter(|t| dist(t.pos, u.pos) <= reach)
                .map(|t| (t.unit, t.pos))
                .collect();
            let n = in_reach.len();
            for (k, (tunit, origin)) in in_reach.into_iter().enumerate() {
                self.lashes.push(Lash {
                    due: tick + 1 + k * self.p.w_gap,
                    target: u.id,
                    why: "lesson",
                    tentacle_unit: tunit,
                    origin,
                });
            }
            if self.n_marked <= 20 {
                wlog(format!("{} LESSON: #{} - {n} tentacles lash it", head(sim, me), u.id));
            }
        }
    }

    fn fire(&mut self, sim: &mut StableSim<'_>, me: usize, us: &[Unit], attack: usize, fast: bool) {
        let tick = sim.tick();
        let vessel = il("e_vessel");
        let spirited: Vec<usize> = self.spirits.iter().map(|s| s.target).collect();
        let foes: Vec<Foe> = us
            .iter()
            .filter(|u| u.enemy && u.targetable)
            .map(|u| Foe { id: u.id, pos: u.pos, champion: u.champion,
                           marked: spirited.contains(&u.id) || has_buff(sim, u.id, &vessel) })
            .collect();
        let per = if fast { self.p.r_per } else { self.p.t_per };
        let reach = self.p.t_r as f64;
        let lash_reach = reach * 1.5;
        let mut hits = Vec::new();
        let now_at: Vec<Option<(f64, f64)>> = self.tentacles.iter().map(|t| self.body_at(sim, t)).collect();
        for (t, body) in self.tentacles.iter_mut().zip(now_at) {
            if let Some(b) = body {
                t.pos = b; // pushed, pulled: it reaches from where its body stands
            }
            if t.next > tick {
                continue;
            }
            if let Some(f) = choose(&foes, t.pos, reach, fast) {
                t.next = tick + per;
                hits.push((f.id, f.champion, if f.marked { "spirit or vessel" } else { "leap of faith" }));
            }
        }
        let (due, wait): (Vec<Lash>, Vec<Lash>) = std::mem::take(&mut self.lashes).into_iter().partition(|l| l.due <= tick);
        self.lashes = wait;
        for l in due {
            let Some(u) = us.iter().find(|u| u.id == l.target && u.targetable) else { continue };
            let still_live = match l.tentacle_unit {
                Some(uid) => self.tentacles.iter().any(|t| t.unit == Some(uid) && dist(t.pos, u.pos) <= lash_reach),
                None => self.tentacles.iter().any(|t| dist(t.pos, l.origin) < 1.0 && dist(t.pos, u.pos) <= lash_reach),
            };
            if still_live {
                hits.push((l.target, u.champion, l.why));
            }
        }
        for (id, champ, why) in hits {
            self.strike(sim, me, attack, id, champ, why);
        }
    }
}

impl StablePassive for Prophet {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        self.player = player;
        let team = sim.get_entity(me).map_or(0, |e| e.team());
        let tick = sim.tick();
        let sid = self.ensure_sim_tag(sim, me);
        if let Some(d) = DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&(sid, me)) {
            self.tentacles = d.prophet.tentacles;
            self.spirits = d.prophet.spirits;
            self.b = d.prophet.b;
            self.n_strike = d.prophet.n_strike;
            self.n_vessel = d.prophet.n_vessel;
            self.n_grown = d.prophet.n_grown;
            self.n_wall = d.prophet.n_wall;
        }
        // Clean up stale pre-death lashes, dedup marks, and expired spirits (never fire phantom respawn Vessels).
        self.lashes.clear();
        self.marked.clear();
        self.own_strikes.clear();
        let spirit_buff = il("e_spirit");
        self.spirits.retain(|s| {
            if s.until > tick && sim.get_entity(s.target).is_some_and(|e| e.is_alive()) {
                true
            } else {
                sim.entity_remove_buff(s.target, &spirit_buff);
                false
            }
        });
        self.tentacles.retain(|t| {
            t.until > tick && t.unit.is_none_or(|uid| sim.get_entity(uid).is_some_and(|e| e.is_alive()))
        });
        wlog(format!("{} SPAWN: the add-on's Illaoi (player {player}, team {team}), {:?}", head(sim, me), self.p));
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, me: usize) {
        if self.tentacles.is_empty() && self.spirits.is_empty() && self.lashes.is_empty() {
            return;
        }
        let sid = self.ensure_sim_tag(sim, me);
        let (team, attack) = sim.get_entity(me).map_or((0, 0), |e| (e.team(), e.stat().attack));
        let handoff = DeadProphet { player: self.player, team, attack, prophet: self.clone() };
        self.tentacles.clear();
        self.spirits.clear();
        self.lashes.clear();
        self.marked.clear();
        let mut dead = DEAD.lock().unwrap_or_else(|e| e.into_inner());
        if dead.len() > MAP_CAP {
            let floor = sid.saturating_sub(MAP_CAP as u64);
            dead.retain(|&(s, _), _| s >= floor);
        }
        dead.insert((sid, me), handoff);
        drop(dead);
        let _ = sim.queue_effect(
            &format!("{ID}:pulse"),
            AttackTypeV1::Skill,
            me,
            &InputTargetV1::pos(sid, 0),
            1,
        );
    }

    /// 她打中敌人：Q（并进被动）好了就让够得着的触手抽他一下（不响应触手自发伤害、不打防御塔/水晶）；
    /// 灵魂分担伤害（带着灵魂的英雄每一下多算 e_echo%）。
    fn on_attack(&mut self, sim: &mut StableSim<'_>, _: usize, me: usize, target: usize, damage: &mut usize) {
        if self.b.flock.get(me).is_some() {
            // a tentacle's body named as the attacker (its own swing reaches nowhere, so this would be the engine's word)
            self.hooked(sim, "on_attack", me, me, target, Some(*damage));
            return;
        }
        if *damage == 0 {
            return;
        }
        let tick = sim.tick();
        if self.own_strike_tick != tick {
            self.own_strikes.clear();
        }
        let from_tentacle = self.own_strikes.iter().position(|&id| id == target).map(|idx| {
            self.own_strikes.remove(idx);
        }).is_some();
        let enemy = sim.get_entity(me).map(|e| e.team()) != sim.get_entity(target).map(|e| e.team());
        if !from_tentacle && enemy && tick >= self.q_next {
            if let Some(tp) = sim
                .get_entity(target)
                .filter(|e| {
                    e.is_alive()
                        && e.is_targetable()
                        && !e.is_tower()
                        && e.kind() != Some(EntityKindV1::Nexus)
                })
                .map(|e| fpos(e.pos()))
            {
                let reach = self.p.t_r as f64 * 1.5;
                if let Some(t) = self
                    .tentacles
                    .iter()
                    .filter(|t| dist(t.pos, tp) <= reach)
                    .min_by(|a, b| dist(a.pos, tp).total_cmp(&dist(b.pos, tp)))
                {
                    self.q_next = tick + self.p.q_cd;
                    self.lashes.push(Lash {
                        due: tick + 1,
                        target,
                        why: "tentacle smash",
                        tentacle_unit: t.unit,
                        origin: t.pos,
                    });
                    self.n_q += 1;
                }
            }
        }
        if !has_buff(sim, target, &il("e_spirit")) {
            return;
        }
        let extra = *damage * self.p.e_echo / 100;
        *damage += extra;
        self.echoed(sim, me, target);
        self.n_echo += 1;
        if self.n_echo <= 10 || self.n_echo % 100 == 0 {
            wlog(format!("{} ECHO #{}: #{target} +{extra}", head(sim, me), self.n_echo));
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, player: usize, me: usize) {
        let Some(e) = sim.get_entity(me) else { return };
        let (team, attack, pos, alive, level) = (e.team(), e.stat().attack, fpos(e.pos()), e.is_alive(), e.level());
        let tick = sim.tick();
        self.bodies_tick(sim, me, player, team, pos);
        let us = units(sim, team);
        if alive {
            self.timer(sim, me, &us, pos, level as usize);
        }
        self.signals(sim, me, &us, pos);
        self.spirits(sim, me, &us, pos);
        self.lessons(sim, me, &us);
        self.pictures(sim, me);
        let fast = has_buff(sim, me, &il("r_on"));
        // her tentacles stand and strike after her death (League's)
        self.fire(sim, me, &us, attack, fast);
        if tick >= self.next_report {
            self.next_report = tick + 1800;
            if tick > 0 {
                wlog(format!("{} WATCH: tentacles grown {} ({} on walls, {} standing), strikes {} (Q {}), lessons {}, echoes {}, vessels {}",
                             head(sim, me), self.n_grown, self.n_wall, self.tentacles.len(), self.n_strike, self.n_q,
                             self.n_marked, self.n_echo, self.n_vessel));
            }
        }
    }
}

struct Noop;
impl StableEffectType for Noop {
    fn apply(&self, _: &mut StableSim<'_>, _: u64, _: usize, _: InputTargetV1) {}
}

// ===================== 注册 =====================

/// Everything this add-on registers, into `module`: its own DLL's (`init`) or league_addons' (all add-ons in one).
pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (Illaoi: tentacles on the walls, the spirit's echo and leash, tentacles after the marked) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    wlog(format!(
        "TENTACLES: her tentacles have bodies of their own ('{TENTACLE_BODY}', spawn_unit: move speed 1, an attack that reaches \
         nowhere, {TENTACLE_HP_PCT}% of her health, banished while they rise) - {}; the add-on lashes as before, a destroyed body \
         takes its tentacle. Test knobs ({}): {}",
        if KNOBS.off { "OFF by the test knobs: the tentacles are pictures as before" } else { "ON" },
        LOG_PATH.with_extension("cfg").display(), KNOBS.shown()
    ));
    module.add_native_passive(format!("{ID}:prophet"), Prophet::default());
    module.add_native_effect(format!("{ID}:noop"), Noop);
    module.add_native_effect(format!("{ID}:tentacle"), TentacleFx);
    module.add_native_effect(format!("{ID}:pulse"), PulseFx);
    host.log(LogLevel::Info, "league_illaoi loaded (tentacles on the walls, Test of Spirit's echo and leash).");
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
#[path = "../../league_shaco_backstab/src/summon_mock.rs"]
mod mock;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_from_the_kit() {
        let p = parse_params(r#"{"e_echo":15,"e_leash":150000,"e_pull":40000,"e_t":300,"e_vt":240,"p_cd_1":1200,"p_cd_18":600,"p_heal":6,"p_heal_r":6,"p_reach":60000,"q_cd":480,"r_per":60,"r_r":45000,"t_dmg":10,"t_first":40,"t_life":360,"t_long":3600,"t_most":4,"t_per":90,"t_place":15000,"t_r":30000,"t_ratio":35,"w_gap":6,"w_mark_t":240}"#);
        assert_eq!(p, Params::default());
    }

    #[test]
    fn the_numbers_match_the_kit() {
        let src = include_str!("../../../tools/kit/build_illaoi.py");
        let p = Params::default();
        for (k, v) in [("p_cd_1", p.p_cd_1), ("p_cd_18", p.p_cd_18), ("t_long", p.t_long), ("t_most", p.t_most),
                       ("q_cd", p.q_cd), ("e_pull", p.e_pull as usize)] {
            assert!(src.contains(&format!("\"{k}\": {v}")), "{k} differs from the kit");
        }
    }

    #[test]
    fn the_wall_edge_nearest_her() {
        let w = Walls::from_rows(&["....", "..#.", "....", "...."]);
        // she stands in cell (0, 1): the nearest edge is cell (1, 1) left of the wall, pushed toward it
        let her = (0.5 * CELL, 1.5 * CELL);
        let e = w.edge_near(her, 2.0 * CELL).unwrap();
        assert!((e.0 - 1.85 * CELL).abs() < 1.0 && (e.1 - 1.5 * CELL).abs() < 1.0, "{e:?}");
        // no wall within reach: none
        let open = Walls::from_rows(&["......", "......", "......"]);
        assert_eq!(open.edge_near(her, 3.0 * CELL), None);
        // a wall too far
        assert_eq!(w.edge_near((0.5 * CELL, 3.5 * CELL), 0.5 * CELL), None);
    }

    #[test]
    fn the_map_is_the_one_nobody_stands_in_walls() {
        // units in the 5v5 map's corners stand in the single lane map's rock (its rows 0-5 start with walls)
        let w = pick(&[(16000.0, 16000.0), (944000.0, 944000.0), (480000.0, 160000.0)]);
        assert_eq!(w, builtin(GameModeKindV1::Moba));
        assert_eq!(builtin(GameModeKindV1::Moba).count(), 90);
    }

    /// 世界坐标的一个矩形：(左上, 右下)。
    type Rect = ((f64, f64), (f64, f64));

    /// 峡谷那样的墙格子（355 x 356 格，每格 60000/11，从 x = 30000/11 起，作者墙体文件的格子）：中心落在 `rects`
    /// （世界坐标的 (左上, 右下)）里的格子是墙。
    fn rift_walls(rects: &[Rect]) -> terrain::Walls {
        let (cell, origin) = (60_000.0 / 11.0, (30_000.0 / 11.0, 0.0));
        let rows: Vec<String> = (0..356)
            .map(|cy| {
                (0..355)
                    .map(|cx| {
                        let c = (origin.0 + (cx as f64 + 0.5) * cell, origin.1 + (cy as f64 + 0.5) * cell);
                        let wall = rects.iter().any(|&(a, b)| c.0 >= a.0 && c.0 <= b.0 && c.1 >= a.1 && c.1 <= b.1);
                        if wall { '#' } else { '.' }
                    })
                    .collect()
            })
            .collect();
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        terrain::Walls::from_rows(&rows, cell, origin, (terrain::RIFT_EXTENT, terrain::RIFT_EXTENT))
    }

    #[test]
    fn on_the_rift_tentacles_grow_on_the_rifts_walls_edges() {
        // a wall in the Rift's far half, its west face 20000 east of her
        let w = Walls::rift(Some(&rift_walls(&[((1_300_000.0, 1_100_000.0), (1_330_000.0, 1_200_000.0))])));
        let her = (1_280_000.0, 1_150_000.0);
        let e = w.edge_near(her, 60_000.0).expect("an edge of the Rift's wall");
        assert!(!w.is_wall(e.0, e.1) && w.is_wall(e.0 + 0.2 * w.cell, e.1), "against the wall's face: {e:?}");
        assert!((e.0 - 1_300_000.0).abs() < w.cell && (e.1 - her.1).abs() < w.cell, "{e:?}");
        // the edge search looks only within reach: nothing found 60000 off
        assert_eq!(w.edge_near((1_200_000.0, 1_150_000.0), 60_000.0), None);
        // past 960000 it is the map on the Rift (the game's own grid called it all rock), and a wall of the game's own
        // 5v5 map is none on it
        assert!(!w.is_wall(1_000_000.0, 1_000_000.0) && builtin(GameModeKindV1::Moba).is_wall(1_000_000.0, 1_000_000.0));
        let native = (15.5 * CELL, 3.5 * CELL);
        assert!(builtin(GameModeKindV1::Moba).is_wall(native.0, native.1) && !w.is_wall(native.0, native.1));
        assert!(builtin(GameModeKindV1::Moba).edge_near((native.0 - 40_000.0, native.1), 60_000.0).is_some());
        assert_eq!(w.edge_near((native.0 - 40_000.0, native.1), 60_000.0), None);
    }

    /// `p` 离最近一格墙多远（格子的边）。
    fn rock_gap(w: &Walls, p: (f64, f64)) -> f64 {
        let (cx, cy) = (((p.0 - w.origin.0) / w.cell).floor() as i64, ((p.1 - w.origin.1) / w.cell).floor() as i64);
        let mut best = f64::INFINITY;
        for y in cy - 3..=cy + 3 {
            for x in cx - 3..=cx + 3 {
                if !w.wall_at(x, y) {
                    continue;
                }
                let (x0, y0) = (w.origin.0 + x as f64 * w.cell, w.origin.1 + y as f64 * w.cell);
                let dx = (x0 - p.0).max(0.0).max(p.0 - x0 - w.cell);
                let dy = (y0 - p.1).max(0.0).max(p.1 - y0 - w.cell);
                best = best.min(dx.hypot(dy));
            }
        }
        best
    }

    /// 触手贴真墙，不贴墙往外长一格的那层（英雄站不住的地方）：以前长在离真墙一格多的空地上。
    #[test]
    fn on_the_rift_a_tentacle_stands_against_rock_not_on_the_ground_round_it() {
        let rock = rift_walls(&[((1_300_000.0, 1_100_000.0), (1_330_000.0, 1_200_000.0))]);
        let (new, old) = (Walls::rift(Some(&rock)), Walls::rift(Some(&rock.padded())));
        let her = (1_280_000.0, 1_150_000.0);
        let e = new.edge_near(her, 60_000.0).expect("the rock's edge");
        assert!(rock_gap(&new, e) < 0.2 * new.cell && new.is_wall(e.0 + 0.2 * new.cell, e.1), "against the rock: {e:?}");
        let was = old.edge_near(her, 60_000.0).expect("the old grid's edge");
        assert!(rock_gap(&new, was) > 1.1 * new.cell, "the old tentacle stood a cell off the rock: {was:?}");
        assert!(!new.is_wall(was.0 + 0.9 * new.cell, was.1), "open ground between it and the rock");
    }

    /// 峡谷真的墙：开发者用 `LEAGUE_RIFT_WALLS` 指着作者的墙体文件时才跑（CI 没有文件，跳过）。每个墙边都挨着真墙（墙边格子
    /// 里，最多半格：两边都是墙的格子长在格子中间）；以前那层的墙边都离真墙一格多（2026-11-28 19:32 那份日志里 18 条长在墙边
    /// 的触手离真墙 7527 到 8930）。
    #[test]
    fn on_the_rifts_real_walls_tentacles_stand_on_their_edges() {
        let Some(path) = std::env::var_os(terrain::RIFT_WALLS_ENV) else { return };
        let rock = terrain::load_rift_walls(&[path.into()]).unwrap();
        let (w, old) = (Walls::rift(Some(&rock)), Walls::rift(Some(&rock.padded())));
        let (mut spots, mut edges) = (0, 0);
        let mut y = 20_000.0;
        while y < terrain::RIFT_EXTENT {
            let mut x = 20_000.0;
            while x < terrain::RIFT_EXTENT {
                if !w.is_wall(x, y) {
                    spots += 1;
                    if let Some(e) = w.edge_near((x, y), 60_000.0) {
                        assert!(!w.is_wall(e.0, e.1) && dist(e, (x, y)) <= 60_000.0, "({x},{y}) -> {e:?}");
                        assert!(rock_gap(&w, e) <= 0.5 * w.cell + 1.0, "({x},{y}) -> {e:?} off the rock");
                        edges += 1;
                    }
                    if let Some(e) = old.edge_near((x, y), 60_000.0) {
                        assert!(rock_gap(&w, e) > 1.1 * w.cell, "({x},{y}) -> the old {e:?}");
                    }
                }
                x += 40_000.0;
            }
            y += 40_000.0;
        }
        assert!(spots > 300 && edges > spots / 2, "{edges} edges from {spots} spots");
        // 日志里的触手（m=824 的预模拟）：离真墙一格多
        for p in [(108_982.0, 1_260_000.0), (76_255.0, 1_705_091.0), (52_364.0, 1_840_255.0), (102_436.0, 1_030_909.0)] {
            assert!(rock_gap(&w, p) > 1.1 * w.cell, "{p:?}");
        }
    }

    #[test]
    fn on_the_rift_without_its_walls_file_tentacles_grow_beside_her() {
        let open = Walls::rift(None);
        for at in [(1_280_000.0, 1_150_000.0), (100_000.0, 100_000.0), (1_900_000.0, 1_900_000.0)] {
            assert_eq!(open.edge_near(at, 60_000.0), None, "{at:?}");
        }
        assert!(!open.is_wall(1_500_000.0, 1_500_000.0) && open.is_wall(terrain::RIFT_EXTENT + 1.0, 10.0) && open.is_wall(-1.0, 10.0));
    }

    #[test]
    fn the_rift_takes_its_own_walls_and_the_games_map_its_pick() {
        static TEST_RIFT: LazyLock<Walls> = LazyLock::new(|| Walls::rift(None));
        let corners = [(16000.0, 16000.0), (944000.0, 944000.0), (480000.0, 160000.0)];
        let w = walls_for(Map::Rift, || &*TEST_RIFT, &corners);
        assert!(matches!(w, Cow::Borrowed(_)) && std::ptr::eq(&*w, &*TEST_RIFT));
        assert_eq!(*walls_for(Map::Native, || panic!("the Rift's walls read on the game's own map"), &corners),
                   builtin(GameModeKindV1::Moba));
    }

    #[test]
    fn tentacles_strike_spirits_and_vessels_only_but_champions_too_in_her_ult() {
        // 「照联盟：W、灵魂、躯壳才抽」: a minion and a plain champion in reach are left alone
        let me = (0.0, 0.0);
        let foes = [
            Foe { id: 1, pos: (5000.0, 0.0), champion: false, marked: false },
            Foe { id: 2, pos: (20000.0, 0.0), champion: true, marked: false },
            Foe { id: 3, pos: (29000.0, 0.0), champion: true, marked: true },
            Foe { id: 4, pos: (90000.0, 0.0), champion: true, marked: true },
        ];
        assert_eq!(choose(&foes, me, 30000.0, false).map(|f| f.id), Some(3));
        assert_eq!(choose(&foes[..2], me, 30000.0, false), None);
        // Leap of Faith: the champion in reach
        assert_eq!(choose(&foes[..2], me, 30000.0, true).map(|f| f.id), Some(2));
        assert_eq!(choose(&foes[3..], me, 30000.0, true), None);
    }

    #[test]
    fn grows_on_its_timer_faster_with_her_level() {
        let p = Params::default();
        assert_eq!(grow_cd(1, &p), 1200);
        assert_eq!(grow_cd(18, &p), 600);
        assert_eq!(grow_cd(30, &p), 600);
        let mid = grow_cd(9, &p);
        assert!(mid < 1200 && mid > 600, "{mid}");
    }

    #[test]
    fn beside_her_left_and_right_of_the_enemy() {
        let a = beside((0.0, 0.0), Some((30000.0, 0.0)), 15000.0, 1.0);
        let b = beside((0.0, 0.0), Some((30000.0, 0.0)), 15000.0, -1.0);
        assert!((a.0).abs() < 1e-6 && (a.1 - 15000.0).abs() < 1e-6, "{a:?}");
        assert!((b.0).abs() < 1e-6 && (b.1 + 15000.0).abs() < 1e-6, "{b:?}");
        assert_eq!(strike_damage(10, 35, 100), 45);
    }

    #[test]
    fn a_tentacle_lives_a_minute_in_whole_sways() {
        let end = life_end(100, 3600);
        assert!(end >= 100 + 3600 && end < 100 + 3600 + SWAY_T, "{end}");
        assert_eq!((end - 100 - RISE_T) % SWAY_T, 0);
    }

    #[test]
    fn every_league_champion_has_its_own_spirit() {
        // 「灵魂能雕刻出每个英雄的形状吗」「只要做英雄联盟的」
        assert_eq!(soul_look("league_kaisa", false), "league_illaoi_soul_league_kaisa");
        assert_eq!(soul_look("league_kaisa", true), "league_illaoi_soul_league_kaisa_l");
        assert_eq!(soul_look("fighter", true), "league_illaoi_e_soul");
        let copy = include_str!("../override/league_illaoi.data_champion");
        for id in souls::SOULS {
            for side in ["", "_l"] {
                assert!(copy.contains(&format!("\"league_illaoi_soul_{id}{side}\"")), "{id}{side}: no view in the copy");
            }
        }
        assert!(souls::SOULS.windows(2).all(|w| w[0] < w[1]), "souls.rs must stay sorted");
        assert!(souls::SOULS.len() >= 150);
    }

    #[test]
    fn the_ghost_faces_the_way_its_body_walks() {
        // 「相反问题解决了啊」: no facing in the engine's interface - the way he walks, else as before
        assert!(faces_left(false, -1000.0));
        assert!(!faces_left(true, 1000.0));
        assert!(faces_left(true, 100.0) && !faces_left(false, -100.0));
    }

    #[test]
    fn the_spirit_stands_toward_her_tethered_to_its_body() {
        // 「拉灵魂没有特效 完全看不出」: pulled 25000 out toward her, not drawn over the body
        let s = spirit_spot((100000.0, 0.0), (0.0, 0.0), 25000.0);
        assert!((s.0 - 75000.0).abs() < 1e-6 && s.1.abs() < 1e-6, "{s:?}");
        // she stands closer than that: half way
        let s = spirit_spot((10000.0, 0.0), (0.0, 0.0), 25000.0);
        assert!((s.0 - 5000.0).abs() < 1e-6, "{s:?}");
        // the line: one link every LINK_STEP, pointing from the spirit to the body
        let l = tether_links((0.0, 0.0), (30000.0, 0.0), LINK_STEP);
        assert_eq!(l.len(), 3);
        assert!((l[0].0 .0 - 5000.0).abs() < 1e-6 && (l[2].0 .0 - 25000.0).abs() < 1e-6);
        assert_eq!(l[1].1, (1.0, 0.0));
        assert!(tether_links((0.0, 0.0), (1000.0, 0.0), LINK_STEP).is_empty());
    }

    // ---- 0.3.0: the tentacles' bodies ----

    #[test]
    fn the_bodies_are_built_from_her_numbers() {
        let hers = StatV1 { attack: 120, magic_power: 0, hp: 1500, defence: 50, magic_resistance: 40, move_speed: 1000, hp_regen: 4,
                            stack: 0, crit_chance: 0 };
        let b = tentacle_spec(&hers, 2500, 3_618);
        assert_eq!((b.name.as_str(), b.life), (TENTACLE_BODY, 3_618));
        assert_eq!(b.stat, StatV1 { attack: 0, magic_power: 0, hp: 500, defence: 0, magic_resistance: 0, move_speed: 1, hp_regen: 0,
                                    stack: 0, crit_chance: 0 });
        assert_eq!((b.attack.attack, b.attack.attack_ratio, b.attack.range), (0, 0, TENTACLE_REACH));
        assert_eq!(tentacle_spec(&StatV1::default(), 0, 1).stat.hp, 1);
        assert!(summon::handoff(T_UID, usize::MAX).len() <= BUFF_NAME_CAP);
    }

    use super::mock::{champion, MPlayer, World};

    const GAREN: usize = 1;

    fn log_file() -> std::path::PathBuf {
        static SET: std::sync::Once = std::sync::Once::new();
        let path = std::env::temp_dir().join(format!("league_illaoi_test_{}.log", std::process::id()));
        SET.call_once(|| {
            std::env::set_var("LEAGUE_ILLAOI_LOG", &path);
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::remove_file(path.with_extension("cfg"));
        });
        path
    }

    /// Illaoi #0 (team 0, 2500 health) at (300000, 300000); Garen #1 20000 east of her; two more far off.
    fn world() -> (World, Prophet) {
        log_file();
        let mut w = World::default();
        let mut illaoi = champion("league_illaoi", 0, 300_000.0, 300_000.0);
        (illaoi.hp, illaoi.max) = (2500, 2500);
        let mut garen = champion("league_garen", 1, 320_000.0, 300_000.0);
        (garen.hp, garen.max) = (50_000, 50_000);
        w.units = vec![illaoi, garen, champion("league_darius", 1, 600_000.0, 600_000.0), champion("league_ahri", 0, 100_000.0, 100_000.0)];
        w.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }, MPlayer { team: 1, champion: GAREN, ..Default::default() }];
        let mut me = Prophet::default();
        me.configure("{}");
        me.next_grow = usize::MAX;
        w.sim(|sim| me.on_spawn(sim, 0, 0));
        (w, me)
    }

    fn tick(w: &mut World, me: &mut Prophet) {
        for (name, caster, input) in w.due() {
            w.sim(|sim| match name.as_str() {
                "league_illaoi:tentacle" => TentacleFx.apply(sim, 0, caster, input),
                "league_illaoi:noop" => {}
                other => panic!("an effect nobody registered: {other}"),
            });
        }
        w.sim(|sim| me.on_update(sim, 0, 0, 0));
        w.step();
    }

    fn run(w: &mut World, me: &mut Prophet, n: usize) {
        for _ in 0..n {
            tick(w, me);
        }
    }

    fn grow(w: &mut World, me: &mut Prophet, at: (f64, f64)) {
        w.sim(|sim| {
            let us = units(sim, 0);
            me.grow(sim, 0, &us, at, at, "a test");
        });
    }

    fn bodies(w: &World) -> Vec<usize> {
        w.spawns.iter().filter(|s| s.name == TENTACLE_BODY).filter_map(|s| s.gave).collect()
    }

    #[test]
    fn a_tentacle_gets_a_body_that_rises_unseen_and_lashes_from_where_it_stands() {
        let (mut w, mut me) = world();
        grow(&mut w, &mut me, (310_000.0, 300_000.0));
        let spot = me.tentacles[0].pos;
        run(&mut w, &mut me, 3);
        let ids = bodies(&w);
        assert_eq!(ids.len(), 1);
        let s = &w.spawns[0];
        assert_eq!((s.at, s.stat.move_speed), ((spot.0.round() as u64, spot.1.round() as u64), 1));
        assert_eq!(s.life as usize, life_end(1000, me.p.t_long) - 1000 + SINK_T);
        assert!(w.banishes.iter().any(|b| b.2 == ids[0] && b.3 == RISE_T - 1), "not hidden while it rises");
        assert_eq!(w.viewed(&il("tentacle_rise")), 1, "the rise is the picture");
        assert_eq!(me.tentacles[0].unit, Some(ids[0]));
        // no sway pictures: the body sways
        run(&mut w, &mut me, 200);
        assert_eq!(w.viewed(&il("tentacle_sway")), 0);
        // Harsh Lesson on Garen: it lashes him (her physical damage)
        w.units[GAREN].buffs.push((BuffV1::timed(&il("w_mark"), 120), 120));
        run(&mut w, &mut me, 5);
        assert!(w.dealt(0, DamageTypeV1::Ad).iter().any(|d| d.0 == GAREN));
        assert!(w.damage.iter().filter(|d| d.1 == ids[0]).all(|d| d.3 == 0), "the body swung for real");
        // destroyed: the tentacle is gone
        w.hurt(ids[0], 1_000_000);
        run(&mut w, &mut me, 3);
        assert!(me.tentacles.is_empty());
    }

    #[test]
    fn a_tentacle_pushed_out_puts_its_body_away() {
        let (mut w, mut me) = world();
        for k in 0..me.p.t_most {
            grow(&mut w, &mut me, (310_000.0 + 20_000.0 * k as f64, 300_000.0));
            run(&mut w, &mut me, 3);
        }
        let first = bodies(&w)[0];
        let banished = w.banishes.len();
        grow(&mut w, &mut me, (250_000.0, 300_000.0));
        assert_eq!(w.banishes.len(), banished + 1);
        let b = w.banishes.last().unwrap();
        assert!(b.2 == first && b.3 > 1000, "{:?}", b);
        assert_eq!(w.viewed(&il("tentacle_sink")), 1, "the sink picture where it stood");
    }

    #[test]
    fn no_body_from_the_host_keeps_the_pictures() {
        for case in 0..3 {
            let (mut w, mut me) = world();
            match case {
                0 => w.has_spawn = false,
                1 => w.spawn_ok = false,
                _ => w.spawn_never = true,
            }
            grow(&mut w, &mut me, (310_000.0, 300_000.0));
            run(&mut w, &mut me, 200);
            assert!(me.tentacles[0].unit.is_none(), "case {case}");
            assert!(w.viewed(&il("tentacle_sway")) > 0, "case {case}: no sway picture");
        }
    }

    #[test]
    fn rapid_r_w_casts_all_slam_without_phantom_delayed_lash() {
        let (mut w, mut me) = world();
        grow(&mut w, &mut me, (310_000.0, 300_000.0));
        run(&mut w, &mut me, 3);
        // W #1 at t=0
        w.units[GAREN].buffs.push((BuffV1::timed(&il("w_mark"), 240), 240));
        run(&mut w, &mut me, 3);
        assert!(!w.has(GAREN, &il("w_mark")), "w_mark should be consumed immediately");
        let after_w1 = w.dealt(0, DamageTypeV1::Ad).len();
        assert_eq!(after_w1, 1);
        // W #2 100 ticks later during R (well inside old 240-tick lock!)
        run(&mut w, &mut me, 97);
        w.units[GAREN].buffs.push((BuffV1::timed(&il("w_mark"), 240), 240));
        run(&mut w, &mut me, 3);
        let after_w2 = w.dealt(0, DamageTypeV1::Ad).len();
        assert_eq!(after_w2, 2, "second W during R must slam immediately");
        // No phantom lash 241 ticks later
        run(&mut w, &mut me, 260);
        assert_eq!(w.dealt(0, DamageTypeV1::Ad).len(), 2, "no phantom delayed lash");
    }

    #[test]
    fn tentacle_strike_does_not_recurse_q_and_towers_never_trigger_q() {
        let (mut w, mut me) = world();
        grow(&mut w, &mut me, (310_000.0, 300_000.0));
        run(&mut w, &mut me, 3);
        // Self strike must NOT trigger Q lash
        w.sim(|sim| me.strike(sim, 0, 100, GAREN, true, "lesson"));
        let mut dmg = 45;
        w.sim(|sim| me.on_attack(sim, 0, 0, GAREN, &mut dmg));
        assert_eq!(me.n_q, 0, "tentacle's own strike must not trigger Q");
        // Tower attack must NOT trigger Q lash
        let mut tower = champion("tower", 1, 315_000.0, 300_000.0);
        tower.kind = EntityKindV1::Tower;
        let tid = w.units.len();
        w.units.push(tower);
        let mut tdmg = 80;
        w.sim(|sim| me.on_attack(sim, 0, 0, tid, &mut tdmg));
        assert_eq!(me.n_q, 0, "attacking a tower must not waste Q cd");
    }

    #[test]
    fn ult_tentacles_exceed_passive_cap_and_last_8s() {
        let (mut w, mut me) = world();
        for k in 0..me.p.t_most {
            grow(&mut w, &mut me, (310_000.0 + 10_000.0 * k as f64, 300_000.0));
            run(&mut w, &mut me, 2);
        }
        assert_eq!(me.tentacles.len(), me.p.t_most);
        w.units[0].buffs.push((BuffV1::timed(&il("r_new"), 2), 2));
        run(&mut w, &mut me, 2);
        assert_eq!(me.tentacles.len(), me.p.t_most + 1, "R tentacle must not evict passive tentacles");
        let ult_t = me.tentacles.last().unwrap();
        assert!(ult_t.from_ult);
        assert!(ult_t.until < w.tick + ULT_TENTACLE_LIFE + SWAY_T + 10);
    }

    #[test]
    fn respawn_drops_expired_spirits_without_phantom_vessel() {
        let (mut w, mut me) = world();
        w.units[GAREN].buffs.push((BuffV1::timed(&il("e_spirit"), 300), 300));
        run(&mut w, &mut me, 2);
        assert_eq!(me.spirits.len(), 1);
        // Simulate death + 400 ticks passing without on_update, then respawn
        w.tick += 400;
        w.sim(|sim| me.on_spawn(sim, 0, 0));
        assert!(me.spirits.is_empty());
        assert_eq!(me.n_vessel, 0, "respawn must not create a phantom Vessel across the map");
        assert!(!w.has(GAREN, &il("e_vessel")));
    }

    #[test]
    fn the_log_tells_the_bodies_lives() {
        let (mut w, mut me) = world();
        grow(&mut w, &mut me, (310_000.0, 300_000.0));
        run(&mut w, &mut me, 70);
        let ids = bodies(&w);
        w.players[1].gold += 4;
        w.hurt(ids[0], 1_000_000);
        run(&mut w, &mut me, 10);
        let text = std::fs::read_to_string(log_file()).expect("the log");
        let mine: Vec<&str> = text.lines().filter(|l| l.contains(" TENTACLE")).collect();
        let has = |what: &str| mine.iter().any(|l| l.contains(what));
        for what in [
            "TENTACLE SPAWN #", "banished while it rises: yes: 'league_illaoi_tentacle_body' for ", "attack 0 ap 30 hp 500 def 0 mr 0 speed 1",
            "TENTACLE #1 LOOK #", "#4 reads back as name 'league_illaoi_tentacle_body'", "; in a wall cell: ",
            "OVER #", "KILLED after ", "p1 gold +4", "the tentacle is gone: it lashes no more",
        ] {
            assert!(has(what), "missing {what:?} in the log:\n{}", mine.join("\n"));
        }
    }
}
