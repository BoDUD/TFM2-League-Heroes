//! 斯卡纳附加包（用户 2026-10-26：「和英雄联盟不一样的地方要做附加包」）：数据做不到、和英雄联盟不一样的地方，这里照英雄联盟做。
//!
//! `mod.override_info` 把主包的斯卡纳换成 `override/` 里的副本（tools/kit/build_skarner.py --native：技能、时机一字不改，只有
//! 下面几处换成本包的原生效果），`passive` 换成本包的 `league_skarner:sovereign`：
//!
//! - **战栗按每个英雄叠层**（原生效果 `league_skarner:quake`，普攻、巨石、毒刺打中英雄时）：主包读不到目标身上有几层，层数记在
//!   斯卡纳自己身上（换了目标也接着数）。本包在被打中的英雄身上叠这个斯卡纳的 `league_skarner_qk_<他>`（`P_T` 拍，最多
//!   `P_N` 层，每次刷新），满 `P_N` 层就开始战栗：`P_T` 拍里每 `P_P` 拍受到它最大生命 `P_PCT`% 的**魔法伤害**（主包：真实伤害），
//!   战栗的时候不再叠层。毒刺贯体打中的英雄（`league_skarner:impale`）直接战栗。
//! - **以绪塔尔冲击撞墙才晕**（原生效果 `league_skarner:impact`，冲锋撞上英雄时）：沿他冲的方向查墙（卡蜜尔附加包的墙格、5v5
//!   地图的四边）：拖 `E_KB_SPEED` x `E_KB_T` 的路上碰到墙就拖到墙边，到的那一刻（被动看它身上的 `league_skarner_ed_<他>` 到期）
//!   受到 `E_WALL_DMG` + `E_RATIO`% 攻击力 + 它最大生命 `E_WALL_HP`% 的物理伤害并眩晕 `E_STUN` 拍；没碰到墙就照常拖走、不晕
//!   （英雄联盟）。主包：每次拖完都砸一下、晕一下。冲锋时他穿过地形（两边一样：`league_skarner_e_ghost`，ignore_wall）。
//!   峡谷地图（Rin 的召唤师峡谷 α，`game_places::terrain`）上查峡谷的墙格（没有墙体文件时只有地图四边外算墙）。
//! - **毒刺贯体只压前 `R_N` 个英雄，并拖在身后**（原生效果 `league_skarner:impale`，尾巴打中英雄时）：一次施法数到第 `R_N`
//!   个为止（他身上的 `league_skarner_rc_<他>`），每个受到 `R_DMG` + `R_RATIO`% 攻击力的**魔法伤害**、压制 `R_SUP` 拍并立刻战栗；
//!   压制期间被动每拍把它们放在他身边、保持被打中时的方向，离他最多 `R_GAP`（他走到哪拖到哪）。主包：线上所有英雄都中，物理
//!   伤害，每 3 拍往他身上拽一下。被拽时每拍最多走 `R_PULL`：远的先被拽到他身边（不是一下瞬移）。
//! - **拖到英雄造的墙上也晕**（2026-11-12，用户：「要做」「放进同一个pr」）：地图墙格里没有英雄造的墙（嘉文的岩墙环、冰鸟的
//!   冰墙、巨魔的冰柱、奥恩的熔岩柱、塔莉垭的墙幔，那些附加包把碰墙的单位放回原处），所以拖着走的英雄挂 `league_skarner_ec_<他>`，
//!   被动每拍看它走了多远：走起来以后一拍走不到 `STALL` 成（或者 `STALL_T` 拍都没走起来）就是半路撞上了墙，当场砸、晕
//!   （同撞地图的墙）。被别人定身、眩晕时不算，免疫控制的不砸。英雄联盟里英雄造的墙也是地形，拖到上面一样晕。
//!
//! 0.2.0（2026-11-20，用户：「按照你的建议改吧」）：主包照英雄联盟改了两处，副本跟着主包一起变，本包只加了日志：
//! W 震地壁垒成了自己的技能（自己的冷却，从普攻那一下命中里放，不再跟着 E 拖人结束出），副本放 W 时调
//! `league_skarner:bastion` 记一行 `BASTION`；举着巨石时 Q 的目标在普攻够不着的地方就马上扔，副本在这一支调
//! `league_skarner:upheaval` 记一行 `UPHEAVAL`。另外查了毒刺贯体的压制吃不吃韧性：英雄联盟的压制不吃。本包用 `apply_cc` 上的眩晕，读 0.7.2 的
//! exe（宿主的 apply_cc 0x3493a60 -> 0x348fea0 -> 实体加控制 0x148df30 -> 眩晕 0x148e480）一路没有乘 (100 - 韧性)%，
//! 也不看免疫控制（所以下面自己看）；数据里的 Stun（StunEffect 的 apply 0x171b660）才在调用前乘。和 2026-11-13 量到的
//! 「强制位移不吃韧性」是同一回事，所以本包的压制本来就是满的，不用每拍补。主包的 R 是数据的 Stun，照样被韧性缩短。
//!
//! 数字是主包参数表 P 的同名项（小写）；`make_override.py` 生成副本时核对，不一致就停。计数在目标身上（按斯卡纳的编号起名）
//! 和被动自己身上，不用全局变量，服务端预模拟和你看的那场各算各的。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_skarner.log`，每次启动游戏重写，上一次的留在 .prev.log：
//! `SPAWN`、`QUAKE`（叠层 / 战栗）、`IMPACT`（撞墙 / 没墙）、`WALL`（撞墙眩晕；半路撞上英雄造的墙是 `slammed into a wall the map
//! does not show`）、`IMPALE`（压制 / 超过 R_N 个；0.2.0 起带上加完眩晕读回来的拍数和目标的韧性）、`DRAG`、`BASTION`（W）、
//! `UPHEAVAL`（够不着就扔的擎天），限了条数。

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, Once};

use game_places::skill_scale::sk;
use game_places::terrain::{self, Map, Walls};
use mod_api_stable::*;

#[allow(dead_code)]
#[path = "../../league_camille_wall/src/maps.rs"]
mod maps;

