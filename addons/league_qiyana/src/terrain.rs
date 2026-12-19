//! 地图的地形（用户 2026-10-22「改成按地形：E 落地看附近的草丛、墙、河，附近都没有就退回按局势选。河先查地图数据，没有就
//! 按中间斜带算」）：地图自定义钩子读地图文档的 `walls` 和 `bushes`（league_rengar_bush、league_nidalee 的读法），河流先找
//! `RIVER_KEYS`；地图文档里没有河（2026-10-22 读过的键：walls、bushes、nexus_pos、fountains、towers、camps），5v5 地图就按
//! 中间那条斜带算（[`RIVER_BAND`]）。每种模式记一张，当前对局取站进墙里的单位最少的那张。本包单独编译时自己注册读图钩子；
//! 合集 `league_addons` 一个 mod 只能有一个，合集的 `MapReaders` 调用 [`TerrainReader::read`]。
//!
//! 0.3.0（2026-11-04，照英雄联盟 V26.21）加了三样几何，都是纯计算（单元测试）：
//! - [`nearest_point`]：方圆塑令（W）冲向哪——某种地形离她最近的一点（草丛格子、墙格子和 5v5 地图四边、河道斜带）；
//! - [`windblast`]：惊才绝景的风（R）从她脚下朝一个方向走，碰到第一面墙（墙格子、地图四边、地图外）就停，记下路过的草丛格子和
//!   第一次进河的地方；
//! - [`shockwave`] / [`Shock::caught`]：风停下后冲击波沿它路过的草丛（连着的那一片）、河道（交点前后 `span`）和撞上的那面墙
//!   （连着的墙格子里离停点 `span` 内的，墙边 `border` 内；地图四边是停点前后 `span` 的一段）走，谁在里面、离起点多远。
//!
//! 峡谷（2026-11-10，用户：「要同时兼容原版地图和这个地图」；Rin 的召唤师峡谷 α 在自己的 DLL 里建 5v5 地图，1614545 见方，
//! 不经过地图文档）：game_places 从塔和水晶看出这一局在峡谷上，[`rift_map`] 给峡谷的地形——墙是地图作者的墙格子（game_places
//! 读墙体文件：格子 60000/11、从 x = 30000/11 起，格子外算墙；没有文件时一面墙都不知道，只有地图四边外算墙），没有草丛数据
//! （只剩艾翁的草丛），河道是中间那条斜带按地图大小放大（`RIVER_BAND` x [`Map::scale`]）。地图文档里读到的格子是游戏自己的
//! 5v5 地图的，峡谷上不用。每张格子带着自己的格子边长和原点（[`Grid::cell`]、[`Grid::origin`]），按格子数的上限
//! （`WALL_CAP`、`BRUSH_CAP`）按面积换算（[`Grid::cells_for`]）。
//!
//! 2026-11-28：峡谷上分两层（[`rift_layers`]）。风（R）碰到的、被风推的人撞上的是真墙（`places::rift_walls`，
//! [`MapGrids::rock`]）；W 冲到的地方、身边有没有墙、冲击波沿着走的墙边还看墙往外长一格的那层（`places::rift_ground`）。
//! 以前全拿长了一格的那层：风贴着墙边吹、擦过那一圈就停下炸开，炸的是它没碰到的墙（拿 0.1.86 的墙算：墙边吹的风里旧的
//! 停下有 23% 一路碰不到真墙）。

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use game_places::terrain::{self as places, Map, Walls};
use mod_api_stable::*;

use super::wlog;

pub type Pt = (f64, f64);

/// 游戏自己的地图格子的边长（世界单位，卡密尔附加包量过墙格子：30 x 32000 = 960000；峡谷的格子见 [`Grid::cell`]）。
pub const CELL: f64 = 32_000.0;
/// 游戏自己的地图的边长（30 格）：外面算墙（峡谷的见 [`MapGrids::size`]）。
pub const MAP_SIZE: f64 = 960_000.0;
/// 风一步走多远（查墙、草丛、河的步长）。
pub const STEP: f64 = 1_000.0;
const BUSH_KEYS: [&str; 4] = ["bushes", "bush", "bush_grid", "bushs"];
/// 地图文档里可能装河流格子的键。
const RIVER_KEYS: [&str; 6] = ["river", "rivers", "river_grid", "water", "waters", "water_grid"];
/// 5v5 地图的河道：从左上斜到右下，穿过两个大野怪（Morgard (288000, 288000)、Serpen (672000, 672000)，英雄联盟河道里的
/// 大龙小龙），和两边水晶的连线垂直；墙格子里这条斜线两边一格以内没有墙。|x - y| 不过这么多就在河里（垂直于河约 34000）。
pub const RIVER_BAND: f64 = 48_000.0;
/// 5v5 地图四边的墙面（上下的石墙、左右的石堆，league_camille_wall 的 MOBA_BOUNDS）：外面也算墙。
pub const MOBA_BOUNDS: (f64, f64, f64, f64) = (22_500.0, 26_000.0, 937_500.0, 932_000.0);
/// 冲击波沿草丛走：连着的草丛格子最多这么多格（一片草丛 2-6 格；游戏自己的格子，别的格子按面积换算：[`Grid::cells_for`]）。
pub const BRUSH_CAP: usize = 16;
/// 冲击波沿墙走：连着的墙格子最多这么多格（游戏自己的格子；峡谷的墙格子按面积换算，约 826 格：[`Grid::cells_for`]）。
pub const WALL_CAP: usize = 24;
/// 冲击波的画面在墙边至少离停点（峡谷上还有彼此）这么远才放（游戏自己的地图的半格）。
pub const PIC_GAP: f64 = CELL * 0.5;

fn dist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// 一张格子：`cells[y][x]`，非 0 为有；每格 `cell` 见方，(0, 0) 格的角在 `origin`（游戏自己的地图：[`CELL`]、(0, 0)；峡谷的
/// 墙格子是墙体文件的：60000/11、(30000/11, 0)）。
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub cells: Vec<Vec<i64>>,
    pub cell: f64,
    pub origin: Pt,
}

impl Default for Grid {
    fn default() -> Self {
        Grid::native(Vec::new())
    }
}

/// (x, y) 所在的格子（游戏自己的地图的格子，可以在地图外，负数）。
pub fn cell_of(x: f64, y: f64) -> (i64, i64) {
    ((x / CELL).floor() as i64, (y / CELL).floor() as i64)
}

/// (x, y) 到格子 (cx, cy) 的方块的距离（在里面为 0）和方块上离它最近的点（游戏自己的地图的格子）。
pub fn to_cell(cx: i64, cy: i64, x: f64, y: f64) -> (f64, Pt) {
    let (x0, y0) = (cx as f64 * CELL, cy as f64 * CELL);
    let p = (x.clamp(x0, x0 + CELL), y.clamp(y0, y0 + CELL));
    (dist(p, (x, y)), p)
}

impl Grid {
    /// 游戏自己的地图的格子（[`CELL`] 见方，从 (0, 0) 起）。
    pub fn native(cells: Vec<Vec<i64>>) -> Grid {
        Grid { cells, cell: CELL, origin: (0.0, 0.0) }
    }

    /// game_places 读的墙格子（峡谷的：它自己的格子边长和原点）。
    pub fn from_walls(w: &Walls) -> Grid {
        Grid { cells: w.cells.iter().map(|r| r.iter().map(|&b| b as i64).collect()).collect(), cell: w.cell, origin: w.origin }
    }

    #[cfg(test)]
    pub fn from_rows(rows: &[&str]) -> Grid {
        Grid::native(rows.iter().map(|r| r.chars().map(|c| (c == '#') as i64).collect()).collect())
    }

    /// (x, y) 所在的格子（可以在格子外，负数）。
    pub fn cell_of(&self, x: f64, y: f64) -> (i64, i64) {
        (((x - self.origin.0) / self.cell).floor() as i64, ((y - self.origin.1) / self.cell).floor() as i64)
    }

    /// (x, y) 到格子 (cx, cy) 的方块的距离（在里面为 0）和方块上离它最近的点。
    pub fn to_cell(&self, cx: i64, cy: i64, x: f64, y: f64) -> (f64, Pt) {
        let (x0, y0) = (self.origin.0 + cx as f64 * self.cell, self.origin.1 + cy as f64 * self.cell);
        let p = (x.clamp(x0, x0 + self.cell), y.clamp(y0, y0 + self.cell));
        (dist(p, (x, y)), p)
    }

    /// 格子 (cx, cy) 的中心。
    pub fn centre(&self, (cx, cy): (i64, i64)) -> Pt {
        (self.origin.0 + (cx as f64 + 0.5) * self.cell, self.origin.1 + (cy as f64 + 0.5) * self.cell)
    }

    /// (x, y) 在这张格子铺到的地方（有没有都算）。
    pub fn covers(&self, x: f64, y: f64) -> bool {
        let (cx, cy) = self.cell_of(x, y);
        cx >= 0 && cy >= 0 && self.cells.get(cy as usize).is_some_and(|row| (cx as usize) < row.len())
    }

    /// 按游戏自己的格子数的上限（`native` 格），在这张格子上是多少格：按面积换算（(CELL / cell)²；游戏自己的格子不变，
    /// 峡谷的约 34 倍）。
    pub fn cells_for(&self, native: usize) -> usize {
        if self.cell.is_nan() || self.cell <= 0.0 || self.cell == CELL {
            return native;
        }
        ((native as f64) * (CELL / self.cell).powi(2)).round().max(1.0) as usize
    }

    /// 格子 (cx, cy) 有没有（地图外算没有）。
    pub fn has(&self, cx: i64, cy: i64) -> bool {
        cx >= 0 && cy >= 0 && self.cells.get(cy as usize).and_then(|row| row.get(cx as usize)).is_some_and(|v| *v != 0)
    }

    /// 世界坐标落在有的格子里吗（地图外算没有）。
    pub fn at(&self, x: f64, y: f64) -> bool {
        if x < 0.0 || y < 0.0 {
            return false;
        }
        let (cx, cy) = self.cell_of(x, y);
        self.has(cx, cy)
    }

    pub fn count(&self) -> usize {
        self.cells.iter().flatten().filter(|v| **v != 0).count()
    }

    /// `reach` 内离 (x, y) 最近的有的格子：(距离，那格上离它最近的点)；在格子里为 0。只看 `reach` 内的格子。
    pub fn nearest(&self, x: f64, y: f64, reach: f64) -> Option<(f64, Pt)> {
        let (lx, ly) = self.cell_of(x - reach, y - reach);
        let (hx, hy) = self.cell_of(x + reach, y + reach);
        let mut best: Option<(f64, Pt)> = None;
        for cy in ly.max(0)..=hy {
            for cx in lx.max(0)..=hx {
                if !self.has(cx, cy) {
                    continue;
                }
                let (d, p) = self.to_cell(cx, cy, x, y);
                if d <= reach && best.is_none_or(|b| d < b.0) {
                    best = Some((d, p));
                }
            }
        }
        best
    }

