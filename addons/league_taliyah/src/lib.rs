//! 塔莉垭扩展包（用户 2026-10-24：「技能对了，继续接入（音效、文字、注册、扩展包）」）：墙幔立起的墙是真的地形。
//!
//! 主包是纯数据：数据造不出挡路的东西，墙幔的竖墙和横墙都只是一片区域，碰到的敌人减速 `r_slow`%（卡在墙边），竖墙
//! 立起时站在上面的被拖到她那一侧。`mod.override_info` 把主包的塔莉垭换成 `override/` 里的副本（tools/kit/build_taliyah.py
//! 的 native=1）：数据和主包一样，只是墙不再减速（区域还在，只当本包找墙的位置用），立墙时多挂两个标记，`passive` 挂本包的
//! `league_taliyah:wall`：
//!
//! - **竖墙**（目标近、或她已在打架）：她身上新出现 `league_taliyah_wall_up` 的那一 tick，带 `league_taliyah_aim` 的敌方英雄
//!   （墙幔的目标）站的地方就是墙心（数据的 `r_mark` 1 tick 落在它脚下，墙从那里立起）。竖着的长方形，宽 `r_w`、高 `r_h`，
//!   立 `r_t` tick；立起时站在墙上的单位推到她那一侧（主包的拖出一样）。
//! - **横墙**（骑墙）：她身上新出现 `league_taliyah_lay_up` 的那一 tick，数据从她脚下朝带 `aim` 的目标射出 `r_n` 根看不见的线，
//!   第 k 根飞 k×`r_seg` 停下，在那里铺一段 `r_seg`×`r_w` 的横墙。本包按她和目标的位置算出每一段的落点和到达的 tick，
//!   再对到她那几 tick 新放出、停着不动的区域上（线停在哪由引擎定，最多多飞一 tick 的 `r_lay_speed`）；对不上的到点就按算的
//!   位置立。每段立 `r_t` tick；铺下时压在上面的单位推到离得近的那一侧（上或下）。
//! - **挡路**：墙立着时，每个单位（英雄、小兵、野怪、召唤物，两边都算，她自己也算）的中心一进墙（长方形四边各加单位半径），
//!   就退回上一 tick 的位置，但保留顺着墙走的那一半（竖墙保留上下、横墙保留左右），绕着墙走不会被粘住。她骑墙
//!   （`league_taliyah_riding`）时不挡她：她站在墙顶上；跳下来那一 tick 她还在墙上，就推到近的一侧。
//!   0.2.2（11-03 夜里的日志：正对着墙走的单位每 tick 被放回原处，小兵在同一个坐标站了 281 tick，布隆、洛这些队友也一样）：
//!   挡了 `STALL_T` tick 没挪动，就顺着墙往近的那头挪（[`unstick`]），过了墙头它自己就绕过去；`HOLD` 一个单位一块墙只记一行
//!   （墙倒的时候：挡了几 tick、顺着墙挪了几 tick），以前每 tick 一行。
//!
//! - **她死了墙照挡**（0.2.5，用户 2026-11-07：「岩雀的墙卡不住人」）：死了的英雄的被动不运行，墙的画面还立着、挡人却停了。
//!   她死时有墙立着，墙交给排在她身上的原生效果 `league_taliyah:pulse`（死了也照跑），每 tick 挡一次，墙都倒了为止；日志
//!   `DEAD`（交出去几块墙）、`PULSE`（替她挡了几 tick）。
//!
//! - **两张 5v5 地图**（2026-11-10，用户：「要同时兼容原版地图和这个地图」）：墙不读地图的墙，两张地图上一样挡人；只有顺着墙
//!   挪人（[`step_off_in`]）不出地图，地图的边长按这一局的地图（game_places 从塔和水晶看出来：游戏自己的 960000，Rin 的召唤师
//!   峡谷 α 1614545）——以前一律夹到 960000，峡谷远的那一半被挡的单位会被挪到地图中间。
//!
//! 数字从英雄数据的 `passive.params` 来（`make_override.py` 从参数表 P 写进去）。状态都在被动自己身上（每局一份）。
//! - **脱战骑石头**（0.2.0，[`view`]）：没在打架时把移动动画 `run`（用脚跑）换成 `surf`（冲浪），打起来换回来。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_taliyah.log`，每次启动游戏重写。

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use game_places::terrain::{self as places, Map};
use mod_api_stable::*;

pub mod surf;
pub mod view;
/// The game's own wall grids (league_camille_wall's, one file for every add-on that reads them).
#[path = "../../league_camille_wall/src/maps.rs"]
pub mod maps;

const ID: &str = "league_taliyah";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_taliyah") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 单位半径读不到时用的值。
pub const BODY: u64 = 6000;
/// 横墙一段到点后最多再等这么多 tick 对区域，过了就按算的位置立。
pub const LATE: usize = 3;
/// 两个投射物位置这么近算同一处。
pub const SAME: u64 = 200;
/// 被墙挡住（往墙里走）这么多 tick 就顺着墙挪（0.2.2，[`unstick`]）：往它自己顺着墙挪的那个方向，挪得不到 `STALL_MOVE` 就往近的那头。
pub const STALL_T: usize = 20;
pub const STALL_MOVE: u64 = 1_000;
/// 数满 `STALL_T` tick 时它自己顺着墙走了这么远（这一阵平均每 tick 走了它一步的一半以上，`step` 夹在 `STEP_MIN`..`STEP_MAX`）：
/// 它在绕，不用帮，从这里重数（0.2.6）。
pub fn going(step: u64) -> f64 {
    ((STALL_T as u64 - 1) * step.clamp(STEP_MIN, STEP_MAX)) as f64 / 2.0
}
/// 顺着墙挪时每 tick 挪它自己想走的那么远，夹在这两个数之间。
pub const STEP_MIN: u64 = 300;
pub const STEP_MAX: u64 = 2_000;
/// 顺着墙挪不动时（卡在台阶的角里）再往墙外挪最多这么多个 step（0.2.3，[`unstick`]）。
pub const OFF_STEPS: u64 = 2;
/// 离所有的墙都这么远（墙的四边各加单位半径再加这么多）才算离开了墙，被挡的账（[`Stall`]）才清（0.2.6，[`walls_tick`]）：
/// 比 [`unstick`] 一次能把它挪离墙面的（顺着墙一步、往外 `OFF_STEPS` 步）远。
pub const CLEAR: u64 = (OFF_STEPS + 2) * STEP_MAX;
/// 横墙相邻两段的墙心相距不超过半宽的这么多倍就是同一道墙（铺下时相距一段 = 2 个半宽）。
pub const LINK_HW: u64 = 3;
/// 游戏自己的 5v5 地图的边长（坐标 0..MAP）；峡谷的是 1614545（[`map_side`]，[`Blocker`] 记着这一局的）。
const MAP: u64 = 960_000;

fn sn(x: &str) -> String {
    format!("{ID}_{x}")
}

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_TALIYAH_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_taliyah.log");
        }
    }
    PathBuf::from("league_taliyah.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

pub fn wlog(msg: impl AsRef<str>) {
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

fn close_log() {
    *LOG_FILE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

const LOG_FIRST: usize = 40;
const LOG_EVERY: usize = 50;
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
    sim.get_entity(id).and_then(|e| e.name()).map_or_else(|| format!("#{id}"), |n| format!("{n}#{id}"))
}

// ===================== 参数 =====================

/// 主包参数表 P 里本包用到的数字（`passive.params`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    /// 墙立多久（tick）。
    pub r_t: usize,
    /// 竖墙的宽、高；横墙一段的高是 `r_w`。
    pub r_w: u64,
    pub r_h: u64,
    /// 横墙一段的长（也是相邻两段的间距）、几段、铺墙的线飞多快。
    pub r_seg: u64,
    pub r_n: usize,
    pub r_lay_speed: u64,
}

impl Default for Params {
    fn default() -> Self {
        Params { r_t: 300, r_w: 12000, r_h: 120000, r_seg: 26000, r_n: 6, r_lay_speed: 8000 }
    }
}

/// `{"r_t":300,...}` -> 参数；缺的键用默认值，认不得的键忽略。
pub fn parse_params(json: &str) -> Params {
    let mut p = Params::default();
    let body = json.trim().trim_start_matches('{').trim_end_matches('}');
    for pair in body.split(',') {
        let Some((k, v)) = pair.split_once(':') else { continue };
        let k = k.trim().trim_matches('"');
        let Ok(v) = v.trim().parse::<u64>() else { continue };
        match k {
            "r_t" => p.r_t = v as usize,
            "r_w" => p.r_w = v,
            "r_h" => p.r_h = v,
            "r_seg" => p.r_seg = v,
            "r_n" => p.r_n = v as usize,
            "r_lay_speed" => p.r_lay_speed = v,
            _ => {}
        }
    }
    p
}

// ===================== 计算（单元测试用） =====================

/// 墙的朝向：竖墙把压在上面的推到她那一侧（`left`：她在墙左边），横墙推到近的上下一侧。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Upright { left: bool },
    Flat,
}

