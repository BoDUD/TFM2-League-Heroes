//! 辛吉德附加包（用户 2026-10-23：「这个做附加包啊」——主包过肩摔的两处近似）。主包保持纯数据；`mod.override_info` 把主包的
//! 辛吉德换成 `override/` 里的副本（`make_override.py` 用 tools/kit/build_singed.py 的 `native=1` 生成：技能、时机一字不改，只有
//! 过肩摔的「拉过去 + 胶在地上就禁锢」换成本包的原生效果 `league_singed:fling`），按英雄联盟的规则做：
//!
//! - **真的过肩摔**：目标从他身上过去、落到他身后 `E_BEHIND` 远的地方，`E_FLY` tick 飞完（路上碰到墙就落在墙边，地图墙格同
//!   波比附加包；峡谷地图上是峡谷的墙格，`game_places::terrain`，没有墙体文件时只有地图四边外算墙）。0.1.5（用户 2026-11-21：
//!   「炼金不能把人背回来」）：以前是击飞 + 本包每 tick 改坐标（`entity_set_pos`），游戏 0.7.x 的画面不跟 set_pos（奎因的后空翻
//!   同一天查出来的），被摔的人在画面上原地飞起、原地落下，下次走动才闪到他身后。现在摔出去那一 tick 给它一段强制位移
//!   （`CcKindV1::ForceMove`），宿主每 tick 挪、画面连着动。不再击飞：引擎里被击飞的单位不吃强制位移（数据里击飞和拉扯同时上，
//!   2026-10-23 的模拟 0/33 移动）。强制位移没了（被别的控制顶掉、没生效）又还差得远，本包才自己走一步。主包：`Pull` 把目标从
//!   他身上拉过去。
//!   2026-11-28：峡谷上分两层，同波比附加包——碰到的是真墙（`terrain::rift_walls`），落点不进墙往外长一格的那一圈
//!   （`terrain::rift_ground`）；以前只拿那一圈当墙、身体再另算一次，擦过那一圈也算碰墙，落在离墙大半个身子的地方。
//! - **落进胶里才禁锢**：落地后 `LAND_AT` 这几个 tick 看它身上有没有强力粘胶的减速（`league_singed_w_slow`，粘胶每
//!   `W_P` tick 给站在胶里的敌人挂一次）：有就是落在胶里——禁锢 `E_ROOT` tick。飞的途中每 tick 都摘掉这个减速，所以起飞前、
//!   空中经过的胶不算。主包：数据读不到单位站在哪，只要地上有他的胶（`league_singed_w_out`），被摔的就禁锢。
//!
//! 数字是主包参数表 P 的同名项（小写）；`make_override.py` 生成副本时核对，不一致就停。本包不按任何技能键。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_singed.log`，每次启动游戏重写，上一次的留在 .prev.log：
//! `FLING`（从哪摔到哪、有没有墙）、`ROOT`（落进胶里）、`MISS`（没落进胶里），限了条数。

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, Once};

use game_places::terrain::{self, Map, Walls};
// 写死的技能距离在大地图版跟着乘 1.3
use game_places::skill_scale::sk;
use mod_api_stable::*;

#[allow(dead_code)]
#[path = "../../league_camille_wall/src/maps.rs"]
mod maps;

const ID: &str = "league_singed";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_singed") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 过肩摔：在空中的 tick（e_fly）、落到他身后多远（e_behind）、落进胶里禁锢的 tick（e_root）。
pub const E_FLY: usize = 16;
pub const E_BEHIND: usize = 30_000;
pub const E_ROOT: usize = 60;
/// 强力粘胶给站在胶里的敌人挂减速的间隔（w_p）。
pub const W_P: usize = 6;
/// 落地后看减速的时刻（距出手）：粘胶每 W_P tick 挂一次，三次查看覆盖一整个间隔还有余。
pub const LAND_AT: [usize; 3] = [E_FLY + 1, E_FLY + 1 + W_P / 2, E_FLY + 2 + W_P];