    /// (x, y) 到最近一个有的格子的距离（在格子里为 0），`reach` 以外不算。
    pub fn dist(&self, x: f64, y: f64, reach: f64) -> Option<f64> {
        self.nearest(x, y, reach).map(|(d, _)| d)
    }

    /// 从 `seeds` 起连着（八个方向）的有的格子，`keep` 说留不留，最多 `cap` 格。走的先后照旧（后面取、前面放），查走过没有用
    /// 集合（峡谷的墙一次几百格）。
    pub fn flood(&self, seeds: &[(i64, i64)], cap: usize, keep: impl Fn(i64, i64) -> bool) -> Vec<(i64, i64)> {
        let mut out: Vec<(i64, i64)> = Vec::new();
        let mut taken: HashSet<(i64, i64)> = HashSet::new();
        let mut todo: VecDeque<(i64, i64)> = seeds.iter().copied().filter(|&(x, y)| self.has(x, y)).collect();
        while let Some(c) = todo.pop_back() {
            if taken.contains(&c) || !keep(c.0, c.1) {
                continue;
            }
            out.push(c);
            taken.insert(c);
            if out.len() >= cap {
                break;
            }
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let n = (c.0 + dx, c.1 + dy);
                    if (dx, dy) != (0, 0) && self.has(n.0, n.1) && !taken.contains(&n) {
                        todo.push_front(n);
                    }
                }
            }
        }
        out
    }
}

/// 解析二维数组 `[[0,1,...],...]`：数字、`true`/`false`、`null`（算 0）都认，小数取整。
pub fn parse_grid(json: &str) -> Option<Grid> {
    let s = json.as_bytes();
    let mut i = 0;
    let ws = |i: &mut usize| {
        while *i < s.len() && (s[*i] as char).is_whitespace() {
            *i += 1;
        }
    };
    ws(&mut i);
    if s.get(i) != Some(&b'[') {
        return None;
    }
    i += 1;
    let mut rows = Vec::new();
    loop {
        ws(&mut i);
        match s.get(i)? {
            b']' => break,
            b',' => {
                i += 1;
                continue;
            }
            b'[' => i += 1,
            _ => return None,
        }
        let mut row = Vec::new();
        loop {
            ws(&mut i);
            match s.get(i)? {
                b']' => {
                    i += 1;
                    break;
                }
                b',' => i += 1,
                b't' if s[i..].starts_with(b"true") => {
                    row.push(1);
                    i += 4;
                }
                b'f' if s[i..].starts_with(b"false") => {
                    row.push(0);
                    i += 5;
                }
                b'n' if s[i..].starts_with(b"null") => {
                    row.push(0);
                    i += 4;
                }
                _ => {
                    let start = i;
                    while i < s.len() && matches!(s[i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                        i += 1;
                    }
                    if start == i {
                        return None;
                    }
                    row.push(std::str::from_utf8(&s[start..i]).ok()?.parse::<f64>().ok()? as i64);
                }
            }
        }
        rows.push(row);
    }
    (!rows.is_empty()).then_some(Grid::native(rows))
}

/// 一个 JSON 对象最外层的键（日志用：地图文档里有什么）。
pub fn top_keys(json: &str) -> Vec<String> {
    let s = json.as_bytes();
    let (mut depth, mut i, mut keys) = (0usize, 0usize, Vec::new());
    let mut expect_key = false;
    while i < s.len() {
        match s[i] {
            b'"' => {
                let start = i + 1;
                i += 1;
                while i < s.len() && s[i] != b'"' {
                    i += if s[i] == b'\\' { 2 } else { 1 };
                }
                if depth == 1 && expect_key {
                    keys.push(String::from_utf8_lossy(&s[start..i.min(s.len())]).into_owned());
                    expect_key = false;
                }
            }
            b'{' | b'[' => {
                depth += 1;
                expect_key = depth == 1 && s[i] == b'{';
            }
            b'}' | b']' => depth = depth.saturating_sub(1),
            b',' if depth == 1 => expect_key = true,
            _ => {}
        }
        i += 1;
    }
    keys
}

/// 一种模式的地图。
#[derive(Clone, Debug, PartialEq)]
pub struct MapGrids {
    /// 模式（`GameModeKindV1::code`，读不到为 u32::MAX）。
    pub mode: u32,
    pub walls: Option<Grid>,
    pub bushes: Option<Grid>,
    /// 地图文档里的河流格子（没有就是 None：5v5 地图按 [`RIVER_BAND`]）。
    pub river: Option<Grid>,
    /// 哪张地图：游戏自己的（地图文档读到的），或峡谷（[`rift_map`]）。
    pub map: Map,
    /// 真墙（风、被推的人撞上的地形）：峡谷上是墙体文件本身的墙，`walls` 是它往外长一格；None 就是 `walls`。
    pub rock: Option<Grid>,
}

impl Default for MapGrids {
    fn default() -> Self {
        MapGrids { mode: 0, walls: None, bushes: None, river: None, map: Map::Native, rock: None }
    }
}

/// 地图的一条边（5v5 地图四边的石墙）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

impl MapGrids {
    pub fn moba(&self) -> bool {
        self.mode == GameModeKindV1::Moba.code()
    }

    /// 地图的边长（外面算墙）：游戏自己的地图 [`MAP_SIZE`]，峡谷 1614545。
    pub fn size(&self) -> f64 {
        match self.map {
            Map::Native => MAP_SIZE,
            Map::Rift => self.map.extent(),
        }
    }

    /// 地图四边的墙面：游戏自己的 5v5 地图是 [`MOBA_BOUNDS`]（别的模式没有）；峡谷是地图的四边（有墙体文件时四边的墙在墙格子里）。
    pub fn bounds(&self) -> Option<(f64, f64, f64, f64)> {
        match self.map {
            Map::Native => self.moba().then_some(MOBA_BOUNDS),
            Map::Rift => Some((0.0, 0.0, self.size(), self.size())),
        }
    }

    /// 河道斜带 |x - y| 的半宽：游戏自己的 5v5 地图 [`RIVER_BAND`]，峡谷按地图的大小放大（[`Map::scale`]，约 80700）。
    pub fn river_band(&self) -> f64 {
        match self.map {
            Map::Native => RIVER_BAND,
            Map::Rift => RIVER_BAND * self.map.scale(),
        }
    }

    /// 墙：墙格子、地图外、5v5 地图四边之外；峡谷的墙格子外也算（作者的格子铺在地图中间，game_places 的 `Walls::is_wall`）。
    pub fn is_wall(&self, x: f64, y: f64) -> bool {
        self.at_layer(self.walls.as_ref(), x, y)
    }

    /// 真墙（风、被推的人撞上的地形）：峡谷上看 [`MapGrids::rock`]，别处就是 [`MapGrids::is_wall`]。
    pub fn is_rock(&self, x: f64, y: f64) -> bool {
        self.at_layer(self.rock.as_ref().or(self.walls.as_ref()), x, y)
    }

    fn at_layer(&self, layer: Option<&Grid>, x: f64, y: f64) -> bool {
        let size = self.size();
        if x < 0.0 || y < 0.0 || x >= size || y >= size {
            return true;
        }
        if let Some((x0, y0, x1, y1)) = self.bounds() {
            if x < x0 || y < y0 || x > x1 || y > y1 {
                return true;
            }
        }
        match (layer, self.map) {
            (Some(g), Map::Rift) => !g.covers(x, y) || g.at(x, y),
            (walls, _) => walls.is_some_and(|g| g.at(x, y)),
        }
    }

    pub fn in_brush(&self, x: f64, y: f64) -> bool {
        self.bushes.as_ref().is_some_and(|g| g.at(x, y))
    }

    /// 在河里（地图数据的河格子，或 5v5 地图的斜带）。
    pub fn in_river(&self, x: f64, y: f64) -> bool {
        match &self.river {
            Some(g) => g.at(x, y),
            None => self.moba() && (x - y).abs() <= self.river_band(),
        }
    }

    /// (x, y) 离 5v5 地图的哪条边最近、多远（别的模式没有边）。
    pub fn edge(&self, x: f64, y: f64) -> Option<(Edge, f64)> {
        let (x0, y0, x1, y1) = self.bounds()?;
        [(Edge::Left, x - x0), (Edge::Top, y - y0), (Edge::Right, x1 - x), (Edge::Bottom, y1 - y)]
            .into_iter()
            .map(|(e, d)| (e, d.max(0.0)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// 读过的地图，按模式（0.3.2：按模式号排好；以前是 HashMap，平手时挑哪张看它的遍历顺序）。
static MAPS: Mutex<BTreeMap<u32, Arc<MapGrids>>> = Mutex::new(BTreeMap::new());
static SEEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// 读过的地图（每种模式一张），按模式号排（5v5 在前）。
pub fn maps() -> Vec<Arc<MapGrids>> {
    MAPS.lock().unwrap_or_else(|e| e.into_inner()).values().cloned().collect()
}

/// 当前对局的地图：站进墙里的单位最少的那张（卡密尔附加包的挑法）；只有一张就用它；平手时 `maps` 里在前的那张（[`maps`]
/// 按模式号排好，同样的几张地图每份模拟挑的都一样）。
pub fn pick_map(points: &[Pt], maps: &[Arc<MapGrids>]) -> Option<Arc<MapGrids>> {
    maps.iter()
        .min_by_key(|m| m.walls.as_ref().map_or(usize::MAX / 2, |w| points.iter().filter(|p| w.at(p.0, p.1)).count()))
        .cloned()
}

/// 身边 `reach` 内三种地形各自最近的距离（没有为 None）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Near {
    pub grass: Option<f64>,
    pub rock: Option<f64>,
    pub river: Option<f64>,
}

/// 河道上离 (x, y) 最近的点和距离（地图数据的河格子，或 5v5 地图的斜带）。
pub fn river_point(m: &MapGrids, x: f64, y: f64, reach: f64) -> Option<(f64, Pt)> {
    match &m.river {
        Some(g) => g.nearest(x, y, reach),
        None if m.moba() => {
            let s = x - y;
            let over = (s.abs() - m.river_band()).max(0.0);
            let d = over / std::f64::consts::SQRT_2;
            // step back across the band's edge along (-1, 1) (s > 0) or (1, -1) (s < 0)
            let k = s.signum() * over / 2.0;
            (d <= reach).then_some((d, (x - k, y + k)))
        }
        None => None,
    }
}

/// 地图四边上离 (x, y) 最近的点和距离（5v5 地图）。
pub fn edge_point(m: &MapGrids, x: f64, y: f64, reach: f64) -> Option<(f64, Pt)> {
    let (e, d) = m.edge(x, y)?;
    let (x0, y0, x1, y1) = m.bounds()?;
    let p = match e {
        Edge::Left => (x0, y),
        Edge::Top => (x, y0),
        Edge::Right => (x1, y),
        Edge::Bottom => (x, y1),
    };
    (d <= reach).then_some((d, p))
}

/// (x, y) 身边的地形：草丛格子、墙格子（5v5 地图还有四边的墙面）、河流（格子，或 5v5 地图的斜带）。
pub fn near(m: &MapGrids, x: f64, y: f64, reach: f64) -> Near {
    let grass = m.bushes.as_ref().and_then(|g| g.dist(x, y, reach));
    let mut rock = m.walls.as_ref().and_then(|g| g.dist(x, y, reach));
    let river = river_point(m, x, y, reach).map(|(d, _)| d);
    if let Some((edge, _)) = edge_point(m, x, y, reach) {
        if rock.is_none_or(|r| edge < r) {
            rock = Some(edge);
        }
    }
    Near { grass, rock, river }
}

/// 地形的种类（方圆塑令拿哪种元素）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Brush,
    River,
    Wall,
}

/// 某种地形离 (x, y) 最近的一点（`reach` 内）：(距离，那一点)。墙算上 5v5 地图的四边。
pub fn nearest_point(m: &MapGrids, kind: Kind, x: f64, y: f64, reach: f64) -> Option<(f64, Pt)> {
    match kind {
        Kind::Brush => m.bushes.as_ref().and_then(|g| g.nearest(x, y, reach)),
        Kind::River => river_point(m, x, y, reach),
        Kind::Wall => {
            let cell = m.walls.as_ref().and_then(|g| g.nearest(x, y, reach));
            let edge = edge_point(m, x, y, reach);
            match (cell, edge) {
                (Some(a), Some(b)) => Some(if b.0 < a.0 { b } else { a }),
                (a, b) => a.or(b),
            }
        }
    }
}

/// 从 `at` 沿 `dir` 走 `reach`（身体半径 `body`）：`Some(走多远)` 路上撞墙（停在墙前 `body` + 1000），`None` 一路没墙
/// （同薇恩附加包的 wall_travel）。撞的是真墙（[`MapGrids::is_rock`]）；峡谷上停的地方在长出来的那一圈里，就沿来路退到圈外。
pub fn wall_travel(m: &MapGrids, at: Pt, dir: Pt, reach: f64, body: f64) -> Option<f64> {
    let mut s = STEP;
    while s <= reach + body + 0.5 {
        if m.is_rock(at.0 + dir.0 * s, at.1 + dir.1 * s) {
            let mut len = (s - body - 1_000.0).max(0.0);
            if m.rock.is_some() {
                while len > 0.0 && m.is_wall(at.0 + dir.0 * len, at.1 + dir.1 * len) {
                    len = (len - STEP).max(0.0);
                }
            }
            return Some(len);
        }
        s += STEP;
    }
    None
}

/// 惊才绝景的风走过的路。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blast {
    pub from: Pt,
    pub dir: Pt,
    /// 停在哪（撞墙前最后一个空地方，或走满）。
    pub stop: Pt,
    /// 撞上的墙那一点（没撞墙为 None）。
    pub wall: Option<Pt>,
    /// 路过的草丛格子（按先后）和第一次进草丛的地方。
    pub brush: Vec<(i64, i64)>,
    pub brush_at: Option<Pt>,
    /// 第一次进河的地方。
    pub river: Option<Pt>,
}

/// 风从 `from` 沿 `dir` 走 `len`，碰到第一面墙就停（真墙，[`MapGrids::is_rock`]），记下路过的草丛和河。
pub fn windblast(m: &MapGrids, from: Pt, dir: Pt, len: f64) -> Blast {
    let mut b = Blast { from, dir, stop: from, ..Blast::default() };
    let mut s = STEP;
    while s <= len + 0.5 {
        let q = (from.0 + dir.0 * s, from.1 + dir.1 * s);
        if m.is_rock(q.0, q.1) {
            b.wall = Some(q);
            break;
        }
        b.stop = q;
        if m.in_brush(q.0, q.1) {
            let c = m.bushes.as_ref().map_or_else(|| cell_of(q.0, q.1), |g| g.cell_of(q.0, q.1));
            if !b.brush.contains(&c) {
                b.brush.push(c);
            }
            b.brush_at.get_or_insert(q);
        }
        if b.river.is_none() && m.in_river(q.0, q.1) {
            b.river = Some(q);
        }
        s += STEP;
    }
    b
}

/// 冲击波走的地形。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shock {
    pub stop: Pt,
    /// 撞上的那面墙：连着的墙格子里离停点 `span` 内的。
    pub wall: Vec<(i64, i64)>,
    /// 撞上的是地图的边：哪条边。
    pub edge: Option<Edge>,
    /// 路过的草丛连着的那几片。
    pub brush: Vec<(i64, i64)>,
    pub brush_at: Option<Pt>,
    /// 进河的地方。
    pub river: Option<Pt>,
}

/// A single terrain shockwave visual anchor along a wall outer contour, brush patch, or river band.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisualSpot {
    pub kind: Kind,
    /// Placement point on walkable ground (for walls, pushed outward along the local boundary normal).
    pub at: Pt,
    /// Geodesic arc distance along the terrain from the impact origin (0.0 at impact), used to propagate
    /// the Stage-1 wall-wrap wave symmetrically clockwise and counter-clockwise around curved walls.
    pub travel: f64,
}