/// 一块墙：中心、半宽、半高、拆掉的 tick、朝向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wall {
    pub x: u64,
    pub y: u64,
    pub hw: u64,
    pub hh: u64,
    pub until: usize,
    pub side: Side,
}

impl Wall {
    pub fn upright(p: &Params, (x, y): (u64, u64), left: bool, until: usize) -> Wall {
        Wall { x, y, hw: p.r_w / 2, hh: p.r_h / 2, until, side: Side::Upright { left } }
    }

    pub fn flat(p: &Params, (x, y): (u64, u64), until: usize) -> Wall {
        Wall { x, y, hw: p.r_seg / 2, hh: p.r_w / 2, until, side: Side::Flat }
    }

    /// Stretch along cast axis `(ux, uy)`: expands the box along the wall's travel axis so North/South or diagonal
    /// ride walls have zero gaps between consecutive `r_seg` stretches.
    pub fn flat_along(p: &Params, (x, y): (u64, u64), ux: f64, uy: f64, until: usize) -> Wall {
        let seg = p.r_seg as f64 / 2.0;
        let thick = p.r_w as f64 / 2.0;
        let hw = (seg * ux.abs()).max(thick).ceil() as u64;
        let hh = (seg * uy.abs()).max(thick).ceil() as u64;
        Wall { x, y, hw, hh, until, side: Side::Flat }
    }
}

/// 单位中心在墙里（长方形四边各加单位半径）。
pub fn inside(w: &Wall, (x, y): (u64, u64), r: u64) -> bool {
    x.abs_diff(w.x) < w.hw + r && y.abs_diff(w.y) < w.hh + r
}

fn clear(walls: &[Wall], q: (u64, u64), r: u64) -> bool {
    !walls.iter().any(|w| inside(w, q, r))
}

/// 压在墙上的单位推出去：竖墙推到她那一侧（只改 x），横墙推到较薄轴的近侧（水平墙改 y，垂直延伸墙改 x）。
pub fn push_out(w: &Wall, (x, y): (u64, u64), r: u64) -> (u64, u64) {
    match w.side {
        Side::Upright { left } => {
            let edge = w.hw + r + 1;
            (if left { w.x.saturating_sub(edge) } else { w.x + edge }, y)
        }
        Side::Flat => {
            if w.hh > w.hw {
                let edge = w.hw + r + 1;
                (if x < w.x { w.x.saturating_sub(edge) } else { w.x + edge }, y)
            } else {
                let edge = w.hh + r + 1;
                (x, if y < w.y { w.y.saturating_sub(edge) } else { w.y + edge })
            }
        }
    }
}

pub fn hold(walls: &[Wall], last: Option<(u64, u64)>, now: (u64, u64), r: u64) -> Option<(u64, u64)> {
    let w = walls.iter().find(|w| inside(w, now, r))?;
    if let Some(l) = last.filter(|&l| clear(walls, l, r)) {
        let slide = match w.side {
            Side::Upright { .. } => (l.0, now.1),
            Side::Flat if w.hh > w.hw => (l.0, now.1),
            Side::Flat => (now.0, l.1),
        };
        return Some(if clear(walls, slide, r) { slide } else { l });
    }
    let mut q = push_out(w, now, r);
    for _ in 0..walls.len() {
        match walls.iter().find(|w| inside(w, q, r)) {
            Some(w) => q = push_out(w, q, r),
            None => break,
        }
    }
    if clear(walls, q, r) {
        return Some(q);
    }
    push_clear(walls, now, r)
}

/// 一个被墙挡住的单位（0.2.2）：这次从哪开始数（`at`）、往墙里走了几 tick（`ticks`）、正在顺着墙挪的方向（`dir`：true 往这道墙
/// [`line_of`] 的 b 头，x 大的那头，x 一样时 y 大的那头）。0.2.6：账一直记到它离开所有的墙（`CLEAR`），重数过几次、为什么：
/// `clear` 离开了墙，`along` 数满时它自己顺着墙走了 [`going`] 以上。她同时只有一道墙（R 冷却 4200 tick、墙立 300 tick），
/// 按单位记就是按（单位, 墙）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stall {
    pub at: (u64, u64),
    pub ticks: usize,
    pub dir: Option<bool>,
    pub clear: usize,
    pub along: usize,
}

type F2 = (f64, f64);

fn fdist(a: F2, b: F2) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn unit(a: F2, b: F2) -> F2 {
    let d = fdist(a, b);
    if d < 1.0 { (1.0, 0.0) } else { ((b.0 - a.0) / d, (b.1 - a.1) / d) }
}

/// 一道墙的两头（0.2.3）：横墙的几段是一次铺下的台阶，相邻段的墙心相距不超过 `LINK_HW` 个半宽的连成一道，两头是相距最远的
/// 两个墙心各往外半段（a 是 x 小的那头，x 一样时 y 小的）；只有一段就是它的左右两头；竖墙自成一道，两头是它的上下两头。
/// 0.2.2 只顺着挡住它的那一段挪：台阶里一段的两头都被相邻的段堵着，单位在角里来回（11-04 的日志：43 次 HOLD 里 5 次超过 150 tick，
/// 她自己 235 tick 只挪了 12 tick）。
pub fn line_of(walls: &[Wall], w: &Wall) -> (F2, F2) {
    if let Side::Upright { .. } = w.side {
        return ((w.x as f64, w.y.saturating_sub(w.hh) as f64), (w.x as f64, w.y.saturating_add(w.hh) as f64));
    }
    let c = |w: &Wall| (w.x as f64, w.y as f64);
    let link = (LINK_HW * w.hw.max(w.hh)) as f64;
    let mut group = vec![c(w)];
    let mut grew = true;
    while grew {
        grew = false;
        for o in walls.iter().filter(|o| o.side == Side::Flat) {
            let q = c(o);
            if !group.contains(&q) && group.iter().any(|&g| fdist(g, q) <= link) {
                group.push(q);
                grew = true;
            }
        }
    }
    let mut ends = (group[0], group[0]);
    for &a in &group {
        for &b in &group {
            if fdist(a, b) > fdist(ends.0, ends.1) {
                ends = (a, b);
            }
        }
    }
    let (mut a, mut b) = ends;
    if a == b {
        a = (a.0 - w.hw as f64, a.1);
        b = (b.0 + w.hw as f64, b.1);
    }
    if (a.0, a.1) > (b.0, b.1) {
        std::mem::swap(&mut a, &mut b);
    }
    let (d, half) = (unit(a, b), w.hw.max(w.hh) as f64);
    ((a.0 - d.0 * half, a.1 - d.1 * half), (b.0 + d.0 * half, b.1 + d.1 * half))
}

/// 从 `a` 到 `b` 顺着这道墙走了多远（往 b 头为正）。
pub fn along(line: &(F2, F2), a: (u64, u64), b: (u64, u64)) -> f64 {
    let d = unit(line.0, line.1);
    (b.0 as f64 - a.0 as f64) * d.0 + (b.1 as f64 - a.1 as f64) * d.1
}

/// 这道墙离 `p` 近的那一头：true = b 头（投到墙线上过了一半）。
pub fn nearer_end(line: &(F2, F2), p: (u64, u64)) -> bool {
    let d = unit(line.0, line.1);
    let t = (p.0 as f64 - line.0 .0) * d.0 + (p.1 as f64 - line.0 .1) * d.1;
    t * 2.0 >= fdist(line.0, line.1)
}

/// 顺着这道墙挪 `step`（`plus` 往 b 头），再往 `p` 这一侧、离开墙的方向挪 `off` 个 `step`；不出游戏自己的地图（[`step_off_in`]）。
pub fn step_off(line: &(F2, F2), p: (u64, u64), plus: bool, step: u64, off: u64) -> (u64, u64) {
    step_off_in(line, p, plus, step, off, MAP)
}