/// 推到墙边时离墙留的距离（身体半径另算）。
pub const WALL_GAP: f64 = 1_000.0;
/// 5v5 地图四边的可走范围（卡蜜尔附加包量的）。
pub const MOBA_BOUNDS: (f64, f64, f64, f64) = (22_500.0, 26_000.0, 937_500.0, 932_000.0);

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_SINGED_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_singed.log");
        }
    }
    PathBuf::from("league_singed.log")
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

pub fn dist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn unit(v: Pt) -> Option<Pt> {
    let l = (v.0 * v.0 + v.1 * v.1).sqrt();
    (l > 1.0).then_some((v.0 / l, v.1 / l))
}

/// 墙格的边长（世界单位，游戏自己的地图）和查墙的步长。
pub const CELL: f64 = 32_000.0;
pub const STEP: f64 = 1_000.0;

/// 地图的墙格：游戏自己的三张图（卡蜜尔附加包的内置地图，波比、杰斯、巴德附加包同样用它；每格 `CELL`，从 (0, 0) 起；5v5 地图
/// 另加四边），或峡谷的墙格（[`Grid::rift`]：格子有它自己的边长和起点）。
/// `cells` 是英雄的中心站不住的格子；`rock` 是真墙（飞过去碰上的地形）。游戏自己的地图两者一样（`rock` 为 None）；
/// 峡谷上 `cells` 是墙往外长一格（`terrain::rift_ground`），`rock` 是墙体文件本身的墙（`terrain::rift_walls`）。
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
    /// 算墙（整张图一格空地）——过肩摔在峡谷上不会停在墙边，不会像以前拿游戏自己的墙格那样把 960000 以外全当成墙。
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

    /// 峡谷的两层：站不住的格子（`ground`，墙往外长一格）和真墙（`rock`，墙体文件）。缺一层就只用另一层（和以前一样）。
    pub fn rift_layers(rock: Option<&Walls>, ground: Option<&Walls>) -> Grid {
        match (rock, ground) {
            (Some(r), Some(g)) if r.cells.len() == g.cells.len() && r.cell == g.cell && r.origin == g.origin => {
                Grid { rock: Some(r.cells.clone()), ..Grid::rift(Some(g)) }
            }
            (_, Some(g)) => Grid::rift(Some(g)),
            (r, None) => Grid::rift(r),
        }
    }

    /// 世界坐标落在墙里吗（英雄的中心站不住；地图外、5v5 的四边外、格子外都算墙）。
    pub fn is_wall(&self, x: f64, y: f64) -> bool {
        self.at_layer(&self.cells, x, y)
    }

    /// 世界坐标落在真墙里吗（飞过去碰上的地形；游戏自己的地图就是 [`Grid::is_wall`]）。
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

/// 当前对局的地图：英雄站进墙里最少的那张（同波比附加包）。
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