/// Outward unit normal of wall cell `(cx, cy)` pointing into adjacent walkable ground.
/// Returns `None` for interior wall cells that do not touch any walkable 4-neighbor.
fn wall_outward_normal(m: &MapGrids, g: &Grid, cx: i64, cy: i64) -> Option<Pt> {
    let mut ortho_open = None;
    let (mut nx, mut ny) = (0.0_f64, 0.0_f64);
    for dy in -1..=1 {
        for dx in -1..=1 {
            if (dx, dy) == (0, 0) {
                continue;
            }
            let c = g.centre((cx + dx, cy + dy));
            if !m.is_wall(c.0, c.1) {
                let ortho = dx == 0 || dy == 0;
                if ortho && ortho_open.is_none() {
                    ortho_open = Some((dx as f64, dy as f64));
                }
                let w = if ortho { 1.0 } else { 0.5 };
                nx += dx as f64 * w;
                ny += dy as f64 * w;
            }
        }
    }
    let first = ortho_open?;
    let len = (nx * nx + ny * ny).sqrt();
    if len > 1e-6 {
        Some((nx / len, ny / len))
    } else {
        Some(first)
    }
}

/// Place a wall-edge visual cleanly on walkable ground hugging cell `c` along `normal`.
fn wall_rim_point(m: &MapGrids, g: &Grid, c: (i64, i64), normal: Pt, blast_dir: Pt) -> Pt {
    let cc = g.centre(c);
    let half = g.cell * 0.5;
    for push in [half + 2_500.0, half + 5_500.0, g.cell + 4_000.0] {
        let p = (cc.0 + normal.0 * push, cc.1 + normal.1 * push);
        if !m.is_wall(p.0, p.1) {
            return p;
        }
    }
    for d in [2_500.0, 5_500.0, 10_500.0] {
        let p = (cc.0 - blast_dir.0 * d, cc.1 - blast_dir.1 * d);
        if !m.is_wall(p.0, p.1) {
            return p;
        }
    }
    cc
}

/// Collect subdivided outer-face samples along every exposed wall edge of coarse grids (e.g. Native 5v5
/// `32,000`-unit cells), ordered by geodesic perimeter distance around the rock polygon from `stop`.
/// Handles 1-cell-thick walls cleanly: both front and back faces are exposed and wrapped continuously around corners.
fn coarse_wall_perimeter(m: &MapGrids, g: &Grid, wall_cells: &[(i64, i64)], stop: Pt, blast_dir: Pt, wall_gap: f64, wall_cap: usize) -> Vec<VisualSpot> {
    // Each exposed face of a cell (cx, cy) along orthogonal normal (dx, dy) is a directed boundary segment
    // connecting two integer grid vertices v0 -> v1 (with outward normal (dx, dy)).
    #[derive(Clone, Copy)]
    struct EdgeSeg {
        v0: (i64, i64),
        v1: (i64, i64),
        mid: Pt,
        normal: Pt,
        p0: Pt,
        p1: Pt,
    }
    let mut segs: Vec<EdgeSeg> = Vec::new();
    let push_out = 3_000.0;
    let c = g.cell;
    let (ox, oy) = g.origin;
    let vertex_pt = |vx: i64, vy: i64| (ox + vx as f64 * c, oy + vy as f64 * c);

    for &(cx, cy) in wall_cells {
        // 4 orthogonal faces: (dx, dy, v0, v1)
        let faces = [
            (0_i64, -1_i64, (cx, cy), (cx + 1, cy)),         // Top
            (1, 0, (cx + 1, cy), (cx + 1, cy + 1)),          // Right
            (0, 1, (cx + 1, cy + 1), (cx, cy + 1)),          // Bottom
            (-1, 0, (cx, cy + 1), (cx, cy)),                 // Left
        ];
        for (dx, dy, v0, v1) in faces {
            let nb = g.centre((cx + dx, cy + dy));
            if m.is_wall(nb.0, nb.1) {
                continue;
            }
            let a = vertex_pt(v0.0, v0.1);
            let b = vertex_pt(v1.0, v1.1);
            let n = (dx as f64, dy as f64);
            let mid = ((a.0 + b.0) * 0.5 + n.0 * push_out, (a.1 + b.1) * 0.5 + n.1 * push_out);
            segs.push(EdgeSeg { v0, v1, mid, normal: n, p0: a, p1: b });
        }
    }
    if segs.is_empty() {
        return vec![VisualSpot { kind: Kind::Wall, at: stop, travel: 0.0 }];
    }

    // Build vertex -> touching edge indices for continuous perimeter adjacency around 90° corners
    let mut at_vertex: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        at_vertex.entry(s.v0).or_default().push(i);
        at_vertex.entry(s.v1).or_default().push(i);
    }

    // Seed = exposed edge closest to `stop` (preferring the face opposing `blast_dir` on ties!)
    let seed = (0..segs.len())
        .min_by(|&a, &b| {
            let da = dist(segs[a].mid, stop);
            let db = dist(segs[b].mid, stop);
            let face_a = segs[a].normal.0 * (-blast_dir.0) + segs[a].normal.1 * (-blast_dir.1);
            let face_b = segs[b].normal.0 * (-blast_dir.0) + segs[b].normal.1 * (-blast_dir.1);
            // Slightly prefer the face facing Qiyana's incoming windblast when distances are nearly equal
            (da - face_a * 2_000.0).total_cmp(&(db - face_b * 2_000.0))
        })
        .unwrap_or(0);

    // Dijkstra over perimeter edge segments
    let mut best_d: Vec<u64> = vec![u64::MAX; segs.len()];
    let mut heap: BinaryHeap<(Reverse<u64>, usize)> = BinaryHeap::new();
    best_d[seed] = 0;
    heap.push((Reverse(0), seed));
    while let Some((Reverse(cur), u)) = heap.pop() {
        if cur > best_d[u] {
            continue;
        }
        for v in [segs[u].v0, segs[u].v1] {
            if let Some(nbs) = at_vertex.get(&v) {
                for &w in nbs {
                    if w == u {
                        continue;
                    }
                    let step = dist(segs[u].mid, segs[w].mid).round().max(1.0) as u64;
                    let nd = cur.saturating_add(step);
                    if nd < best_d[w] {
                        best_d[w] = nd;
                        heap.push((Reverse(nd), w));
                    }
                }
            }
        }
    }

    // Subdivide every reached edge segment into 2 evenly spaced points (t = 0.25, 0.75) for lush overlap
    let mut cands: Vec<(f64, Pt)> = Vec::with_capacity(segs.len() * 2);
    for (i, s) in segs.iter().enumerate() {
        if best_d[i] == u64::MAX {
            continue;
        }
        let base_t = best_d[i] as f64;
        for frac in [0.25_f64, 0.75_f64] {
            let ex = s.p0.0 + (s.p1.0 - s.p0.0) * frac;
            let ey = s.p0.1 + (s.p1.1 - s.p0.1) * frac;
            let mut p = (ex + s.normal.0 * push_out, ey + s.normal.1 * push_out);
            if m.is_wall(p.0, p.1) {
                p = (ex + s.normal.0 * (push_out * 2.0), ey + s.normal.1 * (push_out * 2.0));
            }
            if !m.is_wall(p.0, p.1) {
                // Fine-tune travel by local distance along the segment from stop on seed edge
                let tr = if i == seed { dist(p, stop) } else { base_t + dist(p, s.mid) * 0.5 };
                cands.push((tr, p));
            }
        }
    }
    cands.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1 .1.total_cmp(&b.1 .1)).then_with(|| a.1 .0.total_cmp(&b.1 .0)));

    let impact_at = if !m.is_wall(stop.0, stop.1) { stop } else { segs[seed].mid };
    let mut picked = Vec::with_capacity(wall_cap);
    picked.push(VisualSpot { kind: Kind::Wall, at: impact_at, travel: 0.0 });
    for (travel, p) in cands {
        if picked.len() >= wall_cap {
            break;
        }
        if picked.iter().all(|q| dist(p, q.at) >= wall_gap) {
            picked.push(VisualSpot { kind: Kind::Wall, at: p, travel });
        }
    }
    picked
}