/// [`step_off`]，不出边长 `side` 的地图（游戏自己的 [`MAP`]，峡谷 1614545：[`map_side`]）。
pub fn step_off_in(line: &(F2, F2), p: (u64, u64), plus: bool, step: u64, off: u64, side: u64) -> (u64, u64) {
    let d = unit(line.0, line.1);
    let (px, py) = (p.0 as f64, p.1 as f64);
    let cross = (px - line.0 .0) * d.1 - (py - line.0 .1) * d.0;
    let n = if cross > 0.0 { (d.1, -d.0) } else { (-d.1, d.0) };
    let (sg, k) = (if plus { 1.0 } else { -1.0 }, step as f64 * off as f64);
    let x = px + sg * d.0 * step as f64 + n.0 * k;
    let y = py + sg * d.1 * step as f64 + n.1 * k;
    let clampf = |v: f64| v.round().clamp(0.0, (side.max(1) - 1) as f64) as u64;
    (clampf(x), clampf(y))
}

/// 被挡住的单位这一 tick 在哪（0.2.2）：`held` 是 [`hold`] 把它放回的地方，`tried` 是它想走到的地方（在墙里），`step` 是它这一
/// tick 想走多远。墙不是引擎的地形，单位的寻路不知道它，正对着墙走的单位只剩「顺着墙的那一半」= 0，每 tick 被放回原处：
/// 11-03 夜里的日志，墙立 300 tick，小兵在同一个坐标站了 281 tick，布隆 227、洛 212、赵信 205、永恩 202（队友也一样）。
/// 现在挡了 `STALL_T` tick，就每 tick 顺着整道墙（[`line_of`]，0.2.3：台阶状的横墙算一道）挪：往它自己这一阵顺着墙挪的方向，
/// 挪得不到 `STALL_MOVE` 就往近的那头；挪不过去就先往墙外错开最多 `OFF_STEPS` 步再挪、再不行换另一头；挪过墙头它自己就绕过去了；
/// 挪着的时候不再等。
/// 0.2.6（11-08 的日志：235 次 HOLD 里 45 次超过 100 tick，只有 8 次顺着墙挪了一半以上，夏亚 274 tick 只挪 13、她自己 247 只挪 18）：
/// 以前被放回的地方挪出 `STALL_MOVE`（1000，一步都不到）就从头数，挡人的那一段每个被推的 tick、每个没往墙里走的 tick 也把账删了，
/// 数满 20 tick 的很少。现在账记到它离开所有的墙（[`walls_tick`]）；数满时它自己顺着墙走了 [`going`] 以上（在绕）才从这里重数。
/// 挪的时候不出游戏自己的地图（[`unstick_in`]）。
pub fn unstick(walls: &[Wall], s: &mut Stall, held: (u64, u64), tried: (u64, u64), r: u64, step: u64) -> (u64, u64) {
    unstick_in(walls, s, held, tried, r, step, MAP)
}

/// [`unstick`]，顺着墙挪的时候不出边长 `side` 的地图（[`map_side`]）。
pub fn unstick_in(walls: &[Wall], s: &mut Stall, held: (u64, u64), tried: (u64, u64), r: u64, step: u64, side: u64) -> (u64, u64) {
    let Some(w) = walls.iter().find(|w| inside(w, tried, r)) else { return held };
    let line = line_of(walls, w);
    if s.dir.is_none() {
        if s.ticks == 0 {
            // the first tick held (or the first after a restart): the count starts here
            s.at = held;
        }
        s.ticks += 1;
        if s.ticks < STALL_T {
            return held;
        }
        let drift = along(&line, s.at, held);
        if drift.abs() >= going(step) {
            // walking along the wall on its own: it gets round by itself, count again from here
            s.ticks = 0;
            s.along += 1;
            return held;
        }
        // the way it has been sliding (never against it), else the nearer end
        s.dir = Some(if drift.abs() > STALL_MOVE as f64 { drift > 0.0 } else { nearer_end(&line, held) });
    }
    let step = step.clamp(STEP_MIN, STEP_MAX);
    let d = s.dir.unwrap_or(true);
    for plus in [d, !d] {
        for off in 0..=OFF_STEPS {
            let q = step_off_in(&line, held, plus, step, off, side);
            if q != held && clear(walls, q, r) {
                s.dir = Some(plus);
                return q;
            }
        }
    }
    held
}

/// 墙对一个单位这一 tick 做了什么（[`walls_tick`]）：它该在哪（None：不用动）、是往墙里走被挡（不是被推）、[`unstick`] 挪了它。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moved {
    pub to: Option<(u64, u64)>,
    pub held: bool,
    pub stepped: bool,
}

/// 一个单位这一 tick 碰到墙（挡人那一段的单位部分，0.2.6 拿出来测）：`last` 它上一 tick 在哪，`now` 它这一 tick 走到哪，
/// `stalls` 被挡的账（按单位）。往墙里走：[`hold`] 放回、[`unstick`] 数着挪；墙立起压着它：推出去。账一直留着（被推、某一 tick
/// 没往墙里走都不删），直到它这一 tick 落脚的地方离所有的墙都在 `CLEAR` 外，才重数（`clear` 加一）。游戏自己的地图（[`walls_tick_in`]）。
pub fn walls_tick(walls: &[Wall], stalls: &mut HashMap<usize, Stall>, id: usize, last: Option<(u64, u64)>, now: (u64, u64),
                  r: u64) -> Moved {
    walls_tick_in(walls, stalls, id, last, now, r, MAP)
}

/// [`walls_tick`] 在边长 `side` 的地图上（顺着墙挪不出这张地图：[`map_side`]）。
pub fn walls_tick_in(walls: &[Wall], stalls: &mut HashMap<usize, Stall>, id: usize, last: Option<(u64, u64)>, now: (u64, u64),
                     r: u64, side: u64) -> Moved {
    let mut out = Moved::default();
    if let Some(q) = hold(walls, last, now, r) {
        out.held = last.is_some_and(|l| clear(walls, l, r));
        let mut to = q;
        if out.held {
            // walking into the wall: held, and stepped along it after STALL_T ticks
            let step = last.map_or(0, |l| l.0.abs_diff(now.0).max(l.1.abs_diff(now.1)));
            to = unstick_in(walls, stalls.entry(id).or_default(), q, now, r, step, side);
            out.stepped = to != q;
        }
        out.to = Some(to);
    }
    let at = out.to.unwrap_or(now);
    if let Some(s) = stalls.get_mut(&id) {
        if (s.ticks > 0 || s.dir.is_some()) && walls.iter().all(|w| !inside(w, at, r + CLEAR)) {
            s.ticks = 0;
            s.dir = None;
            s.clear += 1;
        }
    }
    out
}

/// 出口找几层（从一块墙出来又进了另一块，再从那块出）。
pub const PUSH_DEPTH: usize = 3;

/// 单位在 `q`、压在墙 `w` 上时能从哪出去：竖墙只往她那一侧，横墙上下两边和两头。
fn exits(w: &Wall, q: (u64, u64), r: u64) -> Vec<(u64, u64)> {
    match w.side {
        Side::Upright { .. } => vec![push_out(w, q, r)],
        Side::Flat => {
            let (ey, ex) = (w.hh + r + 1, w.hw + r + 1);
            vec![(q.0, w.y.saturating_sub(ey)), (q.0, w.y + ey), (w.x.saturating_sub(ex), q.1), (w.x + ex, q.1)]
        }
    }
}

/// 推出所有墙：一段横墙往上推正好进了叠在上面的另一段、再推回来，照 `push_out` 一块块推会在两段之间来回（0.2.x，11-02 的
/// 日志：小兵、阿兹尔、她自己被这样每 tick 推一次，一面墙推了几千次）。这里在压着它的墙的出口里找离 `now` 最近的空地，出口
/// 还在别的墙里就从那块接着找，最多 `PUSH_DEPTH` 层；都不行就不推（None）。
pub fn push_clear(walls: &[Wall], now: (u64, u64), r: u64) -> Option<(u64, u64)> {
    let d2 = |q: (u64, u64)| (q.0 as f64 - now.0 as f64).powi(2) + (q.1 as f64 - now.1 as f64).powi(2);
    let mut frontier = vec![now];
    for _ in 0..PUSH_DEPTH {
        let mut best: Option<(u64, u64)> = None;
        let mut next = Vec::new();
        for &q in &frontier {
            for w in walls.iter().filter(|w| inside(w, q, r)) {
                for e in exits(w, q, r) {
                    if clear(walls, e, r) {
                        if best.is_none_or(|b| d2(e) < d2(b)) {
                            best = Some(e);
                        }
                    } else if !next.contains(&e) {
                        next.push(e);
                    }
                }
            }
        }
        if best.is_some() {
            return best;
        }
        next.truncate(64);
        frontier = next;
    }
    None
}