/// 从 `at` 沿 `dir` 飞 `reach`（身体半径 `body`）：`Some(飞多远)` 路上撞墙（落在墙边），`None` 一路没墙。
/// 碰的是真墙（[`Grid::is_rock`]）；峡谷上落点在英雄中心站不住的那一圈里，就沿来路退到圈外。
/// 若起飞点本身已经擦进地图边界外或墙格里（`grid.is_rock(at)` 为真），往空地方向摔时先越过起始这段墙，进入空地后再查前方有没有真墙；
/// 整段都没进过空地（往墙里 / 地图外摔）才返回 `Some(0.0)`。
pub fn wall_travel(grid: &Grid, at: Pt, dir: Pt, reach: f64, body: f64) -> Option<f64> {
    let mut exited_rock = !grid.is_rock(at.0, at.1);
    let mut s = STEP;
    while s <= reach + body + 0.5 {
        let in_rock = grid.is_rock(at.0 + dir.0 * s, at.1 + dir.1 * s);
        if !exited_rock {
            if !in_rock && s <= reach + 0.5 {
                exited_rock = true;
            }
            s += STEP;
            continue;
        }
        if in_rock {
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
    if !exited_rock {
        return Some(0.0);
    }
    None
}

/// 过肩摔：他在 `me`、目标在 `at`，朝他飞过去、越过他再飞 `behind`：(方向, 飞多远)。两人重叠时朝 `fallback` 那边。
pub fn throw_line(me: Pt, at: Pt, behind: f64, fallback: Pt) -> (Pt, f64) {
    let dir = unit((me.0 - at.0, me.1 - at.1)).unwrap_or(fallback);
    (dir, dist(me, at) + behind)
}

/// 飞行中的一 tick：从 `cur` 朝 `end` 挪 `step`，最后一段直接落到 `end`。
pub fn fly_step(cur: Pt, end: Pt, step: f64) -> Pt {
    let left = dist(cur, end);
    match unit((end.0 - cur.0, end.1 - cur.1)) {
        Some(d) if left > step + 1.0 => (cur.0 + d.0 * step, cur.1 + d.1 * step),
        _ => end,
    }
}

/// 摔出去的强制位移 (dx, dy, 每 tick 多远, 几 tick)：`E_FLY` tick 从 `from` 走到 `to`。强制位移走的是 速度 x tick 那么远，
/// dx / dy 只管方向，所以速度按 tick 数算（向上取整，最多多走不到 `E_FLY`）。不到 1 就不挪。
pub fn fling_push(from: Pt, to: Pt) -> Option<(i64, i64, u64, u64)> {
    let d = dist(from, to);
    if d < 1.0 {
        return None;
    }
    let ticks = E_FLY as u64;
    Some(((to.0 - from.0).round() as i64, (to.1 - from.1).round() as i64, (d / ticks as f64).ceil() as u64, ticks))
}

/// 强制位移没在挪它的这一 tick 要不要自己走一步：离落点还超过两步才走。差一两步多半是强制位移的头尾（哪一 tick 开始挪、
/// 取整），自己补那一下画面上是一闪，不补。
pub fn own_step_needed(cur: Pt, end: Pt, step: f64) -> bool {
    dist(cur, end) > 2.0 * step
}

fn has_buff(sim: &StableSim<'_>, id: usize, name: &str) -> bool {
    sim.get_entity(id).is_some_and(|e| (0..e.buff_count()).filter_map(|i| e.buff_at(i)).any(|b| b.name() == name))
}

fn cc_immune(sim: &StableSim<'_>, id: usize) -> bool {
    sim.get_entity(id).is_some_and(|e| (0..e.buff_count()).filter_map(|i| e.buff_at(i)).any(|b| b.cc_immune))
}

/// 身上有没有强制位移（宿主正在挪它）。
fn force_moved(sim: &StableSim<'_>, id: usize) -> bool {
    sim.get_entity(id).is_some_and(|e| (0..e.cc_count()).filter_map(|i| e.cc_at(i)).any(|c| c.kind == CcKindV1::ForceMove.code()))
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
                wlog(format!("== Rift: Fling lands at the Rift's rock (its walls file; clear of the walls grown by a cell; \
                              rock layer {}); {} ==", if RIFT.rock.is_some() { "on" } else { "missing" }, terrain::rift_status()))
            });
            Some(&*RIFT)
        }
        Map::Native => current(&*BUILTIN, &unit_points(sim)).map(|i| &BUILTIN[i]),
    }
}

fn queue(sim: &mut StableSim<'_>, stage: &str, caster: usize, input: InputTargetV1, delay: usize) {
    let name = format!("{ID}:{stage}");
    if !sim.queue_effect(&name, AttackTypeV1::Skill, caster, &input, delay.max(1)) {
        wlog(format!("{} queue_effect({name}) refused", head(sim, caster)));
    }
}

fn clamp_u(v: f64) -> u64 {
    v.round().max(0.0) as u64
}

// ===================== 飞行状态（按线程隔离，避免 InputTarget::Target 丢弃坐标） =====================

#[derive(Clone, Copy, Debug)]
struct Flight {
    caster: usize,
    start_tick: usize,
    end: Pt,
    step: f64,
}