const ID: &str = "league_skarner";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_skarner") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 战栗：满几层、持续 tick、每几拍一下、每下最大生命 %。
pub const P_N: usize = 3;
pub const P_T: usize = 240;
pub const P_P: usize = 60;
pub const P_PCT: usize = 1;
/// 以绪塔尔冲击：拖的速度和 tick、撞墙眩晕、撞墙伤害（固定、攻击力 %、最大生命 %）。速度在大地图版跟着乘 1.3（game_places::skill_scale）。
pub const E_KB_SPEED: usize = 2_500;
pub const E_KB_T: usize = 20;
pub const E_STUN: usize = 40;
pub const E_WALL_DMG: usize = 60;
pub const E_RATIO: usize = 80;
pub const E_WALL_HP: usize = 6;
/// 毒刺贯体：最多压几个、压制 tick、伤害（固定、攻击力 %）。
pub const R_N: usize = 3;
pub const R_SUP: usize = 45;
pub const R_DMG: usize = 60;
pub const R_RATIO: usize = 50;
/// 普攻距离（不随大地图 1.3x 放大，用于判断举石 Q 目标是否在近战普攻射程内）。
pub const ATK_RANGE: usize = 25_000;
/// 同一次攻击的普攻命中与巨石第三击溅射间隔 1 tick，用 3 拍锁防止叠两层战栗。
pub const QK_LOCK_T: usize = 3;
/// 被拖着的英雄离他最远多少（身体挨着身体），每拍最多被拽多远（主包的拽：每 3 拍 2 拍 3000，约每拍 2000；这里每拍
/// 3000，先被拽到他身边，之后跟着他走）。
pub const R_GAP: f64 = 9_000.0;
pub const R_PULL: f64 = 3_000.0;
/// 一次毒刺贯体数人的记号留多久（尾巴飞完整条线还有余）。
pub const R_COUNT_T: usize = 30;