/// 这些 buff 里无视地形的那个（`ignore_wall`）的名字：英雄联盟里英雄造的墙也是地形，斯卡纳的以绪塔尔冲击、凯隐的掠影步这类
/// 无视地形的位移穿得过去（2026-11-12，用户：「我们的蝎子能穿墙吗」「不能的话就改 联盟的可以穿墙」）。
pub fn ghost_of(buffs: impl IntoIterator<Item = BuffV1>) -> Option<String> {
    buffs.into_iter().find(|b| b.ignore_wall).map(|b| b.name().to_string())
}

/// 横墙第 k 段算出来的墙心：从她脚下朝目标 k×`r_seg`（目标就在她脚下时朝右）。
pub fn stretch_at(p: &Params, from: (u64, u64), to: (u64, u64), k: usize) -> (u64, u64) {
    let (dx, dy) = (to.0 as f64 - from.0 as f64, to.1 as f64 - from.1 as f64);
    let len = (dx * dx + dy * dy).sqrt();
    let (ux, uy) = if len < 1.0 { (1.0, 0.0) } else { (dx / len, dy / len) };
    let d = (k as u64 * p.r_seg) as f64;
    ((from.0 as f64 + ux * d).max(0.0).round() as u64, (from.1 as f64 + uy * d).max(0.0).round() as u64)
}

/// 横墙第 k 段铺下的 tick（线从 `from` tick 起飞，每 tick 飞 `r_lay_speed`，铺下那 tick 区域才列出来）。
pub fn stretch_due(p: &Params, from: usize, k: usize) -> usize {
    from + (k as u64 * p.r_seg).div_ceil(p.r_lay_speed.max(1)) as usize + 1
}

fn near(a: (u64, u64), b: (u64, u64), d: u64) -> bool {
    a.0.abs_diff(b.0) <= d && a.1.abs_diff(b.1) <= d
}

/// 她新放出、停着不动的区域：这一 tick 和上一 tick 都在同一处，而且那里比铺墙前多了。
pub fn settled(base: &[(u64, u64)], prev: &[(u64, u64)], now: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let count = |list: &[(u64, u64)], q: (u64, u64)| list.iter().filter(|&&o| near(o, q, SAME)).count();
    let mut out: Vec<(u64, u64)> = Vec::new();
    for &q in now {
        if count(prev, q) > 0 && count(now, q) > count(base, q) && !out.iter().any(|&o| near(o, q, SAME)) {
            out.push(q);
        }
    }
    out
}

/// 对区域：离算出来的墙心 `tol` 以内、还没被别的段用掉的里面最近的一个。
pub fn snap(pred: (u64, u64), found: &[(u64, u64)], taken: &[(u64, u64)], tol: u64) -> Option<(u64, u64)> {
    found
        .iter()
        .copied()
        .filter(|&q| near(q, pred, tol) && !taken.iter().any(|&t| near(t, q, SAME)))
        .min_by_key(|&q| q.0.abs_diff(pred.0).max(q.1.abs_diff(pred.1)))
}

// ===================== 被动 =====================

fn has(sim: &StableSim<'_>, id: usize, name: &str) -> bool {
    sim.get_entity(id).is_some_and(|e| e.any_buff(|b| b.name() == name))
}

/// 横墙还没铺下的一段：第几段、算出来的墙心、铺墙方向单位向量、该铺下的 tick。
#[derive(Clone, Copy, Debug)]
struct Pending {
    k: usize,
    at: (u64, u64),
    dir: (f64, f64),
    due: usize,
}

#[derive(Clone, Default)]
struct Weave {
    p: Params,
    me: usize,
    /// 这份模拟的编号（0.2.5，照 league_azir）：她第一次出生时取一个，她死后立着的墙按（编号, 她）交给 [`Pulse`]。
    /// 服务器的两份预演并排跑，种子、比赛、单位编号都一样，只靠它分开。
    sim: u64,
    had_wall_up: bool,
    had_lay_up: bool,
    /// 上一 tick 她的投射物在哪、铺横墙那一 tick 之前她的投射物在哪。
    prev_proj: Vec<(u64, u64)>,
    base: Vec<(u64, u64)>,
    pending: Vec<Pending>,
    /// 这次横墙已经对上的区域（别的段不再用）。
    taken: Vec<(u64, u64)>,
    /// 立着的墙和挡人的账。
    b: Blocker,
    /// 浮石冲贴着地形加速（0.2.8，[`surf`]）。
    rock: surf::Rock,
}

/// 立着的墙和挡人要记的东西（0.2.5 单独拿出来：她死了，[`Pulse`] 接着用它挡人）。
#[derive(Clone, Default)]
struct Blocker {
    walls: Vec<Wall>,
    /// 墙立着时每个单位上一 tick 的位置。
    last_pos: HashMap<usize, (u64, u64)>,
    /// 被挡住的单位（`unstick`）。
    stalls: HashMap<usize, Stall>,
    /// (单位, 墙心) -> 这块墙挡了它几 tick、其中顺着墙挪了几 tick、它是谁这边的；墙倒了每个单位记一行 HOLD。
    held: HashMap<(usize, (u64, u64)), Held>,
    /// 这一局的地图边长（[`map_side`]；0：她的被动还没看，按游戏自己的地图）：顺着墙挪人不出这张地图。
    side: u64,
}

impl Blocker {
    /// 收回 [`Pulse`] 替她挡着的墙（她又活了：同一个单位复活）。
    fn take_back(&mut self, o: Blocker) {
        self.walls.extend(o.walls);
        self.last_pos.extend(o.last_pos);
        self.stalls.extend(o.stalls);
        self.held.extend(o.held);
        if self.side == 0 {
            self.side = o.side;
        }
    }

    /// 这一局的地图边长（没看过：游戏自己的地图 [`MAP`]）。
    fn side(&self) -> u64 {
        if self.side == 0 { MAP } else { self.side }
    }
}

/// 日志里写过峡谷那一行（每次启动一次）。
static RIFT_SAID: AtomicBool = AtomicBool::new(false);

/// 这一局的 5v5 地图的边长（game_places 从塔和水晶看出来：游戏自己的 [`MAP`]，峡谷 1614545）；第一次碰到峡谷时在日志里记一行。
fn map_side(sim: &StableSim<'_>) -> u64 {
    match places::map_of_sim(sim) {
        Map::Native => MAP,
        Map::Rift => {
            if !RIFT_SAID.swap(true, Ordering::Relaxed) {
                wlog(format!("== Rift: Weaver's Wall blocks as on the game's own map (it reads no map walls); a unit stepped along \
                              it stays inside the Rift's {:.0} square; {} ==", Map::Rift.extent(), places::rift_status()));
            }
            Map::Rift.extent() as u64
        }
    }
}

/// 一块墙挡一个单位的账（0.2.2：一个单位一块墙一行 HOLD，0.2.1 每 tick 一行——11-03 夜里 253 行、计数到 #10650）。
#[derive(Clone, Copy, Debug, Default)]
struct Held {
    ticks: usize,
    stepped: usize,
    side: &'static str,
}

impl Weave {
    /// 墙幔的目标：带 `aim` 的敌方英雄（不止一个就取离她近的）。
    fn target(&self, sim: &StableSim<'_>, me: (u64, u64), team: usize) -> Option<(usize, (u64, u64))> {
        let aim = sn("aim");
        (0..sim.entity_count())
            .filter_map(|i| sim.entity_at(i))
            .filter(|e| e.is_alive() && e.team() != team && matches!(e.kind(), Some(EntityKindV1::Champion)))
            .filter(|e| e.any_buff(|b| b.name() == aim))
            .map(|e| (e.id(), e.pos()))
            .min_by_key(|&(_, q)| q.0.abs_diff(me.0).max(q.1.abs_diff(me.1)))
    }