thread_local! {
    /// 每个模拟线程（presim / view / replay 各自独立线程）当前正在空中的目标落点与步长。
    /// 宿主 `queue_effect` 传递 `InputTargetKindV1::Target` 时只保留 `target_id`、`x/y/dir_x/dir_y` 会清零，
    /// 因此不再借用 `InputTargetV1` 夹带起终点坐标和最后一次落地标记。
    static FLIGHTS: RefCell<HashMap<usize, Flight>> = RefCell::new(HashMap::new());
}

fn record_flight(target: usize, caster: usize, now: usize, end: Pt, step: f64) {
    FLIGHTS.with(|cell| {
        let mut map = cell.borrow_mut();
        map.retain(|_, f| now >= f.start_tick && now <= f.start_tick + E_FLY + 16);
        map.insert(target, Flight { caster, start_tick: now, end, step });
    });
}

fn lookup_flight(target: usize, caster: usize, now: usize) -> Option<Flight> {
    FLIGHTS.with(|cell| {
        cell.borrow()
            .get(&target)
            .copied()
            .filter(|f| f.caster == caster && now >= f.start_tick && now <= f.start_tick + E_FLY + 4)
    })
}

fn clear_flight(target: usize) {
    FLIGHTS.with(|cell| {
        cell.borrow_mut().remove(&target);
    });
}

// ===================== 原生效果 =====================

/// 过肩摔抓住目标（主包 E 的 `e_grab` 那一 tick）：一段强制位移把它从他身上带到身后，排好每 tick 的飞行和落地后的查看。
fn fling(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    let Some(target) = target_of(&input) else { return };
    let Some(body) = sim.get_entity(target).filter(|e| e.is_alive() && e.is_targetable()).map(|e| e.radius() as f64) else {
        return;
    };
    if cc_immune(sim, target) {
        if let Some(k) = counted("fling") {
            wlog(format!("{} FLING #{target}: immune to crowd control, stays #{k}", head(sim, me)));
        }
        return;
    }
    let (Some(him), Some(at)) = (pos(sim, me), pos(sim, target)) else { return };
    let (dir, reach) = throw_line(him, at, sk(E_BEHIND) as f64, (1.0, 0.0));
    let wall = grid_now(sim).and_then(|g| wall_travel(g, at, dir, reach, body));
    let len = wall.unwrap_or(reach);
    let end = (at.0 + dir.0 * len, at.1 + dir.1 * len);
    sim.entity_remove_buff(target, &n("w_slow"));
    // 强制位移：宿主每 tick 挪它一段，画面上是连着的。不能再上击飞，被击飞的单位不吃强制位移
    let push = fling_push(at, end);
    if let Some((dx, dy, speed, ticks)) = push {
        let mut mv = CcV1::of_kind(CcKindV1::ForceMove, ticks);
        mv.dx = dx;
        mv.dy = dy;
        mv.speed = speed;
        sim.apply_cc(target, &mv);
    }
    sim.entity_remove_buff(target, &n("e_air"));
    sim.add_buff(target, &BuffV1::timed(&n("e_air"), LAND_AT[LAND_AT.len() - 1] + 2));
    let on = InputTargetV1::target(target);
    if push.is_some() {
        record_flight(target, me, sim.tick(), end, dist(at, end) / E_FLY as f64);
        for k in 1..=E_FLY {
            queue(sim, "fly", me, on, k);
        }
    } else {
        clear_flight(target);
    }
    for (i, &k) in LAND_AT.iter().enumerate() {
        let stage = if i + 1 == LAND_AT.len() { "land_last" } else { "land" };
        queue(sim, stage, me, on, k);
    }
    if let Some(k) = counted("fling") {
        let why = if wall.is_some() { format!("a wall after {len:.0}") } else { format!("{len:.0}, no wall") };
        let how = push.map_or("no move".to_string(), |(_, _, sp, t)| format!("forced move {t} ticks x {sp}"));
        wlog(format!("{} FLING #{target} from {} over him at {} to {} ({why}), {how} #{k}", head(sim, me), pt(at), pt(him),
                     pt(end)));
    }
}