impl Shock {
    /// 什么地形都没有（风只吹开人）。
    pub fn none(&self) -> bool {
        self.wall.is_empty() && self.edge.is_none() && self.brush.is_empty() && self.river.is_none()
    }

    /// 站在 (x, y)、身体 `r` 的单位被冲击波打到吗：离这股冲击波起点（停点、进草丛、进河的地方）多远；打不到为 None。
    pub fn caught(&self, m: &MapGrids, x: f64, y: f64, r: f64, border: f64, span: f64) -> Option<f64> {
        let at = (x, y);
        let mut best: Option<f64> = None;
        let mut take = |d: f64| {
            if best.is_none_or(|b| d < b) {
                best = Some(d);
            }
        };
        // how far (x, y) is from a cell of `g` (the game's own cells when that grid is gone)
        let off_cell = |g: Option<&Grid>, (cx, cy): (i64, i64)| match g {
            Some(g) => g.to_cell(cx, cy, x, y).0,
            None => to_cell(cx, cy, x, y).0,
        };
        // the wall it reached: within `border` (+ the body) of its cells
        if self.wall.iter().any(|&c| off_cell(m.walls.as_ref(), c) <= border + r) {
            take(dist(at, self.stop));
        }
        // the map's edge: within `border` of that edge, `span` along it from the stop point
        if let (Some(e), Some((x0, y0, x1, y1))) = (self.edge, m.bounds()) {
            let (off, along, s_along) = match e {
                Edge::Left => (x - x0, y, self.stop.1),
                Edge::Top => (y - y0, x, self.stop.0),
                Edge::Right => (x1 - x, y, self.stop.1),
                Edge::Bottom => (y1 - y, x, self.stop.0),
            };
            if off <= border + r && (along - s_along).abs() <= span {
                take(dist(at, self.stop));
            }
        }
        // the brush it crossed: in those cells (the centre within half a body of them)
        if let Some(b0) = self.brush_at {
            if self.brush.iter().any(|&c| off_cell(m.bushes.as_ref(), c) <= r * 0.5) {
                take(dist(at, b0));
            }
        }
        // the river it crossed: in the river, `span` along it from where the wind went in
        if let Some(c) = self.river {
            let inside = match &m.river {
                Some(g) => g.dist(x, y, r * 0.5).is_some(),
                None => ((x - y).abs() - m.river_band()) / std::f64::consts::SQRT_2 <= r * 0.5,
            };
            let along = |p: Pt| (p.0 + p.1) / std::f64::consts::SQRT_2;
            let near_enough = match &m.river {
                Some(_) => dist(at, c) <= span,
                None => (along(at) - along(c)).abs() <= span,
            };
            if inside && near_enough {
                take(dist(at, c));
            }
        }
        best
    }

    /// 冲击波的画面放在哪几处（最多 `cap` 处）：墙边、草丛格子的中间、河道上交点前后。墙边：游戏自己的地图取停点旁边的头
    /// `cap / 2` 格（一格 32000，离停点 [`PIC_GAP`] 外的）；峡谷的墙格子小（约 5454），顺着墙取离停点、彼此都在 `PIC_GAP` 外的。
    pub fn spots(&self, m: &MapGrids, span: f64, cap: usize) -> Vec<(Kind, Pt)> {
        let mut out = Vec::new();
        let near_stop = |c: (i64, i64)| match m.walls.as_ref() {
            Some(g) => g.to_cell(c.0, c.1, self.stop.0, self.stop.1).1,
            None => to_cell(c.0, c.1, self.stop.0, self.stop.1).1,
        };
        let centre = |c: (i64, i64)| match m.bushes.as_ref() {
            Some(g) => g.centre(c),
            None => ((c.0 as f64 + 0.5) * CELL, (c.1 as f64 + 0.5) * CELL),
        };
        if !self.wall.is_empty() || self.edge.is_some() {
            out.push((Kind::Wall, self.stop));
        }
        if let (Some(edge), Some((x0, y0, x1, y1))) = (self.edge, m.bounds()) {
            let travel = [span / 3.0, span * 2.0 / 3.0];
            for d in travel.into_iter().flat_map(|d| [-d, d]) {
                let p = match edge {
                    Edge::Left | Edge::Right => (self.stop.0, (self.stop.1 + d).clamp(y0, y1)),
                    Edge::Top | Edge::Bottom => ((self.stop.0 + d).clamp(x0, x1), self.stop.1),
                };
                if dist(p, self.stop) > PIC_GAP && !out.iter().any(|&(_, q)| dist(p, q) < PIC_GAP * 0.5) {
                    out.push((Kind::Wall, p));
                }
            }
        }
        if m.map == Map::Native {
            for &c in self.wall.iter().take(cap / 2) {
                let p = near_stop(c);
                if dist(p, self.stop) > PIC_GAP {
                    out.push((Kind::Wall, p));
                }
            }
        } else {
            let mut picked: Vec<Pt> = Vec::new();
            for &c in &self.wall {
                if picked.len() >= cap / 2 {
                    break;
                }
                let p = near_stop(c);
                if dist(p, self.stop) > PIC_GAP && picked.iter().all(|&q| dist(p, q) > PIC_GAP) {
                    picked.push(p);
                }
            }
            out.extend(picked.into_iter().map(|p| (Kind::Wall, p)));
        }
        for &c in &self.brush {
            out.push((Kind::Brush, centre(c)));
        }
        if let Some(c) = self.river {
            let k = span / 2.0 / std::f64::consts::SQRT_2;
            out.push((Kind::River, c));
            out.push((Kind::River, (c.0 + k, c.1 + k)));
            out.push((Kind::River, (c.0 - k, c.1 - k)));
        }
        out.truncate(cap);
        out
    }