    fn watch(&mut self, sim: &mut StableSim<'_>, me: usize, now: usize) {
        let mine: Vec<(u64, u64)> = (0..sim.projectile_count())
            .filter_map(|i| sim.projectile_at(i))
            .filter(|q| q.caster_id == me && !q.is_end)
            .map(|q| (q.x, q.y))
            .collect();
        let (me_pos, team) = sim.get_entity(me).map_or(((0, 0), 0), |e| (e.pos(), e.team()));
        let p = self.p;

        let wall_up = has(sim, me, &sn("wall_up"));
        if wall_up && !self.had_wall_up {
            match self.target(sim, me_pos, team) {
                Some((t, at)) => {
                    let left = me_pos.0 < at.0;
                    self.b.walls.push(Wall::upright(&p, at, left, now + p.r_t + 1));
                    if let Some(k) = counted("upright") {
                        wlog(format!("{} UPRIGHT #{k}: the wall at ({}, {}) behind {}, she on its {} side, {} ticks",
                                     head(sim, me), at.0, at.1, who(sim, t), if left { "left" } else { "right" }, p.r_t));
                    }
                }
                None => {
                    if let Some(k) = counted("upright_lost") {
                        wlog(format!("{} UPRIGHT? #{k}: wall_up rose but no enemy champion carries aim", head(sim, me)));
                    }
                }
            }
        }
        self.had_wall_up = wall_up;

        let lay_up = has(sim, me, &sn("lay_up"));
        if lay_up && !self.had_lay_up {
            match self.target(sim, me_pos, team) {
                Some((t, at)) => {
                    self.base = self.prev_proj.clone();
                    self.taken.clear();
                    let dir = unit((me_pos.0 as f64, me_pos.1 as f64), (at.0 as f64, at.1 as f64));
                    self.pending = (0..p.r_n)
                        .map(|k| Pending { k, at: stretch_at(&p, me_pos, at, k), dir, due: stretch_due(&p, now, k) })
                        .collect();
                    if let Some(k) = counted("lay") {
                        wlog(format!("{} LAY #{k}: {} stretches from ({}, {}) toward {} at ({}, {})", head(sim, me),
                                     p.r_n, me_pos.0, me_pos.1, who(sim, t), at.0, at.1));
                    }
                }
                None => {
                    if let Some(k) = counted("lay_lost") {
                        wlog(format!("{} LAY? #{k}: lay_up rose but no enemy champion carries aim", head(sim, me)));
                    }
                }
            }
        }
        self.had_lay_up = lay_up;

        if !self.pending.is_empty() {
            let found = settled(&self.base, &self.prev_proj, &mine);
            let tol = p.r_lay_speed + 2000;
            let mut left = Vec::new();
            for s in std::mem::take(&mut self.pending) {
                let got = if now + 1 >= s.due { snap(s.at, &found, &self.taken, tol) } else { None };
                let at = match got {
                    Some(q) => {
                        self.taken.push(q);
                        Some((q, "zone"))
                    }
                    None if now >= s.due + LATE => Some((s.at, "worked out")),
                    None => None,
                };
                match at {
                    Some((q, how)) => {
                        self.b.walls.push(Wall::flat_along(&p, q, s.dir.0, s.dir.1, now + p.r_t));
                        if let Some(k) = counted("stretch") {
                            wlog(format!("{} STRETCH #{k}: {} at ({}, {}) ({how}; worked out ({}, {}), due t={})",
                                         head(sim, me), s.k, q.0, q.1, s.at.0, s.at.1, s.due));
                        }
                    }
                    None => left.push(s),
                }
            }
            self.pending = left;
        }
        self.prev_proj = mine;
    }
}

impl Blocker {
    /// 倒了的墙（墙心 `fallen`）挡过的每个单位记一行 HOLD：挡了几 tick、顺着墙挪了几 tick。`me`：立墙的塔莉垭。
    fn report(&mut self, sim: &StableSim<'_>, me: usize, fallen: &[(u64, u64)]) {
        let mut done: Vec<((usize, (u64, u64)), Held)> =
            self.held.iter().filter(|(k, _)| fallen.contains(&k.1)).map(|(k, h)| (*k, *h)).collect();
        done.sort_by_key(|(k, _)| *k);
        for ((id, at), h) in done {
            self.held.remove(&(id, at));
            if let Some(k) = counted("hold") {
                // why its count started again (0.2.6): it got clear of the walls, or walked along the wall on its own
                let again = match self.stalls.get(&id) {
                    Some(s) if s.clear + s.along > 0 => {
                        format!(", count restarted {} ({} clear of the walls, {} walking along it)", s.clear + s.along, s.clear,
                                s.along)
                    }
                    _ => String::new(),
                };
                wlog(format!("{} HOLD #{k}: {} ({}) held {} ticks by the wall at ({}, {}){}{again}", head(sim, me), who(sim, id),
                             h.side, h.ticks, at.0, at.1,
                             if h.stepped > 0 { format!(", stepped along it {} ticks", h.stepped) } else { String::new() }));
            }
        }
    }

    /// 墙立着时：每个单位进墙就放回去（她骑墙时不管她）。`me`：立墙的塔莉垭，`team`：她那一队，`riding`：她正骑在墙上。
    fn block(&mut self, sim: &mut StableSim<'_>, me: usize, now: usize, riding: bool, team: usize) {
        let fallen: Vec<(u64, u64)> = self.walls.iter().filter(|w| now >= w.until).map(|w| (w.x, w.y)).collect();
        if !fallen.is_empty() {
            self.report(sim, me, &fallen);
        }
        self.walls.retain(|w| now < w.until);
        if self.walls.is_empty() {
            self.last_pos.clear();
            self.stalls.clear();
            return;
        }
        let mut moves = Vec::new();
        let mut seen = HashMap::new();
        let side = self.side();
        for i in 0..sim.entity_count() {
            let Some(e) = sim.entity_at(i) else { continue };
            if !e.is_alive() {
                continue;
            }
            match e.kind() {
                Some(EntityKindV1::Champion | EntityKindV1::Minion | EntityKindV1::Jungle | EntityKindV1::Summon) => {}
                _ => continue,
            }
            let id = e.id();
            let now_pos = e.pos();
            // ignoring terrain (League: her wall is terrain - Ixtal's Impact, Shadow Step and the like go through it): not
            // held; one line the tick it walks into a wall
            if let Some(buff) = ghost_of((0..e.buff_count()).filter_map(|i| e.buff_at(i))) {
                let r = match e.radius() as u64 { 0 => BODY, r => r };
                let was_out = self.last_pos.get(&id).is_none_or(|&l| clear(&self.walls, l, r));
                if let Some(w) = self.walls.iter().find(|w| inside(w, now_pos, r)).filter(|_| was_out) {
                    if let Some(k) = counted("through") {
                        wlog(format!("{} THROUGH #{k}: {} ignores terrain ({buff}) - walks through the wall at ({}, {})",
                                     head(sim, me), who(sim, id), w.x, w.y));
                    }
                }
                seen.insert(id, now_pos);
                continue;
            }
            if riding && id == me {
                seen.insert(id, now_pos);
                continue;
            }
            let r = match e.radius() as u64 { 0 => BODY, r => r };
            let last = self.last_pos.get(&id).copied();
            // held / pushed / free, and the stall kept till it is clear of every wall (0.2.6); stepped inside this map
            let m = walls_tick_in(&self.walls, &mut self.stalls, id, last, now_pos, r, side);
            if m.held {
                if let Some(w) = self.walls.iter().find(|w| inside(w, now_pos, r)) {
                    let side = if id == me { "herself" } else if e.team() == team { "her ally" } else { "an enemy" };
                    let h = self.held.entry((id, (w.x, w.y))).or_insert(Held { side, ..Held::default() });
                    h.ticks += 1;
                    h.stepped += usize::from(m.stepped);
                }
            }
            if let Some(q) = m.to {
                moves.push((id, q, m.held));
            }
            seen.insert(id, m.to.unwrap_or(now_pos));
        }
        let max_xy = side.saturating_sub(1);
        for (id, (x, y), held) in moves {
            let (cx, cy) = (x.min(max_xy), y.min(max_xy));
            sim.entity_set_pos(id, cx, cy);
            // HOLD: one line a unit a wall when the wall falls (`report`)
            if !held {
                if let Some(k) = counted("push") {
                    wlog(format!("{} PUSH #{k}: {} kept out of the wall at ({cx}, {cy})", head(sim, me), who(sim, id)));
                }
            }
        }
        self.last_pos = seen;
    }
}