/// 飞行中的一 tick：空中经过的胶不算（摘掉减速）。宿主在用强制位移挪它就不管；强制位移没了（被别的控制顶掉、没生效）又离
/// 落点还远，本包自己往落点走一步（位置是对的，这一步画面上不显示）。
fn fly(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    let target = input.target_id;
    if !has_buff(sim, target, &n("e_air")) {
        clear_flight(target);
        return;
    }
    let Some(cur) = sim.get_entity(target).filter(|e| e.is_alive() && e.is_targetable()).map(|e| (e.pos().0 as f64, e.pos().1 as f64))
    else {
        clear_flight(target);
        return;
    };
    sim.entity_remove_buff(target, &n("w_slow"));
    if force_moved(sim, target) {
        return;
    }
    let Some(flight) = lookup_flight(target, me, sim.tick()) else {
        return;
    };
    if !own_step_needed(cur, flight.end, flight.step) {
        return;
    }
    let to = fly_step(cur, flight.end, flight.step);
    sim.entity_set_pos(target, clamp_u(to.0), clamp_u(to.1));
    if let Some(k) = counted("own_step") {
        wlog(format!("{} FLY #{target}: no forced move on it at {}, {:.0} short - stepped to {} itself #{k}", head(sim, me),
                     pt(cur), dist(cur, flight.end), pt(to)));
    }
}

/// 落地后看一眼：身上有粘胶的减速就是落在胶里——禁锢。
fn land_inner(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1, is_last: bool) {
    let target = input.target_id;
    if !has_buff(sim, target, &n("e_air")) || !sim.get_entity(target).is_some_and(|e| e.is_alive()) {
        if is_last {
            clear_flight(target);
        }
        return;
    }
    if has_buff(sim, target, &n("w_slow")) {
        sim.entity_remove_buff(target, &n("e_air"));
        clear_flight(target);
        if cc_immune(sim, target) {
            return;
        }
        sim.apply_cc(target, &CcV1::of_kind(CcKindV1::Bind, E_ROOT as u64));
        let on = InputTargetV1::target(target);
        sim.play_view_effect(&n("e_root"), me, &on, 0, 0, 0);
        sim.play_sfx(&n("e_root"), me, &on);
        if let Some(k) = counted("root") {
            wlog(format!("{} ROOT #{target}: landed in the glue at {} - rooted {E_ROOT} ticks #{k}", head(sim, me),
                         pos(sim, target).map_or("?".into(), pt)));
        }
    } else if is_last {
        sim.entity_remove_buff(target, &n("e_air"));
        clear_flight(target);
        if let Some(k) = counted("miss") {
            wlog(format!("{} MISS #{target}: landed at {}, no glue #{k}", head(sim, me), pos(sim, target).map_or("?".into(), pt)));
        }
    }
}

fn land(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    land_inner(sim, me, input, false);
}

fn land_last(sim: &mut StableSim<'_>, me: usize, input: InputTargetV1) {
    land_inner(sim, me, input, true);
}