/// 推到墙边时离墙留的距离（身体半径另算）。
pub const WALL_GAP: f64 = 1_000.0;
/// 5v5 地图四边的可走范围（卡蜜尔附加包量的）。
pub const MOBA_BOUNDS: (f64, f64, f64, f64) = (22_500.0, 26_000.0, 937_500.0, 932_000.0);
/// 墙格的边长（世界单位，游戏自己的地图）和查墙的步长。
pub const CELL: f64 = 32_000.0;
pub const STEP: f64 = 1_000.0;

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_SKARNER_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_skarner.log");
        }
    }
    PathBuf::from("league_skarner.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

fn wlog(msg: impl AsRef<str>) {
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

/// Lets go of the log file: each load starts a fresh one (renamed to .prev.log first).
fn close_log() {
    *LOG_FILE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

const LOG_FIRST: usize = 40;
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

// ===================== 规则（单元测试用） =====================

pub type Pt = (f64, f64);

fn n(name: &str) -> String {
    format!("{ID}_{name}")
}

/// 这个斯卡纳在目标身上的战栗层数 / 战栗中 / 撞墙在路上 / 撞墙到达 / 被拖着；他自己身上这次毒刺数到第几个。
fn stacks_name(me: usize) -> String {
    n(&format!("qk_{me}"))
}
fn qk_lock_name(me: usize) -> String {
    n(&format!("ql_{me}"))
}
fn quaking_name(me: usize) -> String {
    n(&format!("qq_{me}"))
}
fn wall_go_name(me: usize) -> String {
    n(&format!("eg_{me}"))
}
fn wall_due_name(me: usize) -> String {
    n(&format!("ed_{me}"))
}
fn wall_dir_prefix(me: usize) -> String {
    n(&format!("ea_{me}_"))
}
fn wall_dir_name(me: usize, deg10: usize) -> String {
    n(&format!("ea_{me}_{deg10}"))
}
fn dragged_name(me: usize) -> String {
    n(&format!("rd_{me}"))
}
fn count_name(me: usize) -> String {
    n(&format!("rc_{me}"))
}
/// 这个斯卡纳正拖着它走（以绪塔尔冲击，最后一步之前）。
fn carry_name(me: usize) -> String {
    n(&format!("ec_{me}"))
}

pub fn encode_dir(dir: Pt) -> usize {
    let deg = dir.1.atan2(dir.0).to_degrees().rem_euclid(360.0);
    (deg * 10.0).round() as usize % 3600
}

pub fn decode_dir(deg10: usize) -> Pt {
    let rad = (deg10 as f64 / 10.0).to_radians();
    (rad.cos(), rad.sin())
}

fn isqrt_u128(v: u128) -> u64 {
    if v == 0 {
        return 0;
    }
    let mut x = (v as f64).sqrt() as u128;
    if x == 0 {
        x = 1;
    }
    while x.saturating_mul(x) > v {
        x -= 1;
    }
    while (x + 1).saturating_mul(x + 1) <= v {
        x += 1;
    }
    x as u64
}

/// 压制拖人 1-tick 强制位移（与引擎 ForceMove 一致，确保客户端画面平滑跟随而非原地定格）。
pub fn drag_push(from: Pt, to: Pt) -> Option<(i64, i64, u64)> {
    let dx = to.0.round() as i64 - from.0.round() as i64;
    let dy = to.1.round() as i64 - from.1.round() as i64;
    let d2 = (dx as i128).unsigned_abs().pow(2) + (dy as i128).unsigned_abs().pow(2);
    let len = isqrt_u128(d2);
    (len > 0).then_some((dx, dy, len))
}

pub fn dist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn unit(v: Pt) -> Option<Pt> {
    let l = (v.0 * v.0 + v.1 * v.1).sqrt();
    (l > 1.0).then_some((v.0 / l, v.1 / l))
}

/// 地图的墙格：游戏自己的三张图（卡蜜尔附加包的内置地图，波比、杰斯、巴德附加包同样用它；每格 `CELL`，从 (0, 0) 起；5v5 地图
/// 另加四边），或峡谷的墙格（[`Grid::rift`] / [`Grid::rift_layers`]：格子有它自己的边长和起点）。
/// `cells` 是英雄中心站不住的格子（峡谷上为 `rift_ground`），`rock` 是真墙（峡谷上为 `rift_walls`）；内置地图两者相同。
pub struct Grid {
    pub cells: Vec<Vec<bool>>,
    pub bounds: Option<(f64, f64, f64, f64)>,
    /// 一格的边长、格子 (0, 0) 的角（游戏自己的地图：`CELL`、(0, 0)）。
    pub cell: f64,
    pub origin: Pt,
    pub rock: Option<Vec<Vec<bool>>>,
}

impl Grid {
    pub fn from_rows(rows: &[&str], bounds: Option<(f64, f64, f64, f64)>) -> Grid {
        Grid {
            cells: rows.iter().map(|r| r.chars().map(|c| c == '#').collect()).collect(),
            bounds,
            cell: CELL,
            origin: (0.0, 0.0),
            rock: None,
        }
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
    /// 算墙（整张图一格空地）——以绪塔尔冲击在峡谷上找不到墙，不会像以前拿游戏自己的墙格那样把 960000 以外全当成墙。
    pub fn rift(walls: Option<&Walls>) -> Grid {
        match walls {
            Some(w) => Grid {
                cells: w.cells.clone(),
                bounds: Some((0.0, 0.0, w.extent.0, w.extent.1)),
                cell: w.cell,
                origin: w.origin,
                rock: None,
            },
            None => {
                let e = terrain::RIFT_EXTENT;
                Grid { cells: vec![vec![false]], bounds: Some((0.0, 0.0, e, e)), cell: e, origin: (0.0, 0.0), rock: None }
            }
        }
    }

    /// 峡谷双层：站不住的格子（`ground`，墙往外长一格）和真墙（`rock`，墙体文件）。撞墙查真墙，落点退到 `ground` 外。
    pub fn rift_layers(rock: Option<&Walls>, ground: Option<&Walls>) -> Grid {
        match (rock, ground) {
            (Some(r), Some(g)) if r.cells.len() == g.cells.len() && r.cell == g.cell && r.origin == g.origin => {
                Grid { rock: Some(r.cells.clone()), ..Grid::rift(Some(g)) }
            }
            (_, Some(g)) => Grid::rift(Some(g)),
            (r, None) => Grid::rift(r),
        }
    }

    /// 世界坐标落在英雄中心站不住的墙格里吗（地图外、5v5 的四边外、格子外都算墙）。
    pub fn is_wall(&self, x: f64, y: f64) -> bool {
        self.at_layer(&self.cells, x, y)
    }

    /// 世界坐标落在真墙里吗（冲击撞上的地形；内置地图等同于 [`Grid::is_wall`]）。
    pub fn is_rock(&self, x: f64, y: f64) -> bool {
        self.at_layer(self.rock.as_ref().unwrap_or(&self.cells), x, y)
    }

    fn at_layer(&self, layer: &[Vec<bool>], x: f64, y: f64) -> bool {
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
        layer.get(fy as usize).and_then(|r| r.get(fx as usize)).copied().unwrap_or(true)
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

/// 从 `at` 沿 `dir` 拖 `reach`（身体半径 `body`）：`Some(走多远)` 路上撞真墙（拖到墙边且站得住的地方），`None` 一路没墙。
pub fn wall_travel(grid: &Grid, at: Pt, dir: Pt, reach: f64, body: f64) -> Option<f64> {
    let mut s = STEP;
    while s <= reach + body + 0.5 {
        if grid.is_rock(at.0 + dir.0 * s, at.1 + dir.1 * s) {
            let mut len = (s - body - WALL_GAP).max(0.0);
            if grid.rock.is_some() {
                while len > 0.0 && grid.is_wall(at.0 + dir.0 * len, at.1 + dir.1 * len) {
                    len = (len - STEP).max(0.0);
                }
            }
            return Some(len);
        }
        s += STEP;
    }
    None
}

/// 2026-11-13：拖到点了，他在不在墙边：从 `at` 沿 `dir` 往前 `AT_WALL`（峡谷双层至少一格）加身体以内有真墙。
pub fn at_wall(grid: &Grid, at: Pt, dir: Pt, body: f64) -> bool {
    let margin = if grid.rock.is_some() { AT_WALL.max(grid.cell) } else { AT_WALL };
    wall_travel(grid, at, dir, margin, body).is_some()
}

/// 2026-11-13：离墙这么近（身体之外）才算拖到了墙边。
pub const AT_WALL: f64 = 4_000.0;

/// 撞墙的伤害（减免前）：攻击力 `ad`、目标最大生命 `max_hp`。
pub fn wall_damage(ad: usize, max_hp: usize) -> usize {
    E_WALL_DMG + E_RATIO * ad / 100 + E_WALL_HP * max_hp / 100
}

/// 毒刺贯体的伤害（减免前）。
pub fn impale_damage(ad: usize) -> usize {
    R_DMG + R_RATIO * ad / 100
}

/// 战栗每一下的魔法伤害（减免前），至少 1。
pub fn quake_tick(max_hp: usize) -> usize {
    (max_hp * P_PCT / 100).max(1)
}

/// 战栗的每一下在第几 tick（从开始战栗算起）。
pub fn quake_ticks() -> Vec<usize> {
    (1..=P_T / P_P).map(|k| k * P_P).collect()
}

/// 被拖着的英雄这一拍走到哪：朝目标点 `to` 走，最多 `R_PULL`（远的先被拽过来，不是一下瞬移）。
pub fn pull_step(at: Pt, to: Pt) -> Pt {
    let d = dist(at, to);
    let pull = sk(R_PULL);
    if d <= pull {
        to
    } else {
        (at.0 + (to.0 - at.0) * pull / d, at.1 + (to.1 - at.1) * pull / d)
    }
}

/// 拖着走的英雄一拍至少该走 `E_KB_SPEED` 的这么多成：不到就是停下了（撞上了墙）。
pub const STALL: f64 = 0.4;
/// 一拍走了 `E_KB_SPEED` 的这么多成就算走起来了。
pub const MOVING: f64 = 0.6;
/// 看到它这么多拍还没走起来：一抓住就顶在墙上了（强制位移晚一拍才开始走，所以不是一看到就算）。
pub const STALL_T: usize = 3;

/// 拖着走的英雄这一拍停下了吗（撞上了地图墙格里没有的墙）：这一拍只走了 `step`，不到 `STALL` 成，并且之前走起来过
/// （`moved`）、或者已经看了它 `seen_for` 拍还没走起来。
pub fn stalled(step: f64, moved: bool, seen_for: usize) -> bool {
    step < sk(E_KB_SPEED) as f64 * STALL && (moved || seen_for >= STALL_T)
}

/// 被拖着的英雄相对他的位置：保持方向 `off`，离他不超过 `R_GAP`（太近就不动它的距离）。
pub fn drag_offset(off: Pt) -> Pt {
    let d = (off.0 * off.0 + off.1 * off.1).sqrt();
    if d <= R_GAP || d < 1.0 {
        off
    } else {
        (off.0 * R_GAP / d, off.1 * R_GAP / d)
    }
}

fn has_buff(sim: &StableSim<'_>, id: usize, name: &str) -> bool {
    sim.get_entity(id).is_some_and(|e| e.any_buff(|b| b.name() == name))
}

fn cc_immune(sim: &StableSim<'_>, id: usize) -> bool {
    sim.get_entity(id).is_some_and(|e| e.any_buff(|b| b.cc_immune))
}

fn pos(sim: &StableSim<'_>, id: usize) -> Option<Pt> {
    sim.get_entity(id).map(|e| (e.pos().0 as f64, e.pos().1 as f64))
}

fn pt(p: Pt) -> String {
    format!("({:.0}, {:.0})", p.0, p.1)
}

fn target_of(input: &InputTargetV1) -> Option<usize> {
    (InputTargetKindV1::from_code(input.kind) == Some(InputTargetKindV1::Target)).then_some(input.target_id)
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
static RIFT: LazyLock<Grid> = LazyLock::new(|| Grid::rift_layers(terrain::rift_walls(), terrain::rift_ground()));
/// 这次启动第一次碰到峡谷时在日志里记一行。
static RIFT_SEEN: Once = Once::new();

/// 当前对局的墙格：峡谷（塔、水晶站在游戏自己的地图外，`terrain::map_of_sim`）用峡谷的墙格；游戏自己的地图照旧在三张内置图
/// 里挑单位站进墙里最少的那张。
fn grid_now(sim: &StableSim<'_>) -> Option<&'static Grid> {
    match terrain::map_of_sim(sim) {
        Map::Rift => {
            RIFT_SEEN.call_once(|| {
                wlog(format!("== Rift: Ixtal's Impact stuns on the Rift's walls, Impale drags no one into them; {} ==",
                             terrain::rift_status()))
            });
            Some(&*RIFT)
        }
        Map::Native => current(&*BUILTIN, &unit_points(sim)).map(|i| &BUILTIN[i]),
    }
}

fn retimed(sim: &mut StableSim<'_>, id: usize, name: &str, ticks: usize) {
    sim.entity_remove_buff(id, name);
    sim.add_buff(id, &BuffV1::timed(name, ticks));
}

/// 强制位移 `target` 沿 `dir` 走 `len`，速度 `speed`；返回 tick 数。
fn shove(sim: &mut StableSim<'_>, target: usize, dir: Pt, len: f64, speed: usize) -> usize {
    let ticks = ((len / speed as f64).ceil() as usize).max(1);
    let mut cc = CcV1::of_kind(CcKindV1::ForceMove, ticks as u64);
    cc.dx = (dir.0 * len).round() as i64;
    cc.dy = (dir.1 * len).round() as i64;
    cc.speed = speed as u64;
    sim.apply_cc(target, &cc);
    ticks
}

/// 拖着走 `ticks` 拍的英雄挂上 `league_skarner_ec_<他>`，少挂一拍（最后一步可能不满一步，不算停下）：被动看它半路停没停。
fn carried(sim: &mut StableSim<'_>, me: usize, target: usize, ticks: usize) {
    if ticks >= 2 {
        retimed(sim, target, &carry_name(me), ticks - 1);
    }
}

/// 挡住单位的控制（不算强制位移和施法动作）：被别人定住时停下不是撞墙。
const HELD: [CcKindV1; 6] =
    [CcKindV1::Bind, CcKindV1::Stun, CcKindV1::Airborne, CcKindV1::Taunt, CcKindV1::Fear, CcKindV1::Charm];

fn held(sim: &StableSim<'_>, id: usize) -> bool {
    sim.get_entity(id).is_some_and(|e| (0..e.cc_count()).filter_map(|i| e.cc_at(i)).any(|c| HELD.iter().any(|k| k.code() == c.kind)))
}

fn alive_champion(sim: &StableSim<'_>, id: usize) -> bool {
    (0..sim.champion_count()).any(|i| sim.champion_id_at(i) == id) && sim.get_entity(id).is_some_and(|e| e.is_alive())
}

// ===================== 原生效果 =====================

fn remove_wall_dir(sim: &mut StableSim<'_>, target: usize, me: usize) {
    let pre = wall_dir_prefix(me);
    let old: Vec<String> = sim
        .get_entity(target)
        .map(|e| {
            (0..e.buff_count())
                .filter_map(|i| e.buff_at(i))
                .map(|b| b.name().to_string())
                .filter(|name| name.starts_with(&pre))
                .collect()
        })
        .unwrap_or_default();
    for name in old {
        sim.entity_remove_buff(target, &name);
    }
}

fn read_wall_dir(sim: &StableSim<'_>, target: usize, me: usize) -> Option<Pt> {
    let pre = wall_dir_prefix(me);
    sim.get_entity(target).and_then(|e| {
        (0..e.buff_count()).filter_map(|i| e.buff_at(i)).find_map(|b| {
            b.name().strip_prefix(&pre)?.parse::<usize>().ok().map(decode_dir)
        })
    })
}

/// 战栗叠一层（满层开始战栗）；同一目标 3 拍内防重（普攻与巨石第三击溅射间隔 1 拍只叠 1 层）。
fn quake(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    let Some(target) = target_of(&input) else { return };
    if !alive_champion(sim, target) || has_buff(sim, target, &quaking_name(me)) || has_buff(sim, target, &qk_lock_name(me)) {
        return;
    }
    retimed(sim, target, &qk_lock_name(me), QK_LOCK_T);
    let c = sim.entity_stack_buff(target, &BuffV1::timed(&stacks_name(me), P_T), P_N, true);
    if c == 0 {
        wlog(format!("{} QUAKE: entity_stack_buff refused on #{target}", head(sim, me)));
        return;
    }
    if c >= P_N {
        burst(sim, me, target, "stacks");
    } else if let Some(k) = counted("stack") {
        wlog(format!("{} QUAKE #{target}: {c} stack(s) #{k}", head(sim, me)));
    }
}

/// 举石 Q 探针：用不随大地图缩放的近战普攻射程判断目标是否够得着。
fn probe(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    let Some(target) = target_of(&input) else { return };
    let (Some(him), Some(at)) = (
        sim.get_entity(me).filter(|e| e.is_alive()).map(|e| ((e.pos().0 as f64, e.pos().1 as f64), e.radius() as f64)),
        sim.get_entity(target).filter(|e| e.is_alive()).map(|e| ((e.pos().0 as f64, e.pos().1 as f64), e.radius() as f64)),
    ) else {
        return;
    };
    retimed(sim, me, &n("q_seen"), 6);
    if dist(him.0, at.0) <= ATK_RANGE as f64 + him.1 + at.1 {
        retimed(sim, me, &n("q_near"), 6);
    }
}

/// 毒刺贯体打中的英雄：直接战栗。
fn quake_full(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    let Some(target) = target_of(&input) else { return };
    if alive_champion(sim, target) && !has_buff(sim, target, &quaking_name(me)) {
        burst(sim, me, target, "impale");
    }
}

fn burst(sim: &mut StableSim<'_>, me: usize, target: usize, why: &str) {
    sim.entity_remove_buff(target, &stacks_name(me));
    sim.add_buff(target, &BuffV1::timed(&quaking_name(me), P_T));
    retimed(sim, target, &n("p_quake"), P_T);
    let on = InputTargetV1::target(target);
    sim.play_view_effect(&n("p_burst"), me, &on, 0, 0, 0);
    sim.play_sfx(&n("p_burst"), me, &on);
    for t in quake_ticks() {
        if !sim.queue_effect(&format!("{ID}:burn"), AttackTypeV1::Skill, me, &on, t) {
            wlog(format!("{} QUAKE: queue_effect(burn) refused", head(sim, me)));
            break;
        }
    }
    if let Some(k) = counted("burst") {
        wlog(format!("{} QUAKE #{target}: quaking ({why}) - {P_PCT}% max health magic every {P_P} ticks for {P_T} #{k}", head(sim, me)));
    }
}

/// 战栗的一下。
fn burn(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    let Some(target) = target_of(&input) else { return };
    let Some(max_hp) = sim.get_entity(target).filter(|e| e.is_alive()).map(|e| e.hp().1) else { return };
    if has_buff(sim, target, &quaking_name(me)) {
        sim.deal_damage_typed(me, target, quake_tick(max_hp), DamageTypeV1::Ap, AttackTypeV1::Skill);
    }
}

/// 以绪塔尔冲击撞上英雄：沿他冲的方向查墙，拖到墙边并记下撞墙的时刻，或者照常拖走。
fn impact(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    let Some(target) = target_of(&input) else { return };
    let Some(body) = sim.get_entity(target).filter(|e| e.is_alive() && e.is_targetable()).map(|e| e.radius() as f64) else {
        return;
    };
    if cc_immune(sim, target) {
        return;
    }
    let (Some(him), Some(at)) = (pos(sim, me), pos(sim, target)) else { return };
    let dir = unit((at.0 - him.0, at.1 - him.1)).unwrap_or((1.0, 0.0));
    let speed = sk(E_KB_SPEED);
    let reach = (speed * E_KB_T) as f64;
    match grid_now(sim).and_then(|g| wall_travel(g, at, dir, reach, body)) {
        Some(len) => {
            let ticks = if len >= 1.0 { shove(sim, target, dir, len, speed) } else { 0 };
            retimed(sim, target, &wall_due_name(me), ticks.max(1));
            retimed(sim, target, &wall_go_name(me), ticks + 4);
            remove_wall_dir(sim, target, me);
            sim.add_buff(target, &BuffV1::timed(&wall_dir_name(me, encode_dir(dir)), ticks + 4));
            carried(sim, me, target, ticks);
            if let Some(k) = counted("impact") {
                wlog(format!("{} IMPACT #{target} at {}: a wall {len:.0} away, slams in {ticks} ticks #{k}", head(sim, me), pt(at)));
            }
        }
        None => {
            let ticks = shove(sim, target, dir, reach, speed);
            carried(sim, me, target, ticks);
            if let Some(k) = counted("impact") {
                wlog(format!("{} IMPACT #{target} at {}: no wall within {reach:.0}, dragged, no stun #{k}", head(sim, me), pt(at)));
            }
        }
    }
}

/// 毒刺贯体打中英雄：前 R_N 个受伤、压制、战栗、被拖着走。
fn impale(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    let Some(target) = target_of(&input) else { return };
    if !alive_champion(sim, target) {
        return;
    }
    let c = sim.entity_stack_buff(me, &BuffV1::timed(&count_name(me), R_COUNT_T), 0, true);
    if c > R_N {
        if let Some(k) = counted("impale") {
            wlog(format!("{} IMPALE #{target}: champion {c} on the line, only {R_N} are impaled #{k}", head(sim, me)));
        }
        return;
    }
    let ad = sim.get_entity(me).map_or(0, |e| e.stat().attack);
    sim.deal_damage_typed(me, target, impale_damage(ad), DamageTypeV1::Ap, AttackTypeV1::Skill);
    quake_full(sim, me, InputTargetV1::target(target));
    if !sim.get_entity(target).is_some_and(|e| e.is_alive()) || cc_immune(sim, target) {
        return;
    }
    // apply_cc 加的控制引擎不按韧性缩短（见文件开头），压制满 R_SUP 拍，和英雄联盟一样
    sim.apply_cc(target, &CcV1::stun(R_SUP as u64));
    retimed(sim, target, &n("r_held"), R_SUP);
    retimed(sim, target, &dragged_name(me), R_SUP);
    if let Some(k) = counted("impale") {
        // 加完眩晕马上读回来，连同目标的韧性记进日志：游戏里看压制有没有被韧性缩短
        let (stun, tough) = sim.get_entity(target).map_or((0, 0), |e| (stun_left(&e), push_rules::toughness(&e)));
        wlog(format!("{} IMPALE #{target}: champion {c}/{R_N}, {} magic, suppressed {R_SUP} ticks (stun read back {stun}, \
                      toughness {tough}) #{k}", head(sim, me), impale_damage(ad)));
    }
}

/// 身上眩晕还剩多少拍（读回来的，几个眩晕取最长的）。
fn stun_left(e: &StableEntity<'_, '_>) -> u64 {
    (0..e.cc_count()).filter_map(|i| e.cc_at(i)).filter(|c| c.kind == CcKindV1::Stun.code()).map(|c| c.tick).max().unwrap_or(0)
}

/// 副本的 W 放出来了（普攻那一下命中，身边有敌方英雄）：只记一行。
fn bastion(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    if let Some(k) = counted("bastion") {
        let on = target_of(&input).map_or_else(|| "-".to_string(), |t| format!("#{t}"));
        wlog(format!("{} BASTION: W from his attack on {on} (an enemy champion within reach): shield now, the quake on the slam \
                      frame #{k}", head(sim, me)));
    }
}

/// 副本的 Q 栏举着巨石、目标在普攻够不着的地方，马上扔擎天：只记一行（离目标多远）。
fn upheaval(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    let Some(t) = target_of(&input) else { return };
    if let Some(k) = counted("upheaval") {
        let away = match (pos(sim, me), pos(sim, t)) {
            (Some(a), Some(b)) => format!("{:.0}", dist(a, b)),
            _ => "-".to_string(),
        };
        wlog(format!("{} UPHEAVAL #{t}: {away} away, out of his reach: the boulder thrown at once #{k}", head(sim, me)));
    }
}

struct Step(fn(&mut StableSim<'_>, usize, InputTargetV1));
impl StableEffectType for Step {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        (self.0)(sim, caster, input);
    }
}

// ===================== 被动：撞墙到达、拖人 =====================

/// 以绪塔尔冲击拖着走的一个英雄：上一拍在哪、第一次看到的 tick、走起来过没有。
#[derive(Clone, Copy)]
struct Carry {
    last: Pt,
    since: usize,
    moved: bool,
}

#[derive(Clone, Default)]
struct Sovereign {
    /// 被毒刺拖着的英雄 -> 相对他的位置。
    dragged: HashMap<usize, Pt>,
    /// 以绪塔尔冲击拖着走的英雄（看它半路停没停）。
    carried: HashMap<usize, Carry>,
}

impl Sovereign {
    /// 被拖到墙边的英雄到了：撞墙伤害 + 眩晕。2026-11-13（用户：「整体检查一下各个推的逻辑」）：到点了还在位移就等一拍；
    /// 停下了却不在墙边（被别人的控制打断、自己的位移技能顶掉）就不砸——原来到点就砸，空地上也晕。
    fn walls(sim: &mut StableSim<'_>, me: usize, foe: usize) {
        if !has_buff(sim, foe, &wall_go_name(me)) || has_buff(sim, foe, &wall_due_name(me)) {
            return;
        }
        if push_rules::moving_id(sim, foe) {
            return; // not there yet: the next tick (wall_go lasts a few ticks past the due one)
        }
        sim.entity_remove_buff(foe, &wall_go_name(me));
        let saved_dir = read_wall_dir(sim, foe, me);
        remove_wall_dir(sim, foe, me);
        let Some(at) = pos(sim, foe) else {
            Self::slam(sim, me, foe, "the wall");
            return;
        };
        let body = sim.get_entity(foe).map_or(0.0, |e| e.radius() as f64);
        let dir = saved_dir
            .or_else(|| pos(sim, me).and_then(|him| unit((at.0 - him.0, at.1 - him.1))))
            .unwrap_or((1.0, 0.0));
        if grid_now(sim).is_some_and(|g| at_wall(&g, at, dir, body)) {
            Self::slam(sim, me, foe, "the wall");
        } else if let Some(k) = counted("short") {
            wlog(format!("{} SHORT #{foe} at {}: stopped short of the wall (another's crowd control or a dash of his own): \
                          no slam #{k}", head(sim, me), pt(at)));
        }
    }

    /// 拖着走的英雄半路停下了（[`stalled`]）：撞上了地图墙格里没有的墙（英雄造的墙），当场砸、晕，地图墙的那一下不再来。
    /// 被别人定身、眩晕时停下不算；免疫控制的不砸（挣脱了）。
    fn carry(&mut self, sim: &mut StableSim<'_>, me: usize, foe: usize) {
        let carrying = has_buff(sim, foe, &carry_name(me)) && sim.get_entity(foe).is_some_and(|e| e.is_alive());
        let (Some(at), true) = (pos(sim, foe), carrying) else {
            self.carried.remove(&foe);
            return;
        };
        let now = sim.tick();
        let Some(c) = self.carried.get_mut(&foe) else {
            self.carried.insert(foe, Carry { last: at, since: now, moved: false });
            return;
        };
        let step = dist(at, c.last);
        c.last = at;
        if !stalled(step, c.moved, now.saturating_sub(c.since)) {
            c.moved |= step >= sk(E_KB_SPEED) as f64 * MOVING;
            return;
        }
        let ticks = now.saturating_sub(c.since);
        self.carried.remove(&foe);
        if held(sim, foe) {
            return;   // someone else's stun or root stopped it, not a wall
        }
        if !push_rules::moving_id(sim, foe) {
            // 2026-11-13: the forced move is over (cut short, or his own dash took over): standing still is no wall - the
            // carry's mark outlasts a move tenacity cut, and it slammed him in open ground
            if let Some(k) = counted("carry end") {
                wlog(format!("{} CARRY END #{foe} at {}: the forced move ended {ticks} ticks into the carry, no wall #{k}",
                             head(sim, me), pt(at)));
            }
            return;
        }
        sim.entity_remove_buff(foe, &carry_name(me));
        sim.entity_remove_buff(foe, &wall_due_name(me));
        sim.entity_remove_buff(foe, &wall_go_name(me));
        remove_wall_dir(sim, foe, me);
        if cc_immune(sim, foe) {
            return;
        }
        Self::slam(sim, me, foe, &format!("a wall the map does not show at {} ({ticks} ticks into the carry)", pt(at)));
    }

    /// 撞墙：`E_WALL_DMG` + `E_RATIO`% 攻击力 + 它最大生命 `E_WALL_HP`% 的物理伤害，眩晕 `E_STUN` 拍（免疫控制的不晕）。
    fn slam(sim: &mut StableSim<'_>, me: usize, foe: usize, what: &str) {
        let Some(max_hp) = sim.get_entity(foe).filter(|e| e.is_alive()).map(|e| e.hp().1) else { return };
        let ad = sim.get_entity(me).map_or(0, |e| e.stat().attack);
        sim.deal_damage_typed(me, foe, wall_damage(ad, max_hp), DamageTypeV1::Ad, AttackTypeV1::Skill);
        let on = InputTargetV1::target(foe);
        sim.play_view_effect(&n("e_slam"), me, &on, 0, 0, 0);
        sim.play_sfx(&n("e_slam"), me, &on);
        if !cc_immune(sim, foe) {
            sim.apply_cc(foe, &CcV1::stun(E_STUN as u64));
            retimed(sim, foe, &n("e_stun"), E_STUN);
        }
        if let Some(k) = counted("wall") {
            wlog(format!("{} WALL #{foe} slammed into {what}: {} physical, stunned {E_STUN} ticks #{k}", head(sim, me), wall_damage(ad, max_hp)));
        }
    }

    /// 压制中的英雄跟着他走。
    fn drag(&mut self, sim: &mut StableSim<'_>, me: usize, foe: usize, him: Pt) {
        let held = has_buff(sim, foe, &dragged_name(me)) && sim.get_entity(foe).is_some_and(|e| e.is_alive());
        if !held {
            self.dragged.remove(&foe);
            return;
        }
        // 2026-11-13: cleansed, or immune now: no longer suppressed, no longer dragged
        if !push_rules::held_id(sim, foe) || cc_immune(sim, foe) {
            let left = sim.get_entity(foe)
                .and_then(|e| (0..e.buff_count()).filter_map(|i| e.buff_at(i)).find(|b| b.name() == dragged_name(me)))
                .map_or(0, |b| b.duration_tick);
            self.dragged.remove(&foe);
            sim.entity_remove_buff(foe, &dragged_name(me));
            // the last tick or two of a drag that ran its time are no cleanse
            if left > 3 {
                if let Some(k) = counted("drag free") {
                    wlog(format!("{} DRAG FREE #{foe}: no longer suppressed {left} ticks before the drag ends (cleansed, immune \
                                  or the stun cut short), let go #{k}", head(sim, me)));
                }
            }
            return;
        }
        let Some(at) = pos(sim, foe) else { return };
        let off = *self.dragged.entry(foe).or_insert_with(|| drag_offset((at.0 - him.0, at.1 - him.1)));
        let to = pull_step(at, (him.0 + off.0, him.1 + off.1));
        if to.0 < 0.0 || to.1 < 0.0 || grid_now(sim).is_some_and(|g| g.is_wall(to.0, to.1)) {
            return;   // never into a wall: it waits where it is until he comes back to open ground
        }
        if let Some((dx, dy, speed)) = drag_push(at, to) {
            let mut mv = CcV1::of_kind(CcKindV1::ForceMove, 1);
            mv.dx = dx;
            mv.dy = dy;
            mv.speed = speed;
            sim.apply_cc(foe, &mv);
            if let Some(k) = counted("drag") {
                wlog(format!("{} DRAG #{foe}: {} -> {} (behind him at {}) #{k}", head(sim, me), pt(at), pt(to), pt(him)));
            }
        }
    }
}

impl StablePassive for Sovereign {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        self.dragged.clear();
        self.carried.clear();
        let team = sim.get_entity(me).map_or(usize::MAX, |e| e.team());
        wlog(format!("{} SPAWN: the add-on's Skarner (player {player}, team {team})", head(sim, me)));
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _player: usize, me: usize) {
        let Some((team, him, alive)) = sim.get_entity(me).map(|e| (e.team(), (e.pos().0 as f64, e.pos().1 as f64), e.is_alive())) else {
            return;
        };
        let foes: Vec<usize> = (0..sim.champion_count())
            .map(|i| sim.champion_id_at(i))
            .filter(|&id| sim.get_entity(id).is_some_and(|e| e.team() != team))
            .collect();
        for foe in foes {
            Self::walls(sim, me, foe);
            self.carry(sim, me, foe);
            if alive {
                self.drag(sim, me, foe, him);
            } else {
                self.dragged.remove(&foe);
            }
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
        "=== {ID} v{VERSION} (Skarner: Quaking per champion, Ixtal's Impact stuns on walls, Impale drags the first {R_N}) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_effect(format!("{ID}:quake"), Step(quake));
    module.add_native_effect(format!("{ID}:probe"), Step(probe));
    module.add_native_effect(format!("{ID}:burn"), Step(burn));
    module.add_native_effect(format!("{ID}:impact"), Step(impact));
    module.add_native_effect(format!("{ID}:impale"), Step(impale));
    module.add_native_effect(format!("{ID}:bastion"), Step(bastion));
    module.add_native_effect(format!("{ID}:upheaval"), Step(upheaval));
    module.add_native_passive(format!("{ID}:sovereign"), Sovereign::default());
    host.log(LogLevel::Info, "league_skarner loaded (Quaking per champion, wall stun, Impale drags the first three).");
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
    fn walls_stop_the_carry() {
        let grids = Grid::builtin();
        let g = &grids[0];
        // the map's left edge: dragged left from 40000 with a body of 6000 the wall is 17500 + 6000 away
        let to = wall_travel(g, (40_000.0, 480_000.0), (-1.0, 0.0), 50_000.0, 6_000.0).expect("the edge is a wall");
        assert!((to - (40_000.0 - MOBA_BOUNDS.0 - 6_000.0 - WALL_GAP)).abs() <= STEP, "{to}");
        // open ground in the middle of the map, along the river: nothing within reach
        assert_eq!(wall_travel(g, (480_000.0, 480_000.0), (0.0, 1.0), 30_000.0, 6_000.0), None);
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
    fn the_rifts_walls_stop_the_carry() {
        let reach = (E_KB_SPEED * E_KB_T) as f64;
        let (block, left) = rift_block(1_300_000.0, 1_300_000.0);
        let g = Grid::rift(Some(&rift_walls(&block)));
        // dragged toward a wall of the Rift past 1000000: up to it, the stun
        let to = wall_travel(&g, (left - 30_000.0, 1_300_000.0), (1.0, 0.0), reach, 6_000.0).expect("the Rift's wall");
        assert!((to - (30_000.0 - 6_000.0 - WALL_GAP)).abs() <= STEP, "{to}");
        // past 960000 is open ground on the Rift (the game's own grid called it all wall): no stun, the drag goes on
        let far = (1_100_000.0, 1_100_000.0);
        assert!(!g.is_wall(far.0, far.1) && Grid::builtin()[0].is_wall(far.0, far.1));
        assert_eq!(wall_travel(&g, far, (1.0, 0.0), reach, 6_000.0), None);
        // where the game's own 5v5 has a wall (row 3, columns 15-16) the Rift has none
        let at = (15.5 * CELL, 3.5 * CELL + 20_000.0);
        assert!(wall_travel(&Grid::builtin()[0], at, (0.0, -1.0), reach, 6_000.0).is_some());
        assert_eq!(wall_travel(&g, at, (0.0, -1.0), reach, 6_000.0), None);
        // no walls file: no wall known inside, only the map's edges
        let open = Grid::rift(None);
        assert_eq!(wall_travel(&open, (left - 30_000.0, 1_300_000.0), (1.0, 0.0), reach, 6_000.0), None);
        assert!(!open.is_wall(at.0, at.1) && !open.is_wall(far.0, far.1));
        assert!(open.is_wall(terrain::RIFT_EXTENT + 1.0, 800_000.0) && open.is_wall(800_000.0, -1.0));
    }

    #[test]
    fn damage_numbers() {
        assert_eq!(wall_damage(100, 2_000), E_WALL_DMG + E_RATIO + E_WALL_HP * 20);
        assert_eq!(impale_damage(100), R_DMG + R_RATIO);
        assert_eq!(quake_tick(2_000), 2_000 * P_PCT / 100);
        assert_eq!(quake_tick(10), 1);
        assert_eq!(quake_ticks().len(), P_T / P_P);
        assert_eq!(*quake_ticks().last().unwrap(), P_T);
    }

    #[test]
    fn pulled_not_teleported() {
        assert_eq!(pull_step((0.0, 0.0), (2_000.0, 0.0)), (2_000.0, 0.0));
        let (x, y) = pull_step((0.0, 0.0), (30_000.0, 40_000.0));
        assert!(((x * x + y * y).sqrt() - R_PULL).abs() < 1e-6, "one step of R_PULL");
    }

    #[test]
    fn dragged_beside_him() {
        assert_eq!(drag_offset((3_000.0, 4_000.0)), (3_000.0, 4_000.0));
        let (x, y) = drag_offset((30_000.0, 40_000.0));
        assert!(((x * x + y * y).sqrt() - R_GAP).abs() < 1.0);
        assert!((x / y - 0.75).abs() < 1e-9, "keeps the direction");
    }

    #[test]
    fn a_carry_that_stops_short_hit_a_wall() {
        let full = E_KB_SPEED as f64;
        // carried along at full speed: on it goes
        assert!(!stalled(full, true, 5));
        assert!(!stalled(full * 0.5, true, 5), "slowed a little (slid along a wall's face): not a slam");
        // it was moving and a champion-made wall put it back: a wall
        assert!(stalled(0.0, true, 5));
        assert!(stalled(full * 0.3, true, 2));
        // the forced move starts a tick late: not moving on the first ticks is no wall yet
        assert!(!stalled(0.0, false, 1));
        assert!(!stalled(0.0, false, STALL_T - 1));
        // never moved at all: it stood against the wall when he grabbed it
        assert!(stalled(0.0, false, STALL_T));
        assert!(MOVING > STALL, "a step that counts as moving never counts as stopped");
    }

    #[test]
    fn names_fit_a_buff() {
        for s in [stacks_name(usize::MAX), qk_lock_name(usize::MAX), quaking_name(usize::MAX), wall_go_name(usize::MAX),
                  wall_due_name(usize::MAX), wall_dir_name(usize::MAX, 3599), dragged_name(usize::MAX), count_name(usize::MAX),
                  carry_name(usize::MAX), n("p_quake"), n("r_held"), n("e_stun")] {
            assert!(s.len() <= BUFF_NAME_CAP, "{s}");
        }
    }

    #[test]
    fn the_copy_uses_the_natives_and_the_numbers() {
        let copy = include_str!("../override/league_skarner.data_champion");
        for r in ["league_skarner:quake", "league_skarner:probe", "league_skarner:impact", "league_skarner:impale",
                  "league_skarner:sovereign", "league_skarner:bastion", "league_skarner:upheaval"] {
            assert!(copy.contains(r), "the copy never uses {r}");
        }
        for (k, v) in [("p_n", P_N), ("p_t", P_T), ("p_p", P_P), ("p_pct", P_PCT), ("e_kb_speed", E_KB_SPEED),
                       ("e_kb_t", E_KB_T), ("e_stun", E_STUN), ("e_wall_dmg", E_WALL_DMG), ("e_ratio", E_RATIO),
                       ("e_wall_hp", E_WALL_HP), ("r_n", R_N), ("r_sup", R_SUP), ("r_dmg", R_DMG), ("r_ratio", R_RATIO),
                       ("atk_range", ATK_RANGE)] {
            assert!(copy.contains(&format!("\"{k}\": {v}")), "{k} is not {v} in the copy's passive params");
        }
        assert!(!copy.contains("\"type\": \"Knockback\""), "the copy still drags in data");
        assert!(!copy.contains("\"type\": \"Grab\""), "the copy still pulls in data");
    }

    #[test]
    fn rift_layers_checks_rock_and_backs_off_ground() {
        let (block, left) = rift_block(1_300_000.0, 1_300_000.0);
        let rock = rift_walls(&block);
        let ground = rock.padded();
        let g = Grid::rift_layers(Some(&rock), Some(&ground));
        let reach = (E_KB_SPEED * E_KB_T) as f64;
        // Grazing just outside rock (in padded ground) does not false-trigger a wall slam
        let to = wall_travel(&g, (left - 30_000.0, 1_300_000.0), (1.0, 0.0), reach, 6_000.0).expect("hits true rock");
        let stop = (left - 30_000.0 + to, 1_300_000.0);
        assert!(!g.is_wall(stop.0, stop.1), "stop {stop:?} stays in walkable ground");
        assert!(at_wall(&g, stop, (1.0, 0.0), 6_000.0), "arrival still recognized as at_wall");
    }

    #[test]
    fn carry_dir_and_drag_push_roundtrip() {
        for (dx, dy) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0), (0.6, -0.8)] {
            let back = decode_dir(encode_dir((dx, dy)));
            assert!((back.0 - dx).abs() < 0.01 && (back.1 - dy).abs() < 0.01, "{back:?}");
        }
        let (dx, dy, sp) = drag_push((10_000.0, 20_000.0), (13_000.0, 24_000.0)).unwrap();
        assert_eq!((dx, dy, sp), (3_000, 4_000, 5_000));
        assert_eq!(drag_push((10_000.0, 20_000.0), (10_000.0, 20_000.0)), None);
    }

    /// 0.2.0：副本里 W 是普攻放的（自己的冷却），E 拖完不再出护盾；举着巨石时 Q 先打探针看够不够得着。
    #[test]
    fn the_copy_casts_w_from_the_attack() {
        let copy = include_str!("../override/league_skarner.data_champion");
        // 顶层的键缩进两格，往下的更深：从这个键到下一个顶层键就是这一栏
        let slot = |k: &str| {
            let start = copy.find(&format!("\n  \"{k}\": ")).unwrap_or_else(|| panic!("no {k} in the copy")) + 1;
            let rest = &copy[start..];
            let end = rest[1..].find("\n  \"").map_or(rest.len(), |e| e + 1);
            rest[..end].to_string()
        };
        assert!(slot("attack").contains("league_skarner_w_cd"), "W is not cast from the attack");
        assert!(slot("attack").contains("\"Shield\""), "the attack has no W shield");
        assert!(!slot("skill2").contains("\"Shield\""), "E's carry still gives W's shield");
        assert!(!slot("skill2").contains("league_skarner_w_on"), "E's carry still shows W's shield");
        assert!(slot("skill").contains("league_skarner_q_probe"), "Q does not look whether its target is in reach");
    }

    /// 2026-11-13: the map wall's slam needs him at the wall - one stopped short by another's crowd control stands in open
    /// ground and is not slammed.
    #[test]
    fn the_slam_needs_the_wall_right_ahead() {
        let grids = Grid::builtin();
        let g = &grids[0];
        let body = 6_000.0;
        let edge = MOBA_BOUNDS.0;
        // pushed left against the map's left edge: at the wall
        assert!(at_wall(g, (edge + body + 1_000.0, 480_000.0), (-1.0, 0.0), body));
        // well short of it (17500 past his body), facing away from it, or in open ground: not
        assert!(!at_wall(g, (40_000.0, 480_000.0), (-1.0, 0.0), body));
        assert!(!at_wall(g, (edge + body + 1_000.0, 480_000.0), (1.0, 0.0), body));
        assert!(!at_wall(g, (480_000.0, 480_000.0), (0.0, 1.0), body));
    }
}