impl StablePassive for Weave {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        if self.sim == 0 {
            self.sim = NEXT_SIM.fetch_add(1, Ordering::Relaxed);
        }
        self.me = me;
        self.had_wall_up = false;
        self.had_lay_up = false;
        self.prev_proj.clear();
        self.pending.clear();
        self.rock.reset();
        let team = sim.get_entity(me).map_or(0, |e| e.team());
        if let Some(k) = counted("spawn") {
            wlog(format!("{} SPAWN #{k}: the add-on's Taliyah (player {player}, team {team}), {:?}", head(sim, me), self.p));
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, me: usize) {
        let now = sim.tick();
        // walls a pulse kept up while she was dead: hers again (a revive - the same unit lives again)
        if let Some(d) = DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&(self.sim, me)) {
            self.b.take_back(d.b);
            self.pending.extend(d.pending);
        }
        // which map (once a life: the walls go to the pulse with it when she dies)
        if self.b.side == 0 {
            self.b.side = map_side(sim);
        }
        if sim.get_entity(me).is_some_and(|e| e.is_alive()) {
            self.watch(sim, me, now);
            self.rock.tick(sim, me, now, &self.b.walls);
        } else {
            self.pending.clear();
        }
        let riding = has(sim, me, &sn("riding"));
        let team = sim.get_entity(me).map_or(usize::MAX, |e| e.team());
        self.b.block(sim, me, now, riding, team);
    }

    /// 0.2.5（用户 2026-11-07：「岩雀的墙卡不住人」）：死了的英雄的被动不再运行（league_azir 0.2.1 在 11-04 的日志里查到的），
    /// 墙的画面还立着、挡人却停了。她死时有墙立着，就把墙交给 [`Pulse`]：排在她身上的原生效果，死了也照跑，每 tick 挡一次、
    /// 排下一次，墙都倒了为止。
    fn on_dead(&mut self, sim: &mut StableSim<'_>, _player: usize) {
        if self.b.walls.is_empty() && self.pending.is_empty() {
            return;
        }
        let me = self.me;
        let team = sim.get_entity(me).map_or(usize::MAX, |e| e.team());
        let n = self.b.walls.len();
        let key = (self.sim, me);
        let dead = Dead {
            b: std::mem::take(&mut self.b),
            pending: std::mem::take(&mut self.pending),
            p: self.p,
            team,
            ticks: 0,
        };
        {
            let mut map = DEAD.lock().unwrap_or_else(|e| e.into_inner());
            if map.len() > 256 {
                map.retain(|&(s, _), _| s + 64 >= self.sim);
            }
            map.insert(key, dead);
        }
        let queued = pulse(sim, me, self.sim);
        if !queued {
            // refused: the walls stay with her passive and stop till she lives again, as before 0.2.5
            if let Some(d) = DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&key) {
                self.b = d.b;
                self.pending = d.pending;
            }
        }
        if let Some(k) = counted("dead") {
            wlog(format!("{} DEAD #{k}: {n} standing walls - {}", head(sim, me),
                         if queued { "a pulse keeps them blocking while she is dead" }
                         else { "the pulse was REFUSED (queue_effect): they stop blocking till she lives" }));
        }
    }
}

/// 她死时立着的墙（0.2.5）：（这份模拟的编号, 她）-> 墙和挡人的账、尚未落下的横墙段、参数、她那一队、替她挡了几 tick。
struct Dead {
    b: Blocker,
    pending: Vec<Pending>,
    p: Params,
    team: usize,
    ticks: usize,
}

static DEAD: LazyLock<Mutex<HashMap<(u64, usize), Dead>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT_SIM: AtomicU64 = AtomicU64::new(1);

/// 一 tick 后在她身上排下一次 [`Pulse`]；这份模拟的编号放在输入的 x 里。
fn pulse(sim: &mut StableSim<'_>, me: usize, no: u64) -> bool {
    sim.queue_effect(&format!("{ID}:pulse"), AttackTypeV1::Skill, me, &InputTargetV1::pos(no, 0), 1)
}

/// 0.2.5：她死着的时候替她挡一 tick（排下的效果在死了的施放者身上照跑，被动不跑；league_azir 的 `Pulse` 也这样），
/// 墙还有立着的就排下一次。她又活了就停，墙由她的被动收回（`on_update`）。
struct Pulse;

impl StableEffectType for Pulse {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, me: usize, input: InputTargetV1) {
        if sim.get_entity(me).is_some_and(|e| e.is_alive()) {
            return;
        }
        let key = (input.x, me);
        let Some(mut d) = DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&key) else { return };
        let now = sim.tick();
        if !d.pending.is_empty() {
            let mut left = Vec::new();
            for s in std::mem::take(&mut d.pending) {
                if now >= s.due {
                    d.b.walls.push(Wall::flat_along(&d.p, s.at, s.dir.0, s.dir.1, now + d.p.r_t));
                } else {
                    left.push(s);
                }
            }
            d.pending = left;
        }
        d.ticks += 1;
        d.b.block(sim, me, now, false, d.team);
        if d.b.walls.is_empty() && d.pending.is_empty() {
            if let Some(k) = counted("pulse") {
                wlog(format!("{} PULSE #{k}: her walls blocked {} ticks while she was dead, all down now", head(sim, me),
                             d.ticks));
            }
            return;
        }
        DEAD.lock().unwrap_or_else(|e| e.into_inner()).insert(key, d);
        if !pulse(sim, me, key.0) {
            wlog(format!("{} queue_effect({ID}:pulse) refused: her walls stop blocking till she lives", head(sim, me)));
        }
    }
}

// ===================== 注册 =====================

pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (Taliyah: Weaver's Wall as real terrain, the surf out of fights) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_passive(format!("{ID}:wall"), Weave::default());
    module.add_native_effect(format!("{ID}:pulse"), Pulse);
    view::install_once();
    host.log(LogLevel::Info, "league_taliyah loaded (Weaver's Wall as real terrain).");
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

    /// 0.2.5：她死时交给 Pulse 的墙和挡人的账，她又活了一样收回来，原来手上的不丢。
    #[test]
    fn a_dead_taliyahs_walls_come_back_whole() {
        let p = Params::default();
        let mut mine = Blocker::default();
        mine.walls.push(Wall::upright(&p, (400_000, 300_000), true, 500));
        mine.last_pos.insert(7, (380_000, 300_000));
        let mut handed = std::mem::take(&mut mine);
        assert!(mine.walls.is_empty() && mine.last_pos.is_empty(), "her passive keeps nothing while the pulse runs");
        handed.walls.push(Wall::flat(&p, (420_000, 330_000), 520));
        handed.held.insert((7, (400_000, 300_000)), Held { ticks: 12, stepped: 0, side: "an enemy" });
        mine.walls.push(Wall::flat(&p, (100_000, 100_000), 900));
        mine.take_back(handed);
        assert_eq!(mine.walls.len(), 3);
        assert_eq!(mine.last_pos.get(&7), Some(&(380_000, 300_000)));
        assert_eq!(mine.held.get(&(7, (400_000, 300_000))).map(|h| h.ticks), Some(12));
    }

    fn p() -> Params {
        Params::default()
    }

    #[test]
    fn params_from_the_kit() {
        let q = parse_params(r#"{"r_h":120000,"r_lay_speed":8000,"r_n":6,"r_seg":26000,"r_t":300,"r_w":12000}"#);
        assert_eq!(q, Params::default());
    }

    #[test]
    fn walking_into_the_upright_wall_keeps_only_the_step_along_it() {
        let w = [Wall::upright(&p(), (500000, 400000), true, 300)];
        // from the left, walking right and down: the step right taken back, the step down kept
        assert_eq!(hold(&w, Some((488000, 400000)), (491000, 401000), 6000), Some((488000, 401000)));
        // from the right the same
        assert_eq!(hold(&w, Some((512000, 410000)), (509000, 410000), 6000), Some((512000, 410000)));
        // past its end: free
        assert_eq!(hold(&w, Some((495000, 470000)), (500000, 470000), 6000), None);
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
    fn walking_onto_the_flat_wall_keeps_only_the_step_along_it() {
        let w = [Wall::flat(&p(), (500000, 400000), 300)];
        // from below (smaller y), walking up and right: up taken back, right kept
        assert_eq!(hold(&w, Some((500000, 388000)), (502000, 391000), 6000), Some((502000, 388000)));
        // the two stretches side by side are one wall: walking along it from one to the next is free outside them
        let w2 = [Wall::flat(&p(), (500000, 400000), 300), Wall::flat(&p(), (526000, 400000), 300)];
        assert_eq!(hold(&w2, Some((512000, 388000)), (514000, 390000), 6000), Some((514000, 388000)));
    }

    #[test]
    fn standing_on_a_wall_when_it_rises_pushed_off() {
        // the upright wall: to her side, wherever they stood on it
        let w = [Wall::upright(&p(), (500000, 400000), true, 300)];
        assert_eq!(hold(&w, None, (503000, 400000), 6000), Some((500000 - 12001, 400000)));
        let w = [Wall::upright(&p(), (500000, 400000), false, 300)];
        assert_eq!(hold(&w, None, (498000, 400000), 6000), Some((500000 + 12001, 400000)));
        // a flat stretch: to the nearer side
        let w = [Wall::flat(&p(), (500000, 400000), 300)];
        assert_eq!(hold(&w, None, (510000, 398000), 6000), Some((510000, 400000 - 12001)));
        assert_eq!(hold(&w, None, (510000, 402000), 6000), Some((510000, 400000 + 12001)));
        // she jumped off the wall (her last spot on it too): pushed off the same way
        assert_eq!(hold(&w, Some((508000, 401000)), (510000, 401000), 6000), Some((510000, 412001)));
    }

    #[test]
    fn the_stretches_laid_toward_the_target() {
        let me = (300000, 400000);
        assert_eq!(stretch_at(&p(), me, (450000, 400000), 0), me);
        assert_eq!(stretch_at(&p(), me, (450000, 400000), 2), (352000, 400000));
        // toward the left and up a little: along that line
        let q = stretch_at(&p(), me, (200000, 400000 - 100000 * 3 / 4), 1);
        assert_eq!(q, (300000 - 20800, 400000 - 15600));
        // the target right on her: to the right
        assert_eq!(stretch_at(&p(), me, me, 1), (326000, 400000));
        // the k-th line flies k x r_seg at r_lay_speed a tick, its zone listed the tick after it stops
        assert_eq!(stretch_due(&p(), 100, 0), 101);
        assert_eq!(stretch_due(&p(), 100, 1), 105);
        assert_eq!(stretch_due(&p(), 100, 5), 118);
    }

    #[test]
    fn only_zones_that_stay_put_count_and_each_once() {
        let base = [(330000, 410000)];
        // a line flying (moved since last tick), an old mine field, a new zone that stayed, listed twice (two zones there)
        let prev = [(330000, 410000), (340000, 400000), (352400, 400000), (352400, 400000)];
        let now = [(330000, 410000), (348000, 400000), (352400, 400000), (352400, 400000)];
        assert_eq!(settled(&base, &prev, &now), vec![(352400, 400000)]);
        // the stretch worked out at 352000 takes it; a second stretch never takes the same one
        let found = settled(&base, &prev, &now);
        assert_eq!(snap((352000, 400000), &found, &[], 10000), Some((352400, 400000)));
        assert_eq!(snap((352000, 400000), &found, &[(352400, 400000)], 10000), None);
        // too far from where it should be
        assert_eq!(snap((378000, 400000), &found, &[], 10000), None);
    }

    #[test]
    fn a_unit_walking_straight_into_the_wall_is_stepped_round_its_near_end() {
        // 11-03 night logs: a minion held on one spot for 281 of the wall's 300 ticks, Braum 227, Rakan 212
        let w = [Wall::upright(&p(), (500000, 400000), true, 300)];
        let r = 6000;
        let mut s = Stall::default();
        let mut at = (488000, 410000);
        let mut still = 0;
        let mut free_at = None;
        for t in 0..400 {
            let tried = (at.0 + 400, at.1); // its own walk: straight right, into the wall
            let Some(q) = hold(&w, Some(at), tried, r) else {
                free_at = Some(t);
                break;
            };
            let to = unstick(&w, &mut s, q, tried, r, 400);
            still = if to == at { still + 1 } else { 0 };
            assert!(still < STALL_T, "held {still} ticks on {at:?}");
            assert!(clear(&w, to, r), "stepped into the wall at {to:?}");
            at = to;
        }
        // up (the nearer end) along the wall's face, then round its top on its own
        let t = free_at.expect("never got past the wall");
        assert!(at.1 >= 400000 + 60000 + r && at.0 == 488000, "{at:?}");
        assert!(t < STALL_T + (66000 - 10000) / 400 + 5, "{t} ticks");
    }

    #[test]
    fn the_step_turns_back_when_another_wall_is_in_the_way() {
        let p = p();
        // a flat piece just above her: the nearer end (up) is shut, down it goes
        let w = [Wall::upright(&p, (500000, 400000), true, 300), Wall::flat(&p, (480000, 422100), 300)];
        let r = 6000;
        let at = (488000, 410000);
        assert!(clear(&w, at, r));
        let mut s = Stall { at, ticks: STALL_T - 1, ..Stall::default() };
        let to = unstick(&w, &mut s, at, (488400, 410000), r, 400);
        assert_eq!((to, s.dir), ((488000, 409600), Some(false)));
        // boxed in both ways: it stays
        let mut s = Stall { at, dir: Some(true), ..Stall::default() };
        let box_ = [w[0], w[1], Wall::flat(&p, (480000, 397900), 300)];
        assert!(clear(&box_, at, r));
        assert_eq!(unstick(&box_, &mut s, at, (488400, 410000), r, 400), at);
        // a slide along the wall on its own (it gets somewhere): no step, the count starts again each STALL_T ticks
        let mut s = Stall::default();
        for k in 0..STALL_T * 2 {
            let here = (488000, 410000 + 1500 * k as u64);
            assert_eq!(unstick(&w[..1], &mut s, here, (488400, here.1), r, 1500), here);
        }
        // (once: past the wall's end at k = 38 nothing holds it, the second count never fills)
        assert_eq!((s.along, s.clear, s.dir), (1, 0, None));
        // a slow slide down (1900 in the count, short of going(400) = 3800): stepped the way it slides, not to the nearer end (up)
        let mut s = Stall::default();
        let mut stepped = None;
        for k in 0..STALL_T as u64 {
            let here = (488000, 410000 - 100 * k);
            let to = unstick(&w[..1], &mut s, here, (488400, here.1), r, 400);
            if to != here {
                stepped = Some(to);
            }
        }
        assert_eq!(s.dir, Some(false));
        assert_eq!(stepped, Some((488000, 410000 - 100 * (STALL_T as u64 - 1) - 400)));
        // along the map's edge: never past it
        let f = Wall::flat(&p, (10000, 500000), 300);
        let fl = line_of(&[f], &f);
        assert_eq!(fl, ((-16000.0, 500000.0), (36000.0, 500000.0)));
        assert_eq!(step_off(&fl, (300, 488000), false, 2000, 0), (0, 488000));
        assert!(!nearer_end(&fl, (300, 488000)) && nearer_end(&line_of(&w, &w[0]), (488000, 410000)));
        // the upright wall's line runs up its face
        assert_eq!(line_of(&w, &w[0]), ((500000.0, 340000.0), (500000.0, 460000.0)));
    }

    #[test]
    fn a_unit_in_the_corner_of_a_stair_stepped_wall_is_walked_along_the_whole_wall() {
        // 11-04, m=2596: six pieces laid down a diagonal (STRETCH #1-#6); Taliyah herself held 235 of the wall's 300
        // ticks by piece 1, Orianna 173 by piece 5 - each piece's ends are shut by its neighbours
        let p = p();
        let c0 = (580730i64, 384800i64);
        let walls: Vec<Wall> = (0..6)
            .map(|k| Wall::flat(&p, ((c0.0 - 17495 * k) as u64, (c0.1 + 19234 * k) as u64), 999))
            .collect();
        // one wall: from half a piece past the first centre to half a piece past the last
        let line = line_of(&walls, &walls[1]);
        assert!(line.0 .0 < 493256.0 && line.1 .0 > 580730.0, "{line:?}");
        assert_eq!(line_of(&walls, &walls[4]), line);
        let r = 6000;
        // below and right of the wall, in the corner between pieces 1 and 2, walking up-left toward her
        let mut at = (566000u64, 417000u64);
        let side = |q: (u64, u64)| {
            let d = unit(line.0, line.1);
            ((q.0 as f64 - line.0 .0) * d.1 - (q.1 as f64 - line.0 .1) * d.0).signum()
        };
        let start_side = side(at);
        let mut s = Stall::default();
        let (mut still, mut longest, mut crossed) = (0, 0, None);
        for t in 0..300 {
            let tried = (at.0 - 600, at.1 - 600);
            let to = match hold(&walls, Some(at), tried, r) {
                Some(q) => unstick(&walls, &mut s, q, tried, r, 849),
                None => tried,
            };
            assert!(clear(&walls, to, r), "t={t}: in the wall at {to:?}");
            still = if to == at { still + 1 } else { 0 };
            longest = longest.max(still);
            at = to;
            if side(at) != start_side {
                crossed = Some(t);
                break;
            }
        }
        assert!(s.dir.is_some(), "never held long enough to be stepped");
        assert!(longest <= STALL_T, "stood {longest} ticks on one spot");
        assert!(crossed.is_some_and(|t| t < 300), "never got round the wall: at {at:?}");
    }

    #[test]
    fn a_unit_that_stops_jitters_and_is_pushed_is_still_stepped_round() {
        // 11-08: 45 of 235 HOLDs over 100 ticks, 8 stepped half of it (Xayah held 274 ticks, stepped 13). The count began
        // again whenever the held spot moved 1000 (a step's jitter along the wall) and was dropped on every push and every
        // tick the unit did not walk into the wall - now it lasts till the unit is clear of every wall
        let w = [Wall::upright(&p(), (500000, 400000), true, 300)];
        let r = 6000;
        let mut stalls = HashMap::new();
        let mut at = (488000u64, 410000u64);
        let (mut first_step, mut round) = (None, None);
        for t in 0..300usize {
            let (last, tried) = match t % 10 {
                // the wall's own push (as when it rises on the unit): pushed back to her side
                9 => (None, (at.0 + 3000, at.1)),
                // a tick it walks back from the wall
                5 => (Some(at), (at.0 - 400, at.1)),
                // walking at its target behind the wall, its path wobbling 1500 up and down
                _ => (Some(at), (at.0 + 400, if t % 2 == 0 { at.1 + 1500 } else { at.1 - 1500 })),
            };
            let m = walls_tick(&w, &mut stalls, 7, last, tried, r);
            let to = m.to.unwrap_or(tried);
            assert!(clear(&w, to, r), "t={t}: in the wall at {to:?}");
            if m.stepped && first_step.is_none() {
                first_step = Some(t);
            }
            at = to;
            if at.1 >= 400000 + 60000 + r {
                round = Some(t);
                break;
            }
        }
        // stepped after STALL_T held ticks (7 of every 10 ticks hold it), up to its nearer end and round it
        assert!(first_step.is_some_and(|t| t < STALL_T * 2), "first step at {first_step:?}");
        assert!(round.is_some_and(|t| t < 200), "never got round the wall: at {at:?}");
        let s = stalls[&7];
        assert_eq!((s.clear, s.along, s.dir), (0, 0, Some(true)), "{s:?}");
    }

    #[test]
    fn the_count_starts_again_only_clear_of_every_wall() {
        let w = [Wall::upright(&p(), (500000, 400000), true, 300)];
        let r = 6000;
        let mut stalls = HashMap::new();
        let mut at = (488000u64, 410000u64);
        for _ in 0..10 {
            let m = walls_tick(&w, &mut stalls, 3, Some(at), (at.0 + 400, at.1), r);
            at = m.to.expect("held");
        }
        assert_eq!(stalls[&3].ticks, 10);
        // a few steps back: still at the wall, the count stays
        let back = (500000 - (r + 6000) - 5000, at.1);
        assert_eq!(walls_tick(&w, &mut stalls, 3, Some(at), back, r), Moved::default());
        assert_eq!((stalls[&3].ticks, stalls[&3].clear), (10, 0));
        // beyond CLEAR of its face: clear of the walls, the count starts again (and the HOLD line says why)
        let away = (500000 - (r + 6000) - CLEAR - 1, at.1);
        walls_tick(&w, &mut stalls, 3, Some(back), away, r);
        assert_eq!((stalls[&3].ticks, stalls[&3].dir, stalls[&3].clear), (0, None, 1));
        // once: clear again the next tick is no new restart
        walls_tick(&w, &mut stalls, 3, Some(away), away, r);
        assert_eq!(stalls[&3].clear, 1);
        // a unit never held has no account at all
        walls_tick(&w, &mut stalls, 4, Some(away), away, r);
        assert!(!stalls.contains_key(&4));
        // CLEAR is past anything one unstick step can put between the unit and the wall
        assert!(CLEAR > (OFF_STEPS + 1) * STEP_MAX);
        // walking along at half its step a tick or more is its own way round
        assert_eq!((going(400), going(100), going(9000)), (3800.0, 2850.0, 19000.0));
    }

    #[test]
    fn a_unit_between_two_flat_pieces_ends_clear_of_both() {
        // 11-02, m=2343: three pieces of one lay 24688 apart down a steep line; minion #413 (radius 10000) was pushed up
        // out of one piece into the next and back every tick, between (483854, 474860) and (483854, 467546)
        let p = p();
        let walls = [Wall::flat(&p, (476669, 508235), 999), Wall::flat(&p, (484823, 483547), 999),
                     Wall::flat(&p, (492978, 458859), 999)];
        let r = 10000;
        for now in [(483854, 474860), (483854, 467546)] {
            let q = hold(&walls, None, now, r).expect("pushed");
            assert!(clear(&walls, q, r), "still inside a wall at {q:?} from {now:?}");
            // the next tick it stands clear: nothing more to do
            assert_eq!(hold(&walls, Some(q), q, r), None);
        }
    }

    /// 2026-11-10: on the Rift (1614545 square) a unit stepped along her wall past 960000 stays out there - clamped to the
    /// game's own map's side (960000) it was put back across the map.
    #[test]
    fn on_the_rift_units_are_stepped_inside_the_rifts_square() {
        let side = Map::Rift.extent() as u64;
        let w = [Wall::upright(&p(), (1_300_000, 400_000), true, 300)];
        let r = 6000;
        // walking straight into it from the left, far out on the Rift: held, then stepped up its face (the nearer end)
        let mut stalls = HashMap::new();
        let mut at = (1_288_000u64, 410_000u64);
        let mut stepped = false;
        for _ in 0..STALL_T + 5 {
            let tried = (at.0 + 400, at.1);
            let m = walls_tick_in(&w, &mut stalls, 7, Some(at), tried, r, side);
            let to = m.to.unwrap_or(tried);
            assert!(to.0 > 1_000_000 && clear(&w, to, r), "{to:?}");
            stepped |= m.stepped;
            at = to;
        }
        assert!(stepped && at.0 == 1_288_000 && at.1 > 410_000, "{at:?}");
        // that step with the game's own map's side lands on its edge, 328000 away
        let line = line_of(&w, &w[0]);
        assert_eq!(step_off(&line, (1_288_000, 410_000), true, 400, 0), (MAP - 1, 410_400));
        assert_eq!(step_off_in(&line, (1_288_000, 410_000), true, 400, 0, side), (1_288_000, 410_400));
        // the Rift's own edge holds
        let f = Wall::flat(&p(), (side - 10_000, 500_000), 300);
        let fl = line_of(&[f], &f);
        assert_eq!(step_off_in(&fl, (side - 545, 488_000), true, 2000, 0, side), (side - 1, 488_000));
        // a blocker her passive has not set yet: the game's own map's; a revive keeps the side the pulse had
        assert_eq!(Blocker::default().side(), MAP);
        let mut b = Blocker::default();
        b.take_back(Blocker { side, ..Blocker::default() });
        assert_eq!(b.side(), side);
    }

    #[test]
    fn upright_wall_near_top_edge_does_not_underflow_and_vertical_ride_has_no_gaps() {
        let p = p();
        // Upright wall near top of map (y=20000 < hh=60000) must saturate to 0 without panic
        let top = Wall::upright(&p, (300_000, 20_000), true, 300);
        let (a, b) = line_of(&[top], &top);
        assert_eq!(a, (300_000.0, 0.0));
        assert_eq!(b, (300_000.0, 80_000.0));
        // North/South ride segments spaced r_seg apart must have zero gap between them
        let w0 = Wall::flat_along(&p, (300_000, 300_000), 0.0, 1.0, 300);
        let w1 = Wall::flat_along(&p, (300_000, 300_000 + p.r_seg), 0.0, 1.0, 300);
        let mid = (300_000, 300_000 + p.r_seg / 2);
        assert!(inside(&w0, mid, 6000) || inside(&w1, mid, 6000), "midpoint between vertical ride segments must be blocked");
    }
}