    /// LoL-accurate terrain shockwave visual anchors:
    /// - **Walls**: traces ONLY the outer boundary cells (skipping buried interior rock cells), computes
    ///   geodesic arc distance along the perimeter starting from the impact face (automatically wrapping
    ///   both clockwise and counter-clockwise around curved walls such as Baron/Dragon pit), and pushes
    ///   each spot cleanly onto walkable ground along its local outward normal.
    /// - **Brush**: evenly covers the whole connected brush patch (instead of stacking fine Rift cells on
    ///   one spot).
    /// - **River**: evenly chains glacial eruptions along the river band up to `span`.
    pub fn visual_spots(&self, m: &MapGrids, blast_dir: Pt, span: f64, wall_cap: usize, extra_cap: usize) -> Vec<VisualSpot> {
        let mut out = Vec::new();
        let wall_gap = if m.map == Map::Rift { 27_000.0 } else { 16_000.0 };
        let brush_gap = if m.map == Map::Rift { 30_000.0 } else { 24_000.0 };
        let river_gap = if m.map == Map::Rift { 36_000.0 } else { 30_000.0 };

        // ---- 1. Grid wall outer contour ----
        if wall_cap > 0 && !self.wall.is_empty() {
            if let Some(g) = m.walls.as_ref() {
                if g.cell >= 16_000.0 {
                    // Coarse grid (Native 5v5 32k tiles): subdivide every exposed wall face so 1-cell-thick walls
                    // wrap smoothly on BOTH sides and around 90° corners with zero gaps.
                    out.extend(coarse_wall_perimeter(m, g, &self.wall, self.stop, blast_dir, wall_gap, wall_cap));
                } else {
                    // Fine grid (Summoner's Rift 5.45k tiles): trace outer boundary cells with Dijkstra arc length
                    let mut boundary: HashMap<(i64, i64), Pt> = HashMap::new();
                    for &c in &self.wall {
                        if let Some(n) = wall_outward_normal(m, g, c.0, c.1) {
                            boundary.insert(c, n);
                        }
                    }
                    if let Some((&seed, &seed_n)) = boundary
                        .iter()
                        .min_by(|(a, _), (b, _)| {
                            dist(g.centre(**a), self.stop)
                                .total_cmp(&dist(g.centre(**b), self.stop))
                                .then_with(|| a.1.cmp(&b.1))
                                .then_with(|| a.0.cmp(&b.0))
                        })
                    {
                        // 8-neighbor Dijkstra along ONLY outer boundary cells -> symmetric CW & CCW arc length
                        let step_ortho = g.cell.round().max(1.0) as u64;
                        let step_diag = (g.cell * std::f64::consts::SQRT_2).round().max(1.0) as u64;
                        let mut best_d: HashMap<(i64, i64), u64> = HashMap::with_capacity(boundary.len());
                        let mut heap: BinaryHeap<(Reverse<u64>, i64, i64)> = BinaryHeap::new();
                        best_d.insert(seed, 0);
                        heap.push((Reverse(0), seed.0, seed.1));
                        while let Some((Reverse(cur), cx, cy)) = heap.pop() {
                            if best_d.get(&(cx, cy)).is_some_and(|&d| cur > d) {
                                continue;
                            }
                            for dy in -1..=1 {
                                for dx in -1..=1 {
                                    if (dx, dy) == (0, 0) {
                                        continue;
                                    }
                                    let nb = (cx + dx, cy + dy);
                                    if !boundary.contains_key(&nb) {
                                        continue;
                                    }
                                    let step = if dx == 0 || dy == 0 { step_ortho } else { step_diag };
                                    let nd = cur.saturating_add(step);
                                    if best_d.get(&nb).is_none_or(|&old| nd < old) {
                                        best_d.insert(nb, nd);
                                        heap.push((Reverse(nd), nb.0, nb.1));
                                    }
                                }
                            }
                        }
                        let mut ordered: Vec<((i64, i64), f64)> =
                            best_d.into_iter().map(|(c, d)| (c, d as f64)).collect();
                        ordered.sort_by(|(ca, da), (cb, db)| {
                            da.total_cmp(db).then_with(|| ca.1.cmp(&cb.1)).then_with(|| ca.0.cmp(&cb.0))
                        });
                        let mut picked: Vec<VisualSpot> = Vec::with_capacity(wall_cap);
                        let impact_at = if !m.is_wall(self.stop.0, self.stop.1) {
                            self.stop
                        } else {
                            wall_rim_point(m, g, seed, seed_n, blast_dir)
                        };
                        picked.push(VisualSpot { kind: Kind::Wall, at: impact_at, travel: 0.0 });
                        for (cell, travel) in ordered {
                            if picked.len() >= wall_cap {
                                break;
                            }
                            let normal = boundary[&cell];
                            let p = wall_rim_point(m, g, cell, normal, blast_dir);
                            if picked.iter().all(|q| dist(p, q.at) >= wall_gap) {
                                picked.push(VisualSpot { kind: Kind::Wall, at: p, travel });
                            }
                        }
                        out.extend(picked);
                    } else {
                        out.push(VisualSpot { kind: Kind::Wall, at: self.stop, travel: 0.0 });
                    }
                }
            }
        } else if wall_cap > 0 {
            // ---- 1b. Map border wall ----
            if let (Some(edge), Some((x0, y0, x1, y1))) = (self.edge, m.bounds()) {
                let inset = 4_000.0;
                let edge_pt = |offset: f64| match edge {
                    Edge::Left => (x0 + inset, (self.stop.1 + offset).clamp(y0 + inset, y1 - inset)),
                    Edge::Right => (x1 - inset, (self.stop.1 + offset).clamp(y0 + inset, y1 - inset)),
                    Edge::Top => ((self.stop.0 + offset).clamp(x0 + inset, x1 - inset), y0 + inset),
                    Edge::Bottom => ((self.stop.0 + offset).clamp(x0 + inset, x1 - inset), y1 - inset),
                };
                let mut picked = vec![VisualSpot { kind: Kind::Wall, at: edge_pt(0.0), travel: 0.0 }];
                let mut d = wall_gap;
                while d <= span + 1.0 && picked.len() < wall_cap {
                    for sgn in [-1.0, 1.0] {
                        if picked.len() >= wall_cap {
                            break;
                        }
                        let p = edge_pt(sgn * d);
                        if picked.iter().all(|q| dist(p, q.at) >= wall_gap * 0.7) {
                            picked.push(VisualSpot { kind: Kind::Wall, at: p, travel: d });
                        }
                    }
                    d += wall_gap;
                }
                out.extend(picked);
            }
        }

        // ---- 2. Connected brush patch (evenly spaced across the whole patch) ----
        if extra_cap > 0 && !self.brush.is_empty() {
            let b0 = self.brush_at.unwrap_or(self.stop);
            let centre = |c: (i64, i64)| match m.bushes.as_ref() {
                Some(g) => g.centre(c),
                None => ((c.0 as f64 + 0.5) * CELL, (c.1 as f64 + 0.5) * CELL),
            };
            let mut cells: Vec<(Pt, f64, (i64, i64))> =
                self.brush.iter().map(|&c| { let p = centre(c); (p, dist(p, b0), c) }).collect();
            cells.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.2 .1.cmp(&b.2 .1)).then_with(|| a.2 .0.cmp(&b.2 .0)));
            let mut picked: Vec<VisualSpot> = Vec::with_capacity(extra_cap);
            for (p, d, _) in cells {
                if picked.len() >= extra_cap {
                    break;
                }
                if picked.iter().all(|q| dist(p, q.at) >= brush_gap) {
                    picked.push(VisualSpot { kind: Kind::Brush, at: p, travel: d });
                }
            }
            out.extend(picked);
        }

        // ---- 3. River band (chain of glacial bursts along diagonal) ----
        if extra_cap > 0 {
            if let Some(c) = self.river {
                let rcap = extra_cap.min(7);
                let mut picked = vec![VisualSpot { kind: Kind::River, at: c, travel: 0.0 }];
                let mut d = river_gap;
                while d <= span * 0.85 + 1.0 && picked.len() < rcap {
                    let k = d / std::f64::consts::SQRT_2;
                    for sgn in [1.0, -1.0] {
                        if picked.len() >= rcap {
                            break;
                        }
                        let p = (c.0 + sgn * k, c.1 + sgn * k);
                        if !m.is_wall(p.0, p.1) {
                            picked.push(VisualSpot { kind: Kind::River, at: p, travel: d });
                        }
                    }
                    d += river_gap;
                }
                out.extend(picked);
            }
        }

        out
    }
}

/// 风停下后冲击波沿哪些地形走（`span`：沿墙、沿河走多远）。
pub fn shockwave(m: &MapGrids, b: &Blast, span: f64) -> Shock {
    let mut s = Shock { stop: b.stop, brush_at: b.brush_at, river: b.river, ..Shock::default() };
    if let Some(w) = b.wall {
        // the wall cell it struck (a cell of that map's own grid), else the map's edge
        let struck = m.walls.as_ref().map(|g| (g, g.cell_of(w.0, w.1))).filter(|(g, c)| g.has(c.0, c.1));
        match struck {
            Some((g, cell)) => {
                let stop = b.stop;
                s.wall = g.flood(&[cell], g.cells_for(WALL_CAP), |cx, cy| g.to_cell(cx, cy, stop.0, stop.1).0 <= span);
            }
            None => s.edge = m.edge(w.0, w.1).map(|(e, _)| e),
        }
    }
    if let Some(g) = m.bushes.as_ref() {
        s.brush = g.flood(&b.brush, g.cells_for(BRUSH_CAP), |_, _| true);
    }
    s
}

/// 峡谷的地图（第一次用到时从 game_places 的墙格子换算一次：约 8.7 万格，不每 tick 重建）。
static RIFT_MAP: LazyLock<Arc<MapGrids>> =
    LazyLock::new(|| Arc::new(rift_layers(places::rift_walls(), places::rift_ground(), places::rift_bushes())));
/// 日志里写过峡谷那一行（每次启动一次）。
static RIFT_SAID: AtomicBool = AtomicBool::new(false);

/// 峡谷的地形：墙是 `walls`（game_places 读的作者的墙格子；None：没有墙体文件，一面墙都不知道，只有地图四边外算墙），草丛是
/// `bushes`（0.1.65 起作者的草丛资料，换到墙格那么大的格子上；None：没有资料，只有艾翁的草丛给草元素），没有河流格子
/// （河道按放大的斜带，[`MapGrids::river_band`]）。
pub fn rift_grids(walls: Option<&Walls>, bushes: Option<&Walls>) -> MapGrids {
    MapGrids { mode: GameModeKindV1::Moba.code(), walls: walls.map(Grid::from_walls), bushes: bushes.map(Grid::from_walls), river: None,
               map: Map::Rift, rock: None }
}

/// 峡谷的两层：真墙（`rock`，墙体文件）给风和被推的人撞，墙往外长一格（`ground`）给站位、W 和冲击波。缺一层就只用另一层
/// （和以前一样）。
pub fn rift_layers(rock: Option<&Walls>, ground: Option<&Walls>, bushes: Option<&Walls>) -> MapGrids {
    match (rock, ground) {
        (Some(r), Some(g)) if r.cells.len() == g.cells.len() && r.cell == g.cell && r.origin == g.origin => {
            MapGrids { rock: Some(Grid::from_walls(r)), ..rift_grids(Some(g), bushes) }
        }
        (_, Some(g)) => rift_grids(Some(g), bushes),
        (r, None) => rift_grids(r, bushes),
    }
}

/// 峡谷的地图（[`rift_layers`] 换算一次）；第一次碰到峡谷时在日志里记一行。
pub fn rift_map() -> Arc<MapGrids> {
    let m = RIFT_MAP.clone();
    if !RIFT_SAID.swap(true, Ordering::Relaxed) {
        let walls = m.walls.as_ref().map_or("none known - only the map's edges are wall".to_string(), |g| {
            let rock = m.rock.as_ref().map_or("rock layer missing".to_string(), |r| format!("the wind hits {} rock cells", r.count()));
            format!("{} wall cells of {:.1} grown by a cell, {rock}", g.count(), g.cell)
        });
        let brush = m.bushes.as_ref().map_or("no brush data file - only Ivern's brush gives grass".to_string(),
                                             |g| format!("{} brush cells of {:.1}", g.count(), g.cell));
        wlog(format!("== Rift: W and R read the Rift's walls ({walls}) and brush ({brush}), the river \
                      = the diagonal band |x - y| <= {:.0}; {} ==", m.river_band(), places::rift_status()));
    }
    m
}

/// 地图自定义钩子：读墙、草丛和河流，不改地图。
pub struct TerrainReader;