struct Step(fn(&mut StableSim<'_>, usize, InputTargetV1));
impl StableEffectType for Step {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        (self.0)(sim, caster, input);
    }
}

// ===================== 注册 =====================

/// Everything this add-on registers, into `module`: its own DLL's (`init`) or league_addons' (all add-ons in one).
pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (Singed: Fling carries the target over him by a forced move, roots in the glue) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_effect(format!("{ID}:fling"), Step(fling));
    module.add_native_effect(format!("{ID}:fly"), Step(fly));
    module.add_native_effect(format!("{ID}:land"), Step(land));
    module.add_native_effect(format!("{ID}:land_last"), Step(land_last));
    host.log(LogLevel::Info, "league_singed loaded (Fling over his shoulder, rooted in the glue).");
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
    fn thrown_over_him_to_behind() {
        // the target to his right, 25000 off: thrown left, 25000 to reach him + E_BEHIND past him
        let (dir, reach) = throw_line((100_000.0, 100_000.0), (125_000.0, 100_000.0), E_BEHIND as f64, (1.0, 0.0));
        assert_eq!(dir, (-1.0, 0.0));
        assert!((reach - (25_000.0 + E_BEHIND as f64)).abs() < 1e-6);
        let end = (125_000.0 + dir.0 * reach, 100_000.0);
        assert!(end.0 < 100_000.0, "lands on his far side");
        // standing on him: the fallback direction
        let (dir, reach) = throw_line((5.0, 5.0), (5.0, 5.0), 1_000.0, (0.0, 1.0));
        assert_eq!((dir, reach), ((0.0, 1.0), 1_000.0));
    }

    #[test]
    fn the_flight_takes_e_fly_steps() {
        let (start, end) = ((0.0, 0.0), (64_000.0, 0.0));
        let step = dist(start, end) / E_FLY as f64;
        let mut cur = start;
        for k in 1..=E_FLY {
            cur = fly_step(cur, end, step);
            if k < E_FLY {
                assert!(cur.0 < end.0, "arrived early at step {k}");
            }
        }
        assert_eq!(cur, end);
    }

    #[test]
    fn the_fling_is_one_forced_move() {
        // 64000 in E_FLY ticks: aimed the whole way, speed x ticks covers it (at most E_FLY too far from rounding up)
        let (dx, dy, speed, ticks) = fling_push((0.0, 0.0), (64_000.0, 0.0)).expect("a move");
        assert_eq!((dx, dy, ticks), (64_000, 0, E_FLY as u64));
        assert_eq!(speed, 4_000);
        let (_, _, speed, ticks) = fling_push((10.0, 20.0), (40_011.0, -30_000.0)).expect("a move");
        let d = dist((10.0, 20.0), (40_011.0, -30_000.0));
        assert!((speed * ticks) as f64 >= d && ((speed * ticks) as f64) < d + E_FLY as f64, "{speed} x {ticks} for {d}");
        // nothing to go: no move
        assert_eq!(fling_push((5.0, 5.0), (5.4, 5.0)), None);
    }

    #[test]
    fn steps_of_its_own_only_when_far_behind() {
        let step = 4_000.0;
        assert!(!own_step_needed((60_000.0, 0.0), (64_000.0, 0.0), step), "one step short: the forced move's tail");
        assert!(!own_step_needed((56_000.0, 0.0), (64_000.0, 0.0), step), "two steps short: still left alone");
        assert!(own_step_needed((40_000.0, 0.0), (64_000.0, 0.0), step), "the forced move stopped halfway");
    }

    #[test]
    fn the_looks_cover_a_glue_period() {
        assert!(LAND_AT[0] > E_FLY);
        assert!(LAND_AT[LAND_AT.len() - 1] - LAND_AT[0] >= W_P);
    }

    #[test]
    fn walls_stop_the_flight() {
        let grids = Grid::builtin();
        let g = &grids[0];
        let to = wall_travel(g, (40_000.0, 480_000.0), (-1.0, 0.0), 60_000.0, 6_000.0).expect("the edge is a wall");
        assert!((to - (40_000.0 - MOBA_BOUNDS.0 - 6_000.0 - WALL_GAP)).abs() <= STEP, "{to}");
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
    fn the_rifts_walls_stop_the_flight() {
        let (block, left) = rift_block(1_300_000.0, 1_300_000.0);
        let g = Grid::rift(Some(&rift_walls(&block)));
        // thrown over him (15000 off) toward a wall of the Rift past 1000000, 40000 behind the target: lands at it
        let at = (left - 40_000.0, 1_300_000.0);
        let (dir, reach) = throw_line((left - 25_000.0, 1_300_000.0), at, E_BEHIND as f64, (1.0, 0.0));
        let to = wall_travel(&g, at, dir, reach, 6_000.0).expect("the Rift's wall");
        assert!((to - (40_000.0 - 6_000.0 - WALL_GAP)).abs() <= STEP, "{to}");
        // past 960000 is open ground on the Rift (the game's own grid called it all wall): the whole flight
        let far = (1_100_000.0, 1_100_000.0);
        assert!(!g.is_wall(far.0, far.1) && Grid::builtin()[0].is_wall(far.0, far.1));
        assert_eq!(wall_travel(&g, far, (1.0, 0.0), 60_000.0, 6_000.0), None);
        // where the game's own 5v5 has a wall (row 3, columns 15-16) the Rift has none
        let cell = (15.5 * CELL, 3.5 * CELL + 20_000.0);
        assert!(wall_travel(&Grid::builtin()[0], cell, (0.0, -1.0), 60_000.0, 6_000.0).is_some());
        assert_eq!(wall_travel(&g, cell, (0.0, -1.0), 60_000.0, 6_000.0), None);
        // no walls file: no wall known inside, only the map's edges
        let open = Grid::rift(None);
        assert_eq!(wall_travel(&open, at, dir, reach, 6_000.0), None);
        assert!(wall_travel(&open, (terrain::RIFT_EXTENT - 20_000.0, 800_000.0), (1.0, 0.0), 60_000.0, 6_000.0).is_some());
    }

    /// 2026-11-28：峡谷上两层。飞的路上碰到真墙才落在墙边，落点在长出来的那一圈外面；只碰到那一圈的照常飞完。
    #[test]
    fn on_the_rift_the_flight_stops_at_rock_not_the_ring_round_it() {
        let (block, left) = rift_block(1_300_000.0, 1_300_000.0);
        let rock = rift_walls(&block);
        let g = Grid::rift_layers(Some(&rock), Some(&rock.padded()));
        let old = Grid::rift(Some(&rock.padded()));
        assert!(g.rock.is_some() && old.rock.is_none());
        let body = 10_000.0;
        // 摔向 40000 外的真墙：身体到墙边才落下，落点站得住；旧的落在那一圈前面，离墙还有一格多
        let at = (left - 40_000.0, 1_300_000.0);
        let (dir, reach) = throw_line((left - 25_000.0, 1_300_000.0), at, E_BEHIND as f64, (1.0, 0.0));
        let to = wall_travel(&g, at, dir, reach, body).expect("the rock");
        assert!((to - (40_000.0 - body - WALL_GAP)).abs() <= STEP && !g.is_wall(at.0 + to, at.1), "{to}");
        let was = wall_travel(&old, at, dir, reach, body).expect("the ring");
        assert!(to - was >= 4_000.0, "{was} -> {to}");
        // 真墙在 58000 外：飞满 45000 身体也碰不到墙。旧的只看那一圈就提前落下，新的整段飞完
        let far = (left - 58_000.0, 1_300_000.0);
        let (dir, reach) = throw_line((left - 43_000.0, 1_300_000.0), far, E_BEHIND as f64, (1.0, 0.0));
        assert!((reach - 45_000.0).abs() < 1.0);
        assert!(wall_travel(&old, far, dir, reach, body).is_some(), "the old grid landed it early");
        assert_eq!(wall_travel(&g, far, dir, reach, body), None);
        // 游戏自己的地图只有一层
        assert!(Grid::builtin().iter().all(|n| n.rock.is_none()));
    }

    /// 峡谷真的墙：开发机设了 `LEAGUE_RIFT_WALLS` 才跑（CI 没有文件，跳过）。每个方向的摔：落在墙边的都碰到了真墙，落点站得住；
    /// 只有一层的旧格子在一路碰不到真墙的地方也提前落下。
    #[test]
    fn on_the_rifts_real_walls_every_wall_landing_is_at_rock() {
        if std::env::var_os(terrain::RIFT_WALLS_ENV).is_none() {
            return;
        }
        let g = Grid::rift_layers(terrain::rift_walls(), terrain::rift_ground());
        let old = Grid::rift(terrain::rift_ground());
        assert!(g.rock.is_some(), "{}", terrain::rift_status());
        // 贴身抓住（中间 15000）再飞到他身后 E_BEHIND
        let (reach, body) = (15_000.0 + E_BEHIND as f64, 10_000.0);
        let (mut new_n, mut old_n, mut old_only) = (0, 0, 0);
        let mut y = 20_000.0;
        while y < terrain::RIFT_EXTENT {
            let mut x = 20_000.0;
            while x < terrain::RIFT_EXTENT {
                if !g.is_wall(x, y) {
                    for k in 0..16 {
                        let a = k as f64 * std::f64::consts::TAU / 16.0;
                        let d = (a.cos(), a.sin());
                        let new = wall_travel(&g, (x, y), d, reach, body);
                        let was = wall_travel(&old, (x, y), d, reach, body);
                        if let Some(len) = new {
                            new_n += 1;
                            let stop = (x + d.0 * len, y + d.1 * len);
                            assert!(!g.is_wall(stop.0, stop.1), "({x},{y}) {d:?}: lands in the ring at {stop:?}");
                            assert!(was.is_some(), "({x},{y}) {d:?}: the old grid saw no wall");
                        }
                        if was.is_some() {
                            old_n += 1;
                            old_only += new.is_none() as usize;
                        }
                    }
                }
                x += 40_000.0;
            }
            y += 40_000.0;
        }
        assert!(new_n > 300 && old_only * 10 > old_n, "{new_n} wall landings now, {old_n} before ({old_only} without rock)");
    }

    #[test]
    fn names_fit_a_buff() {
        for s in ["e_air", "w_slow", "e_root"] {
            assert!(n(s).len() <= BUFF_NAME_CAP);
        }
    }

    #[test]
    fn wall_travel_allows_flinging_inward_from_map_border() {
        let g = &Grid::builtin()[0];
        let body = 6_000.0;
        // Target standing slightly past MOBA_BOUNDS.3 (932_000), flung inward toward open lane: should NOT stop at 0!
        let at = (703_624.0, 941_385.0);
        let him = (680_482.0, 906_003.0);
        let (dir, reach) = throw_line(him, at, E_BEHIND as f64, (0.0, -1.0));
        assert_eq!(wall_travel(g, at, dir, reach, body), None);
        // Same spot flung outward further past the map edge: still stopped at 0.
        assert_eq!(wall_travel(g, at, (0.0, 1.0), reach, body), Some(0.0));
    }

    #[test]
    fn flight_state_roundtrips_and_expires() {
        clear_flight(42);
        record_flight(42, 7, 1000, (123_456.0, 654_321.0), 4000.0);
        let f = lookup_flight(42, 7, 1010).expect("active flight");
        assert_eq!(f.end, (123_456.0, 654_321.0));
        assert_eq!(f.step, 4000.0);
        // Wrong caster or stale / rewound tick (new match) returns None.
        assert!(lookup_flight(42, 8, 1010).is_none());
        assert!(lookup_flight(42, 7, 999).is_none());
        assert!(lookup_flight(42, 7, 1030).is_none());
        clear_flight(42);
        assert!(lookup_flight(42, 7, 1010).is_none());
    }

    #[test]
    fn the_copy_uses_the_native_and_the_numbers() {
        let copy = include_str!("../override/league_singed.data_champion");
        assert!(copy.contains("league_singed:fling"), "the copy never uses league_singed:fling");
        assert!(!copy.contains("\"type\": \"Pull\""), "the copy still pulls in data");
        assert!(!copy.contains("\"type\": \"Bind\""), "the copy still roots in data");
        assert!(copy.contains("\"name\": \"league_singed_w_slow\""), "the glue's slow is not league_singed_w_slow");
        assert!(copy.contains(&format!("\"period\": {W_P},")), "the glue's period is not {W_P}");
        assert!(copy.contains("\"range\": 28000,"), "Fling range is not 28000");
        assert!(!copy.contains("\"casting_target\": \"EnemyWithoutTower\""), "Fling still targets minions");
    }
}