impl TerrainReader {
    /// 合集里和别的读图钩子一起调用（一个 mod 只能注册一个）。
    pub fn read(mode: Option<GameModeKindV1>, doc: &StableJsonDoc<'_>) {
        let code = mode.map_or(u32::MAX, |m| m.code());
        let grid = |keys: &[&'static str]| keys.iter().find_map(|k| doc.get_json(k).as_deref().and_then(parse_grid).map(|g| (*k, g)));
        let walls = doc.get_json("walls").as_deref().and_then(parse_grid);
        let bushes = grid(&BUSH_KEYS);
        let river = grid(&RIVER_KEYS);
        let first = {
            let mut d = SEEN.lock().unwrap_or_else(|e| e.into_inner());
            !d.contains(&code) && {
                d.push(code);
                true
            }
        };
        let m = MapGrids { mode: code, walls, bushes: bushes.as_ref().map(|b| b.1.clone()), river: river.as_ref().map(|r| r.1.clone()),
                           map: Map::Native, rock: None };
        if first {
            let river_said = match &river {
                Some((k, g)) => format!("river under `{k}`, {} cells", g.count()),
                None => {
                    let keys = top_keys(&doc.get_json("").unwrap_or_default());
                    let band = if m.moba() { format!("the 5v5 diagonal band |x - y| <= {RIVER_BAND}") } else { "none".into() };
                    format!("river NOT in the map data (keys {keys:?}) - {band}")
                }
            };
            wlog(format!(
                "== map mode={code}: walls {}, bushes {}, {river_said} ==",
                m.walls.as_ref().map_or("NOT FOUND".into(), |g| format!("{} cells", g.count())),
                bushes.as_ref().map_or("NOT FOUND".into(), |(k, g)| format!("under `{k}`, {} cells", g.count())),
            ));
        }
        MAPS.lock().unwrap_or_else(|e| e.into_inner()).insert(code, Arc::new(m));
    }
}

impl StableMapCustomizer for TerrainReader {
    fn customize(&self, mode: Option<GameModeKindV1>, doc: &mut StableJsonDoc<'_>) {
        TerrainReader::read(mode, doc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moba(walls: &[&str], bushes: &[&str]) -> MapGrids {
        MapGrids { mode: GameModeKindV1::Moba.code(), walls: Some(Grid::from_rows(walls)), bushes: Some(Grid::from_rows(bushes)), river: None,
                   map: Map::Native, rock: None }
    }

    /// A 30 x 30 map: `#` at the listed cells.
    fn rows(cells: &[(usize, usize)]) -> Vec<String> {
        (0..30).map(|y| (0..30).map(|x| if cells.contains(&(x, y)) { '#' } else { '.' }).collect()).collect()
    }

    fn map30(walls: &[(usize, usize)], bushes: &[(usize, usize)]) -> MapGrids {
        let w = rows(walls);
        let b = rows(bushes);
        let wr: Vec<&str> = w.iter().map(|s| s.as_str()).collect();
        let br: Vec<&str> = b.iter().map(|s| s.as_str()).collect();
        moba(&wr, &br)
    }

    fn c(cx: f64, cy: f64) -> Pt {
        (cx * CELL, cy * CELL)
    }

    #[test]
    fn distances_to_cells() {
        let g = parse_grid("[[0,0,0],[0,0,1]]").unwrap();
        assert_eq!(g.dist(CELL * 2.5, CELL * 1.5, 1.0), Some(0.0)); // inside
        assert_eq!(g.dist(CELL * 1.5, CELL * 1.5, CELL), Some(CELL * 0.5)); // half a cell to its left side
        assert_eq!(g.dist(CELL * 0.5, CELL * 0.5, CELL), None); // out of reach
        assert_eq!(g.nearest(CELL * 1.5, CELL * 1.5, CELL), Some((CELL * 0.5, (CELL * 2.0, CELL * 1.5))));
    }

    #[test]
    fn the_river_band_and_the_edges() {
        let m = moba(&["....", "....", "....", "...."], &["....", "....", "....", "...."]);
        // on the diagonal: in the river; beside it but within the band: in the river too
        assert_eq!(near(&m, 480_000.0, 480_000.0, 64_000.0).river, Some(0.0));
        assert_eq!(near(&m, 500_000.0, 470_000.0, 64_000.0).river, Some(0.0));
        // far off the diagonal: no river
        assert_eq!(near(&m, 700_000.0, 300_000.0, 64_000.0).river, None);
        // by the map's top edge: a wall (rock)
        assert_eq!(near(&m, 300_000.0, 40_000.0, 64_000.0).rock, Some(14_000.0));
        // another mode has no river band and no edges
        let other = MapGrids { mode: GameModeKindV1::DeathMatch.code(), ..m };
        assert_eq!(near(&other, 480_000.0, 480_000.0, 64_000.0), Near::default());
    }

    #[test]
    fn the_nearest_point_of_each_terrain() {
        let m = map30(&[(10, 10)], &[(14, 14)]);
        // the river: off the band by 20000 on |x - y|: back across its edge along the perpendicular
        let (d, p) = nearest_point(&m, Kind::River, 400_000.0, 332_000.0, 64_000.0).unwrap();
        assert!((d - 20_000.0 / std::f64::consts::SQRT_2).abs() < 1.0);
        assert!(((p.0 - p.1) - RIVER_BAND).abs() < 1.0, "on the band's edge: {p:?}");
        // a wall cell, and the map's edge when it is nearer
        let (d, p) = nearest_point(&m, Kind::Wall, c(9.5, 10.5).0, c(9.5, 10.5).1, 64_000.0).unwrap();
        assert_eq!((d, p), (CELL * 0.5, (CELL * 10.0, CELL * 10.5)));
        let (d, _) = nearest_point(&m, Kind::Wall, 300_000.0, 40_000.0, 64_000.0).unwrap();
        assert_eq!(d, 14_000.0);
        // the brush
        let (d, _) = nearest_point(&m, Kind::Brush, c(14.5, 13.0).0, c(14.5, 13.0).1, 64_000.0).unwrap();
        assert_eq!(d, CELL);
        assert_eq!(nearest_point(&m, Kind::Brush, c(2.5, 2.5).0, c(2.5, 2.5).1, 64_000.0), None);
    }

    #[test]
    fn the_wind_stops_at_the_first_wall() {
        let m = map30(&[(10, 5), (11, 5), (12, 5), (11, 4)], &[]);
        // straight up the column x = 11.5 from row 8.5: the wall cell (11, 5) starts at y = 6 x CELL
        let b = windblast(&m, c(11.5, 8.5), (0.0, -1.0), 200_000.0);
        assert!(b.wall.is_some());
        assert!((b.stop.1 - CELL * 6.0).abs() <= STEP + 1.0, "stops before the wall: {:?}", b.stop);
        // the wall's cells around the stop point (span two cells): the struck one and its neighbours
        let s = shockwave(&m, &b, 2.0 * CELL);
        for cell in [(11, 5), (10, 5), (12, 5), (11, 4)] {
            assert!(s.wall.contains(&cell), "{cell:?} in {:?}", s.wall);
        }
        // by the wall: caught, nearer is nearer; off it: not
        let r = 10_000.0;
        let at = s.caught(&m, c(11.5, 6.3).0, c(11.5, 6.3).1, r, 12_000.0, 2.0 * CELL);
        assert!(at.is_some_and(|d| d < CELL));
        assert_eq!(s.caught(&m, c(11.5, 8.5).0, c(11.5, 8.5).1, r, 12_000.0, 2.0 * CELL), None);
        // no wall within its reach: it goes all the way, nothing struck
        let free = windblast(&m, c(20.5, 20.5), (1.0, 0.0), 60_000.0);
        assert_eq!(free.wall, None);
        assert!((free.stop.0 - (c(20.5, 20.5).0 + 60_000.0)).abs() < 1.0);
        assert!(shockwave(&map30(&[], &[]), &free, 2.0 * CELL).none() || free.river.is_some());
    }

    #[test]
    fn the_map_edge_is_a_wall_and_runs_along() {
        let m = map30(&[], &[]);
        let b = windblast(&m, (300_000.0, 80_000.0), (0.0, -1.0), 100_000.0);
        assert!(b.wall.is_some_and(|w| w.1 < MOBA_BOUNDS.1));
        let s = shockwave(&m, &b, 96_000.0);
        assert_eq!(s.edge, Some(Edge::Top));
        assert!(s.caught(&m, 360_000.0, 40_000.0, 10_000.0, 12_000.0, 96_000.0).is_some());
        assert!(s.caught(&m, 450_000.0, 40_000.0, 10_000.0, 12_000.0, 96_000.0).is_none(), "beyond the span along the edge");
        assert!(s.caught(&m, 300_000.0, 80_000.0, 10_000.0, 12_000.0, 96_000.0).is_none(), "off the edge");
    }

    #[test]
    fn brush_and_river_carry_the_shockwave() {
        // a brush patch of three cells on the way, and one apart that is not touched
        let m = map30(&[], &[(5, 20), (6, 20), (6, 21), (9, 20)]);
        let b = windblast(&m, c(3.5, 20.5), (1.0, 0.0), 80_000.0);
        assert_eq!(b.wall, None);
        assert!(b.brush.contains(&(5, 20)));
        let s = shockwave(&m, &b, 96_000.0);
        assert!(s.brush.contains(&(6, 21)), "the patch's other cell: {:?}", s.brush);
        assert!(!s.brush.contains(&(9, 20)));
        assert!(s.caught(&m, c(6.5, 21.5).0, c(6.5, 21.5).1, 10_000.0, 12_000.0, 96_000.0).is_some());
        assert!(s.caught(&m, c(9.5, 20.5).0, c(9.5, 20.5).1, 10_000.0, 12_000.0, 96_000.0).is_none());
        // across the river band: along it within the span, not beyond
        let r = windblast(&m, (400_000.0, 520_000.0), (1.0, -1.0 + 1e-9), 120_000.0);
        let r = Blast { dir: (std::f64::consts::FRAC_1_SQRT_2, -std::f64::consts::FRAC_1_SQRT_2), ..r };
        assert!(r.river.is_some());
        let s = shockwave(&m, &r, 96_000.0);
        let cpt = s.river.unwrap();
        let k = 60_000.0 / std::f64::consts::SQRT_2;
        assert!(s.caught(&m, cpt.0 + k, cpt.1 + k, 10_000.0, 12_000.0, 96_000.0).is_some());
        let k = 120_000.0 / std::f64::consts::SQRT_2;
        assert!(s.caught(&m, cpt.0 + k, cpt.1 + k, 10_000.0, 12_000.0, 96_000.0).is_none());
    }

    #[test]
    fn walking_to_a_wall() {
        let m = map30(&[(10, 10)], &[]);
        let at = c(8.5, 10.5);
        assert_eq!(wall_travel(&m, at, (1.0, 0.0), 30_000.0, 10_000.0), None);
        let d = wall_travel(&m, at, (1.0, 0.0), 60_000.0, 10_000.0).unwrap();
        assert!((d - (1.5 * CELL - 10_000.0 - 1_000.0)).abs() <= STEP + 1.0, "{d}");
    }

    #[test]
    fn the_match_map_and_the_document_keys() {
        let a = Arc::new(moba(&["#.", ".."], &["..", "#."]));
        let b = Arc::new(moba(&[".#", "##"], &["#.", ".."]));
        assert_eq!(pick_map(&[(CELL * 1.5, CELL * 1.5)], &[b, a.clone()]), Some(a));
        assert_eq!(top_keys(r#"{"walls":[[0,1]],"bushes":[[1]],"towers":[{"pos":[1,2],"ty":"Top"}]}"#),
                   vec!["walls", "bushes", "towers"]);
    }

    /// 0.3.2 (2026-11-06): the maps read come back by mode number (5v5 first), so a tie (nobody in either map's walls)
    /// picks the same map in every simulation; 0.3.1 kept them in a HashMap, whose order broke the tie.
    #[test]
    fn a_tie_picks_the_same_map_every_time() {
        let map = |mode: GameModeKindV1, row: &str| MapGrids { mode: mode.code(), walls: Some(Grid::from_rows(&[row])), bushes: None, river: None,
                                                               map: Map::Native, rock: None };
        {
            let mut m = MAPS.lock().unwrap_or_else(|e| e.into_inner());
            m.insert(GameModeKindV1::DeathMatch.code(), Arc::new(map(GameModeKindV1::DeathMatch, "#.")));
            m.insert(GameModeKindV1::SingleLane.code(), Arc::new(map(GameModeKindV1::SingleLane, ".#")));
            m.insert(GameModeKindV1::Moba.code(), Arc::new(map(GameModeKindV1::Moba, "..#")));
        }
        let all = maps();
        assert_eq!(all.iter().map(|m| m.mode).collect::<Vec<_>>(), [0, 1, 2]);
        let picked = pick_map(&[(CELL * 5.5, CELL * 5.5)], &all).expect("a map");
        assert!(picked.moba(), "picked mode {}", picked.mode);
    }

    // ===================== 峡谷 =====================

    /// The Rift's cells (game_places' layout of the author's file: 60000/11 from x = 30000/11).
    const RCELL: f64 = 60_000.0 / 11.0;
    const R0: f64 = 30_000.0 / 11.0;

    /// The Rift with wall cells `#` at `walls` (355 x 356 cells).
    fn rift(walls: &[(usize, usize)]) -> MapGrids {
        let rows: Vec<String> =
            (0..356).map(|y| (0..355).map(|x| if walls.contains(&(x, y)) { '#' } else { '.' }).collect()).collect();
        let rows: Vec<&str> = rows.iter().map(|s| s.as_str()).collect();
        let e = places::RIFT_EXTENT;
        rift_grids(Some(&Walls::from_rows(&rows, RCELL, (R0, 0.0), (e, e))), None)
    }

    /// The Rift's cell (cx, cy) as a world point (fractions within the cell).
    fn rc(cx: f64, cy: f64) -> Pt {
        (R0 + cx * RCELL, cy * RCELL)
    }

    #[test]
    fn on_the_rift_the_rifts_walls_not_the_game_maps() {
        // a Rift wall cell far out (cell (250, 250), about (1366000, 1366000)); the game's own map with one at (10, 10)
        let m = rift(&[(250, 250)]);
        let native = map30(&[(10, 10)], &[]);
        let w = rc(250.5, 250.5);
        assert!(w.0 > 1_000_000.0 && m.is_wall(w.0, w.1));
        // where only the game's own map has a wall: open ground on the Rift
        let n = c(10.5, 10.5);
        assert!(native.is_wall(n.0, n.1) && !m.is_wall(n.0, n.1));
        // past 960000: off the game's own map (wall), open ground on the Rift
        assert!(native.is_wall(1_200_000.0, 300_000.0) && !m.is_wall(1_200_000.0, 300_000.0));
        // off the Rift, and off the author's grid (its left 2727): wall
        assert!(m.is_wall(places::RIFT_EXTENT + 1.0, 500_000.0) && m.is_wall(1_000.0, 500_000.0) && m.is_wall(-1.0, 5.0));
        // no brush data on the Rift
        assert!(m.bushes.is_none() && !m.in_brush(w.0 - 6_000.0, w.1));
        assert_eq!(near(&m, w.0 - 8_000.0, w.1, 64_000.0).grass, None);
        // the nearest wall is that cell's face, and none where only the game's own map has one
        let (d, p) = nearest_point(&m, Kind::Wall, w.0 - 10_000.0, w.1, 64_000.0).unwrap();
        assert!((d - (10_000.0 - RCELL / 2.0)).abs() < 1.0 && (p.0 - rc(250.0, 0.0).0).abs() < 1.0, "{d} {p:?}");
        assert_eq!(nearest_point(&m, Kind::Wall, n.0, n.1, 20_000.0), None);
    }

    #[test]
    fn the_rifts_river_is_the_band_scaled_to_the_map() {
        let m = rift(&[]);
        let native = map30(&[], &[]);
        assert!((m.river_band() - RIVER_BAND * places::RIFT_EXTENT / places::NATIVE_EXTENT).abs() < 1e-6);
        assert_eq!(native.river_band(), RIVER_BAND);
        // 70000 off the diagonal on |x - y|: past the game's own band (48000), inside the Rift's (about 80700)
        assert!(m.in_river(1_000_000.0, 930_000.0) && !native.in_river(500_000.0, 430_000.0));
        assert!(!m.in_river(1_000_000.0, 900_000.0));
        let (d, p) = nearest_point(&m, Kind::River, 1_000_000.0, 900_000.0, 64_000.0).unwrap();
        assert!((d - (100_000.0 - m.river_band()) / std::f64::consts::SQRT_2).abs() < 1.0, "{d}");
        assert!(((p.0 - p.1) - m.river_band()).abs() < 1.0, "on the band's edge: {p:?}");
    }

    #[test]
    fn without_the_walls_file_only_the_rifts_edges_are_wall() {
        let m = rift_grids(None, None);
        let e = places::RIFT_EXTENT;
        // no wall anywhere inside: never "everything is wall"
        for p in [(1_500_000.0, 1_500_000.0), (336_000.0, 336_000.0), (1_200_000.0, 300_000.0), (800_000.0, 100_000.0)] {
            assert!(!m.is_wall(p.0, p.1), "{p:?}");
        }
        assert!(m.is_wall(-1.0, 5.0) && m.is_wall(5.0, e) && m.is_wall(e + 10.0, 800_000.0));
        assert_eq!(near(&m, 1_200_000.0, 300_000.0, 64_000.0), Near::default());
        // by the map's edge: rock
        assert_eq!(near(&m, e - 30_000.0, 300_000.0, 64_000.0).rock, Some(30_000.0));
        // the wind runs its whole length in the open, and stops at the map's edge
        let free = windblast(&m, (1_200_000.0, 300_000.0), (1.0, 0.0), 60_000.0);
        assert!(free.wall.is_none() && (free.stop.0 - 1_260_000.0).abs() < 1.0, "{:?}", free.stop);
        let b = windblast(&m, (e - 30_000.0, 300_000.0), (1.0, 0.0), 60_000.0);
        assert!(b.wall.is_some_and(|w| w.0 >= e), "{:?}", b.wall);
        assert_eq!(shockwave(&m, &b, 96_000.0).edge, Some(Edge::Right));
    }

    #[test]
    fn on_the_rift_the_wind_stops_at_its_wall_and_the_shockwave_runs_along_it() {
        // a wall down the column x = 250 from row 100 to row 139 (about 218000 long, at x about 1366000)
        let col: Vec<(usize, usize)> = (100..140).map(|y| (250, y)).collect();
        let m = rift(&col);
        let b = windblast(&m, rc(245.5, 120.5), (1.0, 0.0), 60_000.0);
        let face = rc(250.0, 0.0).0;
        assert!(b.wall.is_some() && b.stop.0 < face && face - b.stop.0 <= STEP + 1.0, "stops before the wall: {:?}", b.stop);
        // along the wall within the span: more cells than the game's own cap (24 of its 32000 cells), its area's worth
        let s = shockwave(&m, &b, 96_000.0);
        let g = m.walls.as_ref().unwrap();
        assert!(s.wall.len() > WALL_CAP && s.wall.len() <= g.cells_for(WALL_CAP), "{}", s.wall.len());
        assert!(s.wall.iter().all(|&(x, _)| x == 250), "{:?}", s.wall);
        // by the wall 80000 along it from the stop: caught; past the wall's end, or off it: not
        let r = 10_000.0;
        assert!(s.caught(&m, face - 8_000.0, b.stop.1 + 80_000.0, r, 12_000.0, 96_000.0).is_some());
        assert!(s.caught(&m, face - 8_000.0, rc(0.0, 160.0).1, r, 12_000.0, 96_000.0).is_none());
        assert!(s.caught(&m, face - 60_000.0, b.stop.1, r, 12_000.0, 96_000.0).is_none());
        // the pictures: spread along it, no two within PIC_GAP
        let pics: Vec<Pt> = s.spots(&m, 96_000.0, 8).into_iter().filter(|(k, _)| *k == Kind::Wall).map(|(_, p)| p).collect();
        assert!(pics.len() >= 3, "{pics:?}");
        for (i, a) in pics.iter().enumerate() {
            for q in &pics[i + 1..] {
                assert!(dist(*a, *q) > PIC_GAP - 1.0, "{a:?} {q:?}");
            }
        }
    }

    /// 2026-11-28：峡谷上两层。风迎面吹到真墙跟前才停（旧的停在长出来的那一圈前面）；顺着墙边、只擦过那一圈的风照常吹完，
    /// 不炸它没碰到的墙（旧的一进那一圈就停下炸开）。
    #[test]
    fn on_the_rift_the_wind_hits_rock_not_the_ring_round_it() {
        let e = places::RIFT_EXTENT;
        let col: Vec<(usize, usize)> = (100..140).map(|y| (250, y)).collect();
        let rows: Vec<String> =
            (0..356).map(|y| (0..355).map(|x| if col.contains(&(x, y)) { '#' } else { '.' }).collect()).collect();
        let rows: Vec<&str> = rows.iter().map(|s| s.as_str()).collect();
        let rock = Walls::from_rows(&rows, RCELL, (R0, 0.0), (e, e));
        let m = rift_layers(Some(&rock), Some(&rock.padded()), None);
        let old = rift_grids(Some(&rock.padded()), None);
        assert!(m.rock.is_some() && old.rock.is_none());
        let face = rc(250.0, 0.0).0;
        // 迎面：新的停在真墙跟前，旧的停在那一圈前面（差一格）
        let b = windblast(&m, rc(245.5, 120.5), (1.0, 0.0), 60_000.0);
        assert!(b.wall.is_some() && b.stop.0 < face && face - b.stop.0 <= STEP + 1.0, "{:?}", b.stop);
        let was = windblast(&old, rc(245.5, 120.5), (1.0, 0.0), 60_000.0);
        assert!(was.wall.is_some() && face - was.stop.0 >= RCELL - 1.0, "{:?}", was.stop);
        // 冲击波照旧沿着那面墙走，贴着墙的人照旧打得到
        let s = shockwave(&m, &b, 96_000.0);
        assert!(!s.wall.is_empty() && s.caught(&m, face - 12_000.0, b.stop.1 + 40_000.0, 10_000.0, 12_000.0, 96_000.0).is_some());
        // 顺着墙边往下吹（离墙面 5200，在那一圈里，碰不到真墙）
        let along = (face - 5_200.0, rc(0.0, 95.5).1);
        assert!(!m.is_wall(along.0, along.1) && old.is_wall(along.0, along.1 + 30_000.0) && !m.is_rock(along.0, along.1 + 30_000.0));
        let graze = windblast(&old, along, (0.0, 1.0), 60_000.0);
        assert!(graze.wall.is_some() && !shockwave(&old, &graze, 96_000.0).none(), "the old wind burst on the ring");
        let b = windblast(&m, along, (0.0, 1.0), 60_000.0);
        assert!(b.wall.is_none() && (b.stop.1 - (along.1 + 60_000.0)).abs() < 1.0, "{:?}", b.stop);
        assert!(shockwave(&m, &b, 96_000.0).none());
        // 别的图只有一层：和以前一样
        assert!(map30(&[(10, 10)], &[]).rock.is_none());
    }

    /// 峡谷真的墙：开发机设了 `LEAGUE_RIFT_WALLS` 才跑（CI 没有文件，跳过）。风停下的都停在真墙跟前，冲击波沿着那面墙走；
    /// 只有一层的旧格子有不少风一路碰不到真墙也停下。被风推的人停在那一圈外面。
    #[test]
    fn on_the_rifts_real_walls_the_wind_stops_at_rock() {
        if std::env::var_os(places::RIFT_WALLS_ENV).is_none() {
            return;
        }
        let m = rift_layers(places::rift_walls(), places::rift_ground(), places::rift_bushes());
        let old = rift_grids(places::rift_ground(), places::rift_bushes());
        assert!(m.rock.is_some(), "{}", places::rift_status());
        let (mut new_n, mut old_n, mut old_only) = (0, 0, 0);
        let mut y = 20_000.0;
        while y < places::RIFT_EXTENT {
            let mut x = 20_000.0;
            while x < places::RIFT_EXTENT {
                if !m.is_wall(x, y) {
                    for k in 0..16 {
                        let a = k as f64 * std::f64::consts::TAU / 16.0;
                        let d = (a.cos(), a.sin());
                        let b = windblast(&m, (x, y), d, 60_000.0);
                        let was = windblast(&old, (x, y), d, 60_000.0);
                        if let Some(w) = b.wall {
                            new_n += 1;
                            assert!(m.is_rock(w.0, w.1) && !m.is_rock(b.stop.0, b.stop.1), "({x},{y}) {d:?}");
                            assert!(was.wall.is_some(), "({x},{y}) {d:?}: the old wind blew through");
                            assert!(!shockwave(&m, &b, 96_000.0).none(), "({x},{y}) {d:?}");
                        }
                        if was.wall.is_some() {
                            old_n += 1;
                            old_only += b.wall.is_none() as usize;
                        }
                        if let Some(len) = wall_travel(&m, (x, y), d, 25_000.0, 10_000.0) {
                            assert!(!m.is_wall(x + d.0 * len, y + d.1 * len), "({x},{y}) {d:?}: pushed into the ring");
                        }
                    }
                }
                x += 40_000.0;
            }
            y += 40_000.0;
        }
        assert!(new_n > 300 && old_only * 10 > old_n, "{new_n} winds stop now, {old_n} before ({old_only} without rock)");
    }

    #[test]
    fn cell_counts_follow_the_cells_area() {
        let native = Grid::from_rows(&["#"]);
        assert_eq!((native.cells_for(WALL_CAP), native.cells_for(BRUSH_CAP)), (WALL_CAP, BRUSH_CAP));
        let e = places::RIFT_EXTENT;
        let r = Grid::from_walls(&Walls::from_rows(&["#."], RCELL, (R0, 0.0), (e, e)));
        // 24 x (32000 / 5454.5)^2
        assert_eq!(r.cells_for(WALL_CAP), 826);
        assert_eq!(r.cell_of(R0 + 1.0, 1.0), (0, 0));
        let mid = r.centre((1, 0));
        assert!((mid.0 - (R0 + 1.5 * RCELL)).abs() < 1e-6 && (mid.1 - RCELL / 2.0).abs() < 1e-6, "{mid:?}");
        assert!(r.covers(R0 + 1.0, 1.0) && !r.covers(1.0, 1.0) && !r.covers(R0 + 2.5 * RCELL, 1.0));
        assert!(r.at(R0 + 1.0, 1.0) && !r.at(R0 + 1.5 * RCELL, 1.0));
    }

    #[test]
    fn visual_spots_wrap_curved_rift_wall_outer_perimeter_with_outward_normals() {
        // Thick 10x18 Rift wall block (columns 240..250, rows 110..128) with deep interior rock cells
        let mut block = Vec::new();
        for y in 110..128 {
            for x in 240..250 {
                block.push((x, y));
            }
        }
        let m = rift(&block);
        // Wind blows right into the middle of the west face (col 240, row 119)
        let b = windblast(&m, rc(235.5, 119.5), (1.0, 0.0), 60_000.0);
        assert!(b.wall.is_some());
        let s = shockwave(&m, &b, 124_800.0);
        let spots = s.visual_spots(&m, b.dir, 124_800.0, 22, 8);
        let walls: Vec<_> = spots.iter().filter(|sp| sp.kind == Kind::Wall).collect();
        // Rich continuous perimeter wrap: far denser than the legacy cap/2 = 4!
        assert!(walls.len() >= 10, "expected >=10 perimeter spots, got {}", walls.len());
        // Every single spot sits cleanly on walkable ground (never buried inside interior rock!)
        for sp in &walls {
            assert!(!m.is_wall(sp.at.0, sp.at.1), "spot buried inside wall: {sp:?}");
        }
        // Wraps BOTH north (y < stop.y) and south (y > stop.y), AND turns around corners (x > west face)!
        let west_face = rc(240.0, 0.0).0;
        assert!(walls.iter().any(|sp| sp.at.1 < b.stop.1 - 30_000.0), "wraps north along wall");
        assert!(walls.iter().any(|sp| sp.at.1 > b.stop.1 + 30_000.0), "wraps south along wall");
        assert!(walls.iter().any(|sp| sp.at.0 > west_face + 10_000.0), "wraps around top/bottom corners");
        // First spot is impact (travel = 0), subsequent spots are monotonically non-decreasing in travel
        assert_eq!(walls[0].travel, 0.0);
        for w in walls.windows(2) {
            assert!(w[1].travel + 1e-3 >= w[0].travel, "non-monotonic travel: {:?} -> {:?}", w[0], w[1]);
        }
    }

    #[test]
    fn visual_spots_spread_across_rift_brush_patch_instead_of_stacking() {
        // Large 12x12 fine Rift brush patch (~65,000 x 65,000 world units)
        let mut rows: Vec<String> = (0..356).map(|_| ".".repeat(355)).collect();
        for y in 180..192 {
            let mut r: Vec<char> = rows[y].chars().collect();
            for x in 180..192 {
                r[x] = '#';
            }
            rows[y] = r.into_iter().collect();
        }
        let refs: Vec<&str> = rows.iter().map(|s| s.as_str()).collect();
        let e = places::RIFT_EXTENT;
        let brushes = Walls::from_rows(&refs, RCELL, (R0, 0.0), (e, e));
        let m = rift_grids(None, Some(&brushes));
        let b = windblast(&m, rc(175.0, 185.5), (1.0, 0.0), 80_000.0);
        assert!(!b.brush.is_empty());
        let s = shockwave(&m, &b, 124_800.0);
        let br: Vec<_> = s.visual_spots(&m, b.dir, 124_800.0, 22, 8).into_iter().filter(|sp| sp.kind == Kind::Brush).collect();
        assert!(br.len() >= 4, "brush should have multiple well-spaced bursts: {}", br.len());
        for (i, a) in br.iter().enumerate() {
            for q in &br[i + 1..] {
                assert!(dist(a.at, q.at) >= 23_999.0, "brush spots stacked too close: {a:?} {q:?}");
            }
        }
    }

    #[test]
    fn native_thin_wall_wraps_both_faces_and_end_corners_continuously() {
        // Native 5v5 1-cell-thick horizontal rock wall: cells (10,5), (11,5), (12,5) (96,000 x 32,000)
        let m = map30(&[(10, 5), (11, 5), (12, 5)], &[]);
        // Qiyana blows UP into the bottom face of cell (11, 5)
        let b = windblast(&m, c(11.5, 7.5), (0.0, -1.0), 80_000.0);
        assert!(b.wall.is_some());
        let s = shockwave(&m, &b, 96_000.0);
        let walls: Vec<_> = s
            .visual_spots(&m, b.dir, 96_000.0, 18, 6)
            .into_iter()
            .filter(|sp| sp.kind == Kind::Wall)
            .collect();
        // Rich continuous wrap around the whole 3x1 rock perimeter (far beyond 3 cell centers!)
        assert!(walls.len() >= 10, "expected >=10 spots wrapping 3x1 Native wall, got {}", walls.len());
        // Every spot sits cleanly on walkable ground
        for sp in &walls {
            assert!(!m.is_wall(sp.at.0, sp.at.1), "Native spot buried in wall: {sp:?}");
        }
        let bottom_face = 6.0 * CELL;
        let top_face = 5.0 * CELL;
        let left_face = 10.0 * CELL;
        let right_face = 13.0 * CELL;
        // Impact + front (bottom) face hit FIRST, then wraps around BOTH left & right ends onto the back (top) face!
        assert!(walls[0].at.1 >= bottom_face, "impact must be on front (bottom) face: {:?}", walls[0]);
        assert!(walls.iter().any(|sp| sp.at.0 < left_face), "wraps around left end cap");
        assert!(walls.iter().any(|sp| sp.at.0 > right_face), "wraps around right end cap");
        assert!(walls.iter().any(|sp| sp.at.1 < top_face), "wraps all the way onto back (top) face");
        // Front face spots trigger BEFORE back face spots (true geodesic perimeter propagation!)
        let max_front_t = walls
            .iter()
            .filter(|sp| sp.at.1 >= bottom_face)
            .map(|sp| sp.travel)
            .fold(0.0_f64, f64::max);
        let min_back_t = walls
            .iter()
            .filter(|sp| sp.at.1 <= top_face)
            .map(|sp| sp.travel)
            .fold(f64::INFINITY, f64::min);
        assert!(min_back_t > max_front_t, "front face ({max_front_t}) must ignite before back face ({min_back_t})");
    }
}
