//! 俄洛伊附加包 v0.4.1（完整对齐英雄联盟机制）：
//!
//! `mod.override_info` 将主包俄洛伊替换为 `override/` 副本（`tools/kit/build_illaoi.py --native`），挂原生被动
//! `league_illaoi:prophet`、原生效果 `league_illaoi:{tentacle,spirit,pulse,noop}` 与专属连招 AI `IllaoiAi`：
//!
//! 1. **古神先知（触手贴墙间距 + 仅普攻可毁 + 远距休眠 + 已损生命回血）**：
//!    - 按等级每 `p_cd_1..p_cd_18`（20–7.5 秒）在附近墙边生长触手，严格遵守同墙/同区最小间距 `t_gap` 不重叠；
//!      无墙空地则在身边错位生成。被动/躯壳触手上限 `t_most` 条（60 秒），大招触手不占上限、独立存活 8 秒。
//!    - 每条触手通过 `spawn_unit` 生成实体 `league_illaoi_tentacle_body`（出生 `RISE_T` 不可选中，挂永久
//!      `skill_damaged_reduce = 100` **仅敌方普攻可摧毁、免疫技能 AOE**；大招 8 秒期间挂 `damaged_reduce = 100`
//!      + `undying = true` **完全不可摧毁**）。
//!    - 俄洛伊远离超过 `t_wake` 时触手进入休眠；俄洛伊阵亡时灵魂消散、触手完成已抬手的拍打后休眠。
//!    - 每次触手猛击只要命中至少 1 名敌方英雄或灵魂，俄洛伊即按 **已损失生命值的 `p_miss%`（5%）** 回复生命。
//!
//! 2. **触手直线矩形 AOE + 可走位躲避 + 多触手同目标递减 + 独立 Q（触手猛击）**：
//!    - 所有触手拍打均锁定起手瞬间目标落点，经 `t_wind`（大招期间减半为 `t_wind / 2`，快 50%）前摇后对
//!      `1.5 * t_r × 2 * t_w` 直线矩形内所有非建筑敌人造成物理伤害（走位离开矩形即可躲开；多目标/灵魂+本体同线可一拍双中）。
//!    - 同一轮（45 tick 内）多条触手命中同一目标时，首条造成 100% 伤害，后续每条造成 `t_dim%`（35%）伤害。
//!    - 独立 **Q（触手猛击）**：随等级每 `q_cd_1..q_cd_18`（10–6 秒）由俄洛伊自身位置直接向前挥出一条直线矩形触手猛击
//!      （**空地 0 触手也能正常触发**），并随等级被动提升所有触手伤害 `+q_amp_1..q_amp_18%`（+10%～+30%）。
//!
//! 3. **W（严酷训诫）**：
//!    - 可对防御塔施放（砸塔不浪费触手）；对非建筑目标附带随攻击力成长的额外最大生命百分比物理伤害（`+w_thp_ad% / 100 AD`），
//!      并号令周围触手朝目标位置发动直线矩形齐拍（可对着拉出的灵魂直接 W 齐拍）。
//!
//! 4. **E（灵魂试炼 — 非指向兵线阻挡 + 真实可攻击灵魂实体 + 传导伤害 + 击碎/挣脱 80% 减速变躯壳）**：
//!    - 弹道改为非穿透直线技能（`penetrate = false`），**会被敌方小兵/野怪挡住**。
//!    - 命中敌方英雄后，在身前 `e_pull` 处通过 `spawn_unit` 生成敌方阵营真实可攻击实体 `league_illaoi_soul_body`
//!      （拥有本体当前生命值、护甲与魔抗，免疫控制位移，叠加该英雄专属雕刻幽灵与灵魂连线）。
//!    - 俄洛伊、触手与队友都可直接攻击灵魂（也可 AOE 同时砸中灵魂与本体），灵魂损失的生命按
//!      `e_echo% + e_echo_ad% / 100 AD` 真实传导回本体并播放鬼手脉冲。
//!    - **唯有击杀灵魂或本体走出 `e_leash` 拉断连线**，目标才会被 **减速 `e_slow%`（80%）1.5 秒** 并化为 **躯壳** `e_vt`
//!      （每 `v_per` 周期在附近墙边长出触手并招来触手抽打）；若敌方守住灵魂撑到持续时间自然结束，则灵魂无害归体、不变躯壳。
//!
//! 5. **R（过界信仰）+ 专属连招 AI（`IllaoiAi`）**：
//!    - 起跳砸地期间 **不可阻挡（`cc_immune` + 每帧 `entity_clear_cc`）**；每命中 1 名敌方英雄或 1 个场内灵魂各长 1 条 8 秒触手。
//!    - `IllaoiAi`：自动避开小兵阻挡施放 E，打出经典 `E → R → W` 爆发；敌方拉出灵魂后后撤时自动 W 跳砸灵魂远程灌伤。

use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use game_places::pickup;
use game_places::skill_scale::sk;
use game_places::terrain::{self, Map};
use mod_api_stable::*;

#[path = "../../league_camille_wall/src/maps.rs"]
mod maps;
pub mod souls;

#[path = "../../league_shaco_backstab/src/summon.rs"]
pub mod summon;

use summon::{Event, Flock};

const ID: &str = "league_illaoi";
const VERSION: &str = match option_env!("ADDON_VERSION_league_illaoi") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
const HERO: &str = "league_illaoi";
pub const RISE_T: usize = 13;
pub const SWAY_T: usize = 72;
pub const SINK_T: usize = 18;
pub const SOUL_T: usize = 36;
pub const LINK_STEP: f64 = 10_000.0;
pub const TURN: f64 = 300.0;
pub const PULSE_SPEED: u64 = 8_000;
const CELL: f64 = 32000.0;
const AI_PRIORITY: i32 = 420;
/// 同一轮多触手命中同一目标的递减窗口（tick）。
pub const VOLLEY_WINDOW: usize = 45;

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
    pub t_r: u64,
    pub t_life: usize,
    pub t_per: usize,
    pub r_per: usize,
    pub t_first: usize,
    pub t_dmg: usize,
    pub t_ratio: usize,
    pub p_heal: usize,
    pub p_heal_r: usize,
    pub p_miss: usize,
    pub p_reach: u64,
    pub t_place: u64,
    pub t_gap: u64,
    pub t_w: u64,
    pub t_wind: usize,
    pub t_dim: usize,
    pub t_wake: u64,
    pub r_r: u64,
    pub r_range: u64,
    pub w_range: u64,
    pub w_thp_ad: usize,
    pub w_mark_t: usize,
    pub w_gap: usize,
    pub e_range: u64,
    pub e_w: u64,
    pub e_t: usize,
    pub e_echo: usize,
    pub e_echo_ad: usize,
    pub e_slow: usize,
    pub e_slow_t: usize,
    pub e_leash: u64,
    pub e_vt: usize,
    pub v_per: usize,
    pub p_cd_1: usize,
    pub p_cd_18: usize,
    pub t_long: usize,
    pub t_most: usize,
    pub q_cd: usize,
    pub q_cd_1: usize,
    pub q_cd_18: usize,
    pub q_amp_1: usize,
    pub q_amp_18: usize,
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
            t_dmg: 16,
            t_ratio: 45,
            p_heal: 6,
            p_heal_r: 6,
            p_miss: 5,
            p_reach: 60000,
            t_place: 15000,
            t_gap: 28000,
            t_w: 10000,
            t_wind: 16,
            t_dim: 35,
            t_wake: 180000,
            r_r: 45000,
            r_range: 40000,
            w_range: 45000,
            w_thp_ad: 2,
            w_mark_t: 240,
            w_gap: 6,
            e_range: 80000,
            e_w: 6500,
            e_t: 420,
            e_echo: 25,
            e_echo_ad: 8,
            e_slow: 80,
            e_slow_t: 90,
            e_leash: 130000,
            e_vt: 480,
            v_per: 240,
            p_cd_1: 1200,
            p_cd_18: 450,
            t_long: 3600,
            t_most: 4,
            q_cd: 480,
            q_cd_1: 600,
            q_cd_18: 360,
            q_amp_1: 10,
            q_amp_18: 30,
            e_pull: 35000,
        }
    }
}

pub fn parse_params(json: &str) -> Params {
    let mut p = Params::default();
    let mut saw_q_range = false;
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
            "p_miss" => p.p_miss = u,
            "p_reach" => p.p_reach = u as u64,
            "t_place" => p.t_place = u as u64,
            "t_gap" => p.t_gap = u as u64,
            "t_w" => p.t_w = u as u64,
            "t_wind" => p.t_wind = u,
            "t_dim" => p.t_dim = u,
            "t_wake" => p.t_wake = u as u64,
            "r_r" => p.r_r = u as u64,
            "r_range" => p.r_range = u as u64,
            "w_range" => p.w_range = u as u64,
            "w_thp_ad" => p.w_thp_ad = u,
            "w_mark_t" => p.w_mark_t = u,
            "w_gap" => p.w_gap = u,
            "e_range" => p.e_range = u as u64,
            "e_w" => p.e_w = u as u64,
            "e_t" => p.e_t = u,
            "e_echo" => p.e_echo = u,
            "e_echo_ad" => p.e_echo_ad = u,
            "e_slow" => p.e_slow = u,
            "e_slow_t" => p.e_slow_t = u,
            "e_leash" => p.e_leash = u as u64,
            "e_vt" => p.e_vt = u,
            "v_per" => p.v_per = u.max(1),
            "p_cd_1" => p.p_cd_1 = u.max(1),
            "p_cd_18" => p.p_cd_18 = u.max(1),
            "t_long" => p.t_long = u,
            "t_most" => p.t_most = u.max(1),
            "q_cd" => {
                p.q_cd = u;
                if !saw_q_range {
                    p.q_cd_1 = u.max(1);
                    p.q_cd_18 = u.max(1);
                }
            }
            "q_cd_1" => {
                p.q_cd_1 = u.max(1);
                saw_q_range = true;
            }
            "q_cd_18" => {
                p.q_cd_18 = u.max(1);
                saw_q_range = true;
            }
            "q_amp_1" => p.q_amp_1 = u,
            "q_amp_18" => p.q_amp_18 = u,
            "e_pull" => p.e_pull = u as u64,
            _ => {}
        }
    }
    p
}

// ===================== 墙与触手间距 =====================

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

    pub fn rift(walls: Option<&terrain::Walls>) -> Walls {
        match walls {
            Some(w) => Walls { cells: w.cells.clone(), cell: w.cell, origin: w.origin },
            None => Walls { cells: vec![vec![false]], cell: terrain::RIFT_EXTENT, origin: (0.0, 0.0) },
        }
    }

    fn wall_at(&self, cx: i64, cy: i64) -> bool {
        if cx < 0 || cy < 0 {
            return false;
        }
        self.cells.get(cy as usize).and_then(|r| r.get(cx as usize)).copied().unwrap_or(false)
    }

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

    fn edge_candidates(&self, at: (f64, f64), reach: f64) -> Vec<((f64, f64), f64)> {
        let (ox, oy, cell) = (self.origin.0, self.origin.1, self.cell);
        let (cx, cy) = (((at.0 - ox) / cell).floor() as i64, ((at.1 - oy) / cell).floor() as i64);
        let k = (reach / cell).ceil() as i64 + 1;
        let mut out = Vec::new();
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
                if d <= reach {
                    out.push((spot, d));
                }
            }
        }
        out
    }

    /// `at` 附近 `reach` 内离 `at` 最近的墙边。
    pub fn edge_near(&self, at: (f64, f64), reach: f64) -> Option<(f64, f64)> {
        self.edge_candidates(at, reach)
            .into_iter()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(s, _)| s)
    }

    /// 英雄联盟规则：`at` 附近 `reach` 内距离所有现存触手 `taken` 至少 `min_gap` 的最近墙边。
    pub fn edge_near_free(&self, at: (f64, f64), reach: f64, taken: &[(f64, f64)], min_gap: f64) -> Option<(f64, f64)> {
        self.edge_candidates(at, reach)
            .into_iter()
            .filter(|(spot, _)| min_clearance(*spot, taken) >= min_gap)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(s, _)| s)
    }
}

pub fn min_clearance(spot: (f64, f64), taken: &[(f64, f64)]) -> f64 {
    taken.iter().map(|&p| dist(spot, p)).fold(f64::INFINITY, f64::min)
}

/// 空地或大招/躯壳兜底选点：保证新触手不与已有触手叠在同一坐标。
pub fn free_fallback(walls: &Walls, base: (f64, f64), taken: &[(f64, f64)], min_gap: f64) -> (f64, f64) {
    if min_clearance(base, taken) >= min_gap * 0.55 && !walls.is_wall(base.0, base.1) {
        return base;
    }
    let r = (min_gap * 0.75).max(12_000.0);
    let mut best = base;
    let mut best_clear = min_clearance(base, taken);
    for ring in [1.0, 1.45] {
        for cand in summon::spread(base, r * ring, 8, 0.35) {
            if walls.is_wall(cand.0, cand.1) {
                continue;
            }
            let c = min_clearance(cand, taken);
            if c >= min_gap {
                return cand;
            }
            if c > best_clear {
                best_clear = c;
                best = cand;
            }
        }
    }
    best
}

pub fn builtin(mode: GameModeKindV1) -> Walls {
    Walls::from_rows(match mode {
        GameModeKindV1::Moba => &maps::MOBA,
        GameModeKindV1::SingleLane => &maps::SINGLE_LANE,
        GameModeKindV1::DeathMatch => &maps::DEATH_MATCH,
    })
}

pub fn pick(points: &[(f64, f64)]) -> Walls {
    [GameModeKindV1::Moba, GameModeKindV1::SingleLane, GameModeKindV1::DeathMatch]
        .into_iter()
        .map(builtin)
        .map(|w| (points.iter().filter(|p| w.is_wall(p.0, p.1)).count(), w.count(), w))
        .min_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)))
        .map(|(_, _, w)| w)
        .unwrap_or_else(|| builtin(GameModeKindV1::Moba))
}

static RIFT_WALLS: LazyLock<Walls> = LazyLock::new(|| Walls::rift(terrain::rift_walls()));

pub fn walls_for(map: Map, rift: impl FnOnce() -> &'static Walls, points: &[(f64, f64)]) -> Cow<'static, Walls> {
    match map {
        Map::Rift => Cow::Borrowed(rift()),
        Map::Native => Cow::Owned(pick(points)),
    }
}

pub fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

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

fn lerp_level(level: usize, v1: usize, v18: usize) -> usize {
    let l = level.clamp(1, 18) as f64;
    let (a, b) = (v1 as f64, v18 as f64);
    (a + (b - a) * (l - 1.0) / 17.0).round().max(0.0) as usize
}

/// 被动触手生长冷却：1 级 `p_cd_1` → 18 级 `p_cd_18`（20 – 7.5 秒）。
pub fn grow_cd(level: usize, p: &Params) -> usize {
    lerp_level(level, p.p_cd_1, p.p_cd_18).max(1)
}

/// 独立 Q（触手猛击）冷却：1 级 `q_cd_1` → 18 级 `q_cd_18`（10 – 6 秒）。
pub fn q_cd_for(level: usize, p: &Params) -> usize {
    lerp_level(level, p.q_cd_1, p.q_cd_18).max(1)
}

/// Q 被动赋予的触手伤害增幅百分比：1 级 `q_amp_1%` → 18 级 `q_amp_18%`（+10% – +30%）。
pub fn q_amp_for(level: usize, p: &Params) -> usize {
    lerp_level(level, p.q_amp_1, p.q_amp_18)
}

pub fn life_end(start: usize, t_long: usize) -> usize {
    let sways = (t_long.saturating_sub(RISE_T) + SWAY_T - 1) / SWAY_T;
    start + RISE_T + sways.max(1) * SWAY_T
}

pub fn soul_look(champion: &str, left: bool) -> String {
    if souls::SOULS.binary_search(&champion).is_ok() {
        il(&format!("soul_{champion}{}", if left { "_l" } else { "" }))
    } else {
        il("e_soul")
    }
}

pub fn faces_left(was: bool, dx: f64) -> bool {
    if dx < -TURN {
        true
    } else if dx > TURN {
        false
    } else {
        was
    }
}

pub fn spirit_spot(body: (f64, f64), her: (f64, f64), pull: f64) -> (f64, f64) {
    let d = dist(body, her);
    if d < 1.0 {
        return body;
    }
    let k = pull.min(d / 2.0) / d;
    (body.0 + (her.0 - body.0) * k, body.1 + (her.1 - body.1) * k)
}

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

/// 直线矩形触手猛击命中判定：`origin` 向 `aim` 挥出长 `length`、半宽 `half_w` 的矩形区域。
pub fn slam_dir(origin: (f64, f64), aim: (f64, f64)) -> (f64, f64) {
    let d = dist(origin, aim);
    if d > 1.0 {
        ((aim.0 - origin.0) / d, (aim.1 - origin.1) / d)
    } else {
        (1.0, 0.0)
    }
}

pub fn in_slam_rect(origin: (f64, f64), aim: (f64, f64), length: f64, half_w: f64, target: (f64, f64)) -> bool {
    let (ux, uy) = slam_dir(origin, aim);
    let (vx, vy) = (target.0 - origin.0, target.1 - origin.1);
    let along = vx * ux + vy * uy;
    let across = (-vx * uy + vy * ux).abs();
    along >= -4_000.0 && along <= length && across <= half_w
}

/// 触手直线猛击矩形长度：对齐英雄联盟 850 拍打距离 vs ~700 贴墙生长半径（确保 `p_reach` 墙边长出的触手能打到场内灵魂与 W 目标）。
pub fn slam_len(p: &Params) -> f64 {
    (p.t_r as f64 * 1.5).max(p.p_reach as f64 + p.t_w as f64)
}

/// 触手被 W 或灵魂/躯壳触发挥拍的判定半径（略小于矩形总长 `slam_len`，留出末端容差并保留走位躲避空间）。
pub fn slam_trigger_reach(p: &Params) -> f64 {
    (p.t_r as f64 * 1.5).max(p.p_reach as f64 + p.t_w as f64 * 0.6)
}

/// E（灵魂试炼）直线弹道在从 `from` 飞向 `to` 的途中，是否会被任一非英雄敌方单位 `blockers` 挡住。
pub fn line_blocked(from: (f64, f64), to: (f64, f64), radius: f64, blockers: &[(f64, f64)]) -> bool {
    let d = dist(from, to);
    if d < 1.0 {
        return false;
    }
    let (ux, uy) = ((to.0 - from.0) / d, (to.1 - from.1) / d);
    let hit_w = radius + 3_500.0;
    blockers.iter().any(|&b| {
        let (vx, vy) = (b.0 - from.0, b.1 - from.1);
        let along = vx * ux + vy * uy;
        let across = (-vx * uy + vy * ux).abs();
        along > 1_000.0 && along + 1_500.0 < d && across <= hit_w
    })
}

// ===================== 选目标与伤害计算 =====================

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foe {
    pub id: usize,
    pub pos: (f64, f64),
    pub champion: bool,
    pub marked: bool,
}

/// 英雄联盟真实规则：触手平时与大招期间均不会像炮台一样主动抽未标记的单位，只会自动抽射程内的【灵魂】与【躯壳】（大招期间抽打频率与挥拍速度加快 50%，并配合 2 秒一次的 W 齐拍）。
pub fn choose(foes: &[Foe], from: (f64, f64), reach: f64, _fast: bool) -> Option<Foe> {
    let by = |a: &&Foe, b: &&Foe| dist(a.pos, from).total_cmp(&dist(b.pos, from));
    foes.iter()
        .filter(|f| f.marked && dist(f.pos, from) <= reach)
        .min_by(by)
        .copied()
}

pub fn strike_damage(dmg: usize, ratio: usize, attack: usize) -> usize {
    dmg + ratio * attack / 100
}

pub fn strike_damage_amp(dmg: usize, ratio: usize, attack: usize, amp_pct: usize) -> usize {
    let base = strike_damage(dmg, ratio, attack);
    base + base * amp_pct / 100
}

pub fn missing_hp_heal(cur_hp: usize, max_hp: usize, pct: usize) -> usize {
    let missing = max_hp.saturating_sub(cur_hp);
    if missing == 0 || pct == 0 {
        0
    } else {
        (missing * pct / 100).max(1)
    }
}

pub fn echo_ratio(p: &Params, attack: usize) -> usize {
    (p.e_echo + attack * p.e_echo_ad / 100).min(85)
}

// ===================== 被动与召唤实体 =====================

fn fpos(p: (u64, u64)) -> (f64, f64) {
    (p.0 as f64, p.1 as f64)
}

fn at(p: (f64, f64)) -> InputTargetV1 {
    InputTargetV1::pos(p.0.round().max(0.0) as u64, p.1.round().max(0.0) as u64)
}

fn has_buff(sim: &StableSim<'_>, id: usize, name: &str) -> bool {
    sim.get_entity(id).is_some_and(|e| e.any_buff(|b| b.name() == name))
}

fn refresh(sim: &mut StableSim<'_>, id: usize, buff: &BuffV1) {
    sim.entity_remove_buff(id, &buff.name());
    sim.add_buff(id, buff);
}

#[derive(Clone, Debug)]
struct Tentacle {
    pos: (f64, f64),
    until: usize,
    sway: usize,
    next: usize,
    unit: Option<usize>,
    from_ult: bool,
}

pub const ULT_TENTACLE_LIFE: usize = 480;
pub const W_DEDUP_T: usize = 6;
static NEXT_SIM: AtomicU64 = AtomicU64::new(1);
pub const SIM_TAG: &str = "league_illaoi_sim:";
const MAP_CAP: usize = 256;

fn sim_no(sim: &StableSim<'_>, id: usize) -> u64 {
    sim.get_entity(id).map_or(0, |e| {
        e.find_buff(|b| b.name().strip_prefix(SIM_TAG).and_then(|v| v.parse().ok()))
            .unwrap_or(0)
    })
}

pub const TENTACLE_BODY: &str = "league_illaoi_tentacle_body";
pub const SOUL_BODY: &str = "league_illaoi_soul_body";
pub const T_UID: &str = "league_illaoi_t_uid";
pub const TENTACLE_HP_PCT: usize = 20;
pub const TENTACLE_REACH: usize = 1;
const UID_TICKS: usize = 6;
const BODY_CAP: usize = 12;
pub const LOST_AGE: usize = 6;

static KNOBS: LazyLock<summon::Knobs> = LazyLock::new(|| summon::Knobs::read(&LOG_PATH.with_extension("cfg")));
static COUNTS: LazyLock<Mutex<HashMap<&'static str, usize>>> = LazyLock::new(|| Mutex::new(Default::default()));

fn tally(sim: &StableSim<'_>, kind: &'static str) -> Option<usize> {
    let shown = sim.sim_origin().and_then(|o| SimOriginKindV1::from_code(o.kind)).is_some_and(|k| {
        matches!(k, SimOriginKindV1::ClientMatchView | SimOriginKindV1::ClientSpectate | SimOriginKindV1::ClientReplay)
    });
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.entry(kind).or_insert(0);
    *n += 1;
    (shown || *n <= 40 || *n % 200 == 0).then_some(*n)
}

pub fn tentacle_spec(stat: &StatV1, max_hp: usize, life: usize) -> summon::Spec {
    summon::Spec {
        name: TENTACLE_BODY.to_string(),
        life,
        stat: StatV1 {
            attack: 0,
            magic_power: stat.magic_power,
            hp: (max_hp * TENTACLE_HP_PCT / 100).max(1),
            defence: 0,
            magic_resistance: 0,
            move_speed: 1,
            hp_regen: 0,
            stack: 0,
            crit_chance: 0,
        },
        attack: UnitAttackV1 {
            attack_ratio: 0,
            attack: 0,
            range: TENTACLE_REACH,
            cooltime: 600,
            duration: 12,
            start_timing: 6,
            cancelable: false,
            attack_type: AttackTypeV1::BaseAttack.code(),
        },
    }
}

pub fn soul_spec(cur_hp: usize, def: usize, mr: usize, life: usize) -> summon::Spec {
    summon::Spec {
        name: SOUL_BODY.to_string(),
        life,
        stat: StatV1 {
            attack: 0,
            magic_power: 0,
            hp: cur_hp.max(2),
            defence: def,
            magic_resistance: mr,
            move_speed: 1,
            hp_regen: 0,
            stack: 0,
            crit_chance: 0,
        },
        attack: UnitAttackV1 {
            attack_ratio: 0,
            attack: 0,
            range: TENTACLE_REACH,
            cooltime: 600,
            duration: 12,
            start_timing: 6,
            cancelable: false,
            attack_type: AttackTypeV1::BaseAttack.code(),
        },
    }
}

#[derive(Clone, Copy)]
struct SpiritAsk {
    target: usize,
    team: usize,
    spot: (u64, u64),
    life: usize,
    hp: usize,
    def: usize,
    mr: usize,
}

#[derive(Clone, Default)]
struct AiSnap {
    p: Params,
    spirits: Vec<(usize, Option<usize>, (f64, f64))>, // (victim_champ_id, spirit_unit_id, spot)
    tentacles: Vec<(f64, f64)>,
}

static LIVES: LazyLock<Mutex<Vec<((u64, usize, u64, u64), usize)>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static SPIRIT_ASKS: LazyLock<Mutex<Vec<((u64, usize, usize), SpiritAsk)>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static SPIRIT_UNITS: LazyLock<Mutex<Vec<((u64, usize, usize), usize)>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static LIVE_AI: LazyLock<Mutex<HashMap<(u64, usize), AiSnap>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static DEAD: LazyLock<Mutex<HashMap<(u64, usize), DeadProphet>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone)]
struct DeadProphet {
    player: usize,
    team: usize,
    attack: usize,
    level: usize,
    prophet: Prophet,
}

struct TentacleFx;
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
                let hidden = sim.entity_banish(caster, id, RISE_T.saturating_sub(1).max(1), "", "");
                if let Some(k) = tally(sim, "body spawn") {
                    wlog(format!(
                        "{} TENTACLE SPAWN #{k}: unit #{id} for team {team} at {}, banished while it rises: {}: {}",
                        head(sim, caster),
                        summon::pt(spot),
                        if hidden { "yes" } else { "REFUSED" },
                        spec.shown()
                    ));
                }
            }
            None => {
                if let Some(k) = tally(sim, "body fail") {
                    wlog(format!(
                        "{} TENTACLE SPAWN FAILED #{k}: spawn_unit gave no unit for '{}' at {} - the tentacle's pictures as before",
                        head(sim, caster),
                        spec.name,
                        summon::pt(spot)
                    ));
                }
            }
        }
    }
}

/// 彻底退场一个灵魂实体：必须先移除免控 `soul_imm`（否则 `entity_banish` 会被引擎 `cc_immune` 拒绝），
/// 立即放逐隐藏血条，再将生命清零销毁实体（无伤害归属、不计击杀与赏金，消除幽灵图消失后残留悬浮血条与友军无效集火）。
fn retire_spirit_uid(sim: &mut StableSim<'_>, me: usize, uid: usize, left: usize) {
    if !sim.get_entity(uid).is_some_and(|e| e.is_alive()) {
        return;
    }
    sim.entity_remove_buff(uid, &il("soul_imm"));
    let dur = left.max(60);
    if !sim.entity_banish(me, uid, dur, "", "") {
        let _ = sim.entity_banish(uid, uid, dur, "", "");
    }
    let _ = sim.entity_set_hp(uid, 0);
}

/// 清理尚未绑定到 `Spirit.unit` 的排队请求与已生成灵魂实体（防止 1 tick 异步交接窗口内阵亡/消散产生孤儿血条）。
fn purge_pending_spirits(sim: &mut StableSim<'_>, sid: u64, me: usize, only_target: Option<usize>) {
    if sid == 0 {
        return;
    }
    {
        let mut asks = SPIRIT_ASKS.lock().unwrap_or_else(|e| e.into_inner());
        asks.retain(|((s, c, t), _)| !(*s == sid && *c == me && only_target.is_none_or(|ot| *t == ot)));
    }
    let orphan_uids: Vec<usize> = {
        let mut map = SPIRIT_UNITS.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = Vec::new();
        map.retain(|((s, c, t), uid)| {
            if *s == sid && *c == me && only_target.is_none_or(|ot| *t == ot) {
                out.push(*uid);
                false
            } else {
                true
            }
        });
        out
    };
    for uid in orphan_uids {
        retire_spirit_uid(sim, me, uid, 60);
    }
}

/// `:spirit` — 在被拉出灵魂的位置生成敌方阵营真实可受击实体 `league_illaoi_soul_body`。
struct SpiritFx;
impl StableEffectType for SpiritFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        let target = if InputTargetKindV1::from_code(input.kind) == Some(InputTargetKindV1::Target) {
            input.target_id
        } else {
            input.x as usize
        };
        let sid = sim_no(sim, caster);
        let ask = {
            let mut all = SPIRIT_ASKS.lock().unwrap_or_else(|e| e.into_inner());
            let k = all.iter().position(|(k, _)| *k == (sid, caster, target));
            k.map(|k| all.remove(k).1)
        };
        let Some(ask) = ask else { return };
        // 若 1 tick 排队期间俄洛伊或目标英雄已阵亡、或 `e_spirit` 已被移除，放弃生成，防止刷出无幽灵图的空血条。
        let caster_alive = sim.get_entity(caster).is_some_and(|e| e.is_alive());
        let spirit_tag = il("e_spirit");
        let target_active = sim
            .get_entity(ask.target)
            .is_some_and(|e| e.is_alive() && e.any_buff(|b| b.name() == spirit_tag));
        if !caster_alive || !target_active {
            return;
        }
        let spec = soul_spec(ask.hp, ask.def, ask.mr, ask.life);
        if let Some(uid) = sim.spawn_unit(
            &spec.name,
            ask.target,
            ask.team,
            ask.spot.0,
            ask.spot.1,
            spec.life as u64,
            &spec.stat,
            &spec.attack,
        ) {
            if uid != caster && uid != ask.target {
                let mut imm = BuffV1::named(&il("soul_imm"));
                imm.cc_immune = true;
                sim.add_buff(uid, &imm);
                let mut map = SPIRIT_UNITS.lock().unwrap_or_else(|e| e.into_inner());
                map.push(((sid, caster, ask.target), uid));
                if map.len() > MAP_CAP {
                    map.remove(0);
                }
                if let Some(k) = tally(sim, "spirit spawn") {
                    wlog(format!(
                        "{} SPIRIT SPAWN #{k}: unit #{uid} for target #{} (team {}) at ({}, {}), hp {} def {} mr {}",
                        head(sim, caster),
                        ask.target,
                        ask.team,
                        ask.spot.0,
                        ask.spot.1,
                        ask.hp,
                        ask.def,
                        ask.mr
                    ));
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
        d.prophet.bodies_tick(sim, caster, d.player, d.team, pos, false);
        let us = units(sim, d.team, &[]);
        d.prophet.pictures(sim, caster);
        // 英雄联盟规则：俄洛伊阵亡期间只结算生前已挥出的拍打（allow_auto = false），触手进入休眠不再主动挥拍。
        d.prophet.fire(sim, caster, &us, d.attack, d.level, pos, false, false);
        let keep = !d.prophet.tentacles.is_empty() || !d.prophet.lashes.is_empty();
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
    champion: String,
    left: bool,
    last_x: f64,
    until: usize,
    pic: usize,
    unit: Option<usize>,
    settled: bool,
    last_hp: usize,
    virtual_hp: usize,
}

#[derive(Clone, Copy, Debug)]
struct VesselTrack {
    target: usize,
    until: usize,
    next_grow: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpiritEnd {
    Killed,
    LeashBroken,
    TimedOut,
    TargetGone,
}

/// 排队中的直线矩形触手猛击：前摇 `t_wind`（大招减半），锁定起手瞄准点 `aim`，可被横向走位躲开。
#[derive(Clone, Debug)]
struct Lash {
    due: usize,
    why: &'static str,
    from_self: bool,
    tentacle_unit: Option<usize>,
    origin: (f64, f64),
    aim: (f64, f64),
}

#[derive(Clone, Default)]
struct Prophet {
    p: Params,
    sim: u64,
    player: usize,
    walls: Option<Cow<'static, Walls>>,
    tentacles: Vec<Tentacle>,
    spirits: Vec<Spirit>,
    vessels: Vec<VesselTrack>,
    marked: Vec<(usize, usize)>,
    lashes: Vec<Lash>,
    recent_slams: Vec<(usize, usize)>,
    own_strike_tick: usize,
    own_strikes: Vec<usize>,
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
    b: Bodies,
}

struct Unit {
    id: usize,
    pos: (f64, f64),
    champion: bool,
    is_spirit: bool,
    enemy: bool,
    targetable: bool,
    max_hp: usize,
}

fn units(sim: &StableSim<'_>, team: usize, spirit_uids: &[usize]) -> Vec<Unit> {
    let mut out = Vec::new();
    for i in 0..sim.entity_count() {
        let Some(e) = sim.entity_at(i) else { continue };
        if !e.is_alive() {
            continue;
        }
        let kind = e.kind();
        let is_spirit = spirit_uids.contains(&e.id());
        let ok = is_spirit
            || matches!(
                kind,
                Some(EntityKindV1::Champion | EntityKindV1::Minion | EntityKindV1::Jungle | EntityKindV1::Epic | EntityKindV1::Serpen)
            )
            || (kind == Some(EntityKindV1::Summon) && e.team() != team);
        if ok {
            out.push(Unit {
                id: e.id(),
                pos: fpos(e.pos()),
                champion: kind == Some(EntityKindV1::Champion),
                is_spirit,
                enemy: e.team() != team || is_spirit,
                targetable: e.is_targetable(),
                max_hp: e.hp().1,
            });
        }
    }
    out
}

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
    fn spirit_uids(&self) -> Vec<usize> {
        self.spirits.iter().filter_map(|s| s.unit).collect()
    }

    fn mark_own_damage(&mut self, tick: usize, target: usize) {
        if self.own_strike_tick != tick {
            self.own_strike_tick = tick;
            self.own_strikes.clear();
        }
        self.own_strikes.push(target);
    }

    fn walls(&mut self, sim: &StableSim<'_>, us: &[Unit]) -> &Walls {
        if self.walls.is_none() {
            let map = terrain::map_of_sim(sim);
            if map == Map::Rift {
                static MET: AtomicBool = AtomicBool::new(false);
                if !MET.swap(true, Ordering::Relaxed) {
                    wlog(format!(
                        "== Rift: tentacles grow on the Rift's walls' edges (from its walls file; with no file no wall is known there and they grow beside her); {} ==",
                        terrain::rift_status()
                    ));
                }
            }
            let points: Vec<(f64, f64)> = us.iter().map(|u| u.pos).collect();
            self.walls = Some(walls_for(map, || &*RIFT_WALLS, &points));
        }
        self.walls.as_ref().unwrap()
    }

    fn standing_spots(&self) -> Vec<(f64, f64)> {
        self.tentacles.iter().map(|t| t.pos).collect()
    }

    fn grow(&mut self, sim: &mut StableSim<'_>, me: usize, us: &[Unit], near: (f64, f64), fallback: (f64, f64), why: &str) -> bool {
        self.grow_kind(sim, me, us, near, fallback, why, false, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn grow_kind(
        &mut self,
        sim: &mut StableSim<'_>,
        me: usize,
        us: &[Unit],
        near: (f64, f64),
        fallback: (f64, f64),
        why: &str,
        from_ult: bool,
        force_when_crowded: bool,
    ) -> bool {
        let reach = self.p.p_reach as f64;
        let gap = self.p.t_gap as f64;
        let spirit_clear = (self.p.t_place as f64 * 0.8).max(10_000.0);
        let taken = self.standing_spots();
        let spirit_spots: Vec<(f64, f64)> = self.spirits.iter().map(|s| s.spot).collect();
        let mut avoid = taken.clone();
        avoid.extend_from_slice(&spirit_spots);
        let (pos, on_wall) = {
            let w = self.walls(sim, us);
            if let Some(edge) = w.edge_near_free(near, reach, &taken, gap) {
                (edge, true)
            } else if !force_when_crowded && w.edge_near(near, reach).is_some() {
                // 被动自然生长：附近墙面已铺满触手，按英雄联盟规则暂缓生长、不重叠堆在同一格墙上。
                return false;
            } else if !force_when_crowded && (min_clearance(fallback, &taken) < gap || min_clearance(fallback, &spirit_spots) < spirit_clear) {
                let spot = free_fallback(w, fallback, &avoid, gap);
                if min_clearance(spot, &taken) < gap * 0.7 {
                    return false;
                }
                (spot, false)
            } else {
                // 大招 / 躯壳或无墙空地：优先挑间距最大的墙边（>= 0.45 * gap），否则在空地避开已有触手与灵魂实体错位展开
                let best_wall = w
                    .edge_candidates(near, reach)
                    .into_iter()
                    .map(|(s, _)| (s, min_clearance(s, &taken)))
                    .filter(|(_, c)| *c >= gap * 0.45)
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(s, _)| s);
                match best_wall {
                    Some(s) => (s, true),
                    None => (free_fallback(w, fallback, &avoid, gap), false),
                }
            }
        };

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
        self.tentacles.push(Tentacle {
            pos,
            until,
            sway: tick + RISE_T,
            next: tick + self.p.t_first,
            unit: None,
            from_ult,
        });
        self.ask_body(sim, me, pos, until.saturating_sub(tick) + SINK_T);
        sim.play_view_effect(&il("tentacle_rise"), me, &at(pos), 0, 0, 0);
        sim.play_view_effect(&il("p_spawn"), me, &at(pos), 0, 0, 0);
        sim.play_sfx(&il("p_spawn"), me, &at(pos));
        self.n_grown += 1;
        if on_wall {
            self.n_wall += 1;
        }
        if self.n_grown <= 20 || self.n_grown % 50 == 0 {
            wlog(format!(
                "{} GROW #{} ({why}): at ({:.0}, {:.0}){}, {} standing",
                head(sim, me),
                self.n_grown,
                pos.0,
                pos.1,
                if on_wall { " on a wall's edge" } else { " beside her" },
                self.tentacles.len()
            ));
        }
        true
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

    fn ask_spirit_body(&mut self, sim: &mut StableSim<'_>, me: usize, target: usize, spot: (f64, f64), life: usize) {
        if KNOBS.off {
            return;
        }
        let Some((team, (cur_hp, _), stat)) = sim.get_entity(target).map(|e| (e.team(), e.hp(), e.stat())) else {
            return;
        };
        let sid = self.ensure_sim_tag(sim, me);
        let ask = SpiritAsk {
            target,
            team,
            spot: (spot.0.round().max(0.0) as u64, spot.1.round().max(0.0) as u64),
            life,
            hp: cur_hp.max(2),
            def: stat.defence,
            mr: stat.magic_resistance,
        };
        {
            let mut all = SPIRIT_ASKS.lock().unwrap_or_else(|e| e.into_inner());
            all.retain(|(k, _)| *k != (sid, me, target));
            all.push(((sid, me, target), ask));
            if all.len() > MAP_CAP {
                all.remove(0);
            }
        }
        let input = InputTargetV1::target(target);
        if !sim.queue_effect(&format!("{ID}:spirit"), AttackTypeV1::Skill, me, &input, 1) {
            SpiritFx.apply(sim, 0, me, input);
        }
    }

    fn put_away_spirit_unit(&self, sim: &mut StableSim<'_>, me: usize, s: &Spirit) {
        let left = s.until.saturating_sub(sim.tick()).saturating_add(60);
        if let Some(uid) = s.unit {
            retire_spirit_uid(sim, me, uid, left);
        }
        purge_pending_spirits(sim, self.sim, me, Some(s.target));
    }

    fn put_away(&mut self, sim: &mut StableSim<'_>, me: usize, t: &Tentacle, why: &str) {
        let Some(id) = t.unit else { return };
        let tick = sim.tick();
        let flock_left = self.b.flock.get(id).map_or(0, |m| m.unit.left(tick));
        let left = flock_left.max((t.until + SINK_T).saturating_sub(tick)).max(SINK_T);
        let alive = sim.get_entity(id).is_some_and(|e| e.is_alive());
        let ok = if alive {
            // 先移除触手身上的免控/无敌状态，确保 `entity_banish` 不会被 `cc_immune` 拒绝。
            sim.entity_remove_buff(id, &il("t_aa_only"));
            sim.entity_remove_buff(id, &il("t_r_inv"));
            sim.entity_banish(me, id, left, "", "") || sim.entity_banish(id, id, left, "", "")
        } else {
            false
        };
        if let Some(k) = tally(sim, "body away") {
            wlog(format!(
                "{} TENTACLE AWAY #{k}: {why} - the body #{id} banished for its last {left} ticks: {}",
                head(sim, me),
                if ok { "yes" } else { "REFUSED or gone" }
            ));
        }
    }

    fn bodies_tick(&mut self, sim: &mut StableSim<'_>, me: usize, player: usize, team: usize, here: (f64, f64), ult_active: bool) {
        let tick = sim.tick();
        for ev in self.b.flock.tick(sim, me, team, player, Some(here)) {
            match ev {
                Event::NoUnit { .. } => {}
                Event::Look { id, n, line } => {
                    let (spot, born) = self.b.flock.get(id).map_or(((0.0, 0.0), tick), |m| (m.unit.at, m.unit.born));
                    let hide = (born + RISE_T).saturating_sub(tick);
                    let again = hide > 1 && sim.get_entity(id).is_some_and(|e| e.is_targetable()) && sim.entity_banish(me, id, hide - 1, "", "");
                    // 英雄联盟规则：触手免疫技能 AOE（仅能被普攻摧毁），且固定在墙边免疫任何击退拉拽强制位移！
                    let mut aa_only = BuffV1::named(&il("t_aa_only"));
                    aa_only.skill_damaged_reduce = 100;
                    aa_only.cc_immune = true;
                    sim.add_buff(id, &aa_only);
                    let t_until = self
                        .tentacles
                        .iter_mut()
                        .filter(|t| t.unit.is_none() && t.until > tick)
                        .min_by(|a, b| dist(a.pos, spot).total_cmp(&dist(b.pos, spot)))
                        .filter(|t| dist(t.pos, spot) <= 3_000.0)
                        .map(|t| {
                            t.unit = Some(id);
                            t.until
                        });
                    let linked = t_until.is_some();
                    // 将该条触手的真实寿命写回 Flock（区分 8s 大招触手与 60s 被动触手，防止到期被误判为 KILLED 或 left==0）。
                    if let (Some(until), Some(m)) = (t_until, self.b.flock.get_mut(id)) {
                        m.unit.life = (until + SINK_T).saturating_sub(m.unit.born).max(1);
                    }
                    let wall = self.walls.as_ref().is_some_and(|w| w.is_wall(spot.0, spot.1));
                    if let Some(k) = tally(sim, "body look") {
                        wlog(format!(
                            "{} TENTACLE #{n} LOOK #{k}: {line}; in a wall cell: {}{}{}",
                            head(sim, me),
                            if wall { "YES" } else { "no" },
                            if linked { "" } else { " - NO tentacle of hers stands there: it only stands" },
                            if again { format!(" - targetable while it rises: banished again for {} ticks", hide - 1) } else { String::new() }
                        ));
                    }
                }
                Event::Lost { id, why, .. } => {
                    if let Some(k) = tally(sim, "body lost") {
                        wlog(format!(
                            "{} TENTACLE LOST #{k}: the unit #{id} spawn_unit named never read as one in {} ticks ({why}) - the tentacle's pictures as before",
                            head(sim, me),
                            summon::FLOCK_LOOKS
                        ));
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
                        wlog(format!(
                            "{} TENTACLE #{} LET GO #{k}: {BODY_CAP} bodies on the books - the unit #{} is out there, no longer watched",
                            head(sim, me),
                            member.unit.n,
                            member.unit.id
                        ));
                    }
                }
                Event::Wake { n, line } => {
                    if let Some(k) = tally(sim, "body wake") {
                        wlog(format!("{} TENTACLE #{n} WAKE #{k}: {line}", head(sim, me)));
                    }
                }
            }
        }
        // 锁定触手在墙边/原位不漂移，并在大招 8 秒期间维持所有触手不可被摧毁！
        for t in &self.tentacles {
            if let Some(uid) = t.unit {
                if let Some((upos, (_, max))) = sim.get_entity(uid).filter(|e| e.is_alive()).map(|e| (fpos(e.pos()), e.hp())) {
                    if dist(upos, t.pos) > 50.0 {
                        let _ = sim.entity_set_pos(uid, t.pos.0.round().max(0.0) as u64, t.pos.1.round().max(0.0) as u64);
                    }
                    if ult_active {
                        let mut inv = BuffV1::timed(&il("t_r_inv"), 4);
                        inv.damaged_reduce = 100;
                        inv.undying = true;
                        refresh(sim, uid, &inv);
                        if max > 1 {
                            let _ = sim.entity_set_hp(uid, max);
                        }
                    }
                }
            }
        }
    }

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
            wlog(format!(
                "{} TENTACLE HOOK #{k} {hook}: entity #{entity} ({who}) -> #{other}{}",
                head(sim, me),
                damage.map(|d| format!(", damage {d}")).unwrap_or_default()
            ));
        }
    }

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
        let foe = us
            .iter()
            .filter(|u| u.enemy && !u.is_spirit)
            .min_by(|a, b| dist(a.pos, pos).total_cmp(&dist(b.pos, pos)))
            .map(|u| u.pos);
        let next_side = !self.side;
        let fallback = beside(pos, foe, self.p.t_place as f64, if next_side { 1.0 } else { -1.0 });
        if self.grow_kind(sim, me, us, pos, fallback, "its time", false, false) {
            self.side = next_side;
            self.next_grow = tick + cd;
        } else {
            // 身边墙面已满：保留被动就绪，每 30 tick 随她走位复查新墙边
            self.next_grow = tick + 30;
        }
    }

    fn pictures(&mut self, sim: &mut StableSim<'_>, me: usize) {
        let tick = sim.tick();
        let mut expired = Vec::new();
        let mut kept = Vec::with_capacity(self.tentacles.len());
        for mut t in std::mem::take(&mut self.tentacles) {
            if tick >= t.until {
                expired.push(t);
            } else {
                if tick >= t.sway {
                    t.sway += SWAY_T;
                    if t.unit.is_none() {
                        sim.play_view_effect(&il("tentacle_sway"), me, &at(t.pos), 0, 0, 0);
                    }
                }
                kept.push(t);
            }
        }
        self.tentacles = kept;
        for t in expired {
            sim.play_view_effect(&il("tentacle_sink"), me, &at(t.pos), 0, 0, 0);
            if t.unit.is_some() {
                self.put_away(sim, me, &t, "sinking at its time");
            }
        }
    }

    fn slam_wind(&self, fast: bool) -> usize {
        let w = self.p.t_wind.max(1);
        if fast { (w / 2).max(1) } else { w }
    }

    /// 结算一次直线矩形触手猛击：范围 AOE、同目标多触手递减、命中至少 1 名英雄或灵魂时回复 5% 已损失生命。
    fn execute_lash(&mut self, sim: &mut StableSim<'_>, me: usize, us: &[Unit], attack: usize, level: usize, lash: &Lash) {
        let tick = sim.tick();
        let slam_len = slam_len(&self.p);
        let half_w = self.p.t_w as f64;
        let (ux, uy) = slam_dir(lash.origin, lash.aim);
        let aim_d = dist(lash.origin, lash.aim).clamp(12_000.0, slam_len);
        let impact_spot = (lash.origin.0 + ux * aim_d, lash.origin.1 + uy * aim_d);

        // 即使敌人走位躲开，地面照样播放触手猛砸特效（真实英雄联盟视觉反馈）
        sim.play_view_effect(&il("lash"), me, &at(impact_spot), 0, 0, 0);
        sim.play_view_effect(&il("p_slam"), me, &at(impact_spot), 0, 0, 0);

        self.recent_slams.retain(|(_, exp)| *exp > tick);
        let full_dmg = strike_damage_amp(self.p.t_dmg, self.p.t_ratio, attack, q_amp_for(level, &self.p));

        let mut hit_champ_or_spirit = false;
        for u in us.iter().filter(|u| u.enemy && u.targetable) {
            if !in_slam_rect(lash.origin, lash.aim, slam_len, half_w, u.pos) {
                continue;
            }
            let repeated = self.recent_slams.iter().any(|(id, _)| *id == u.id);
            let dmg = if repeated {
                (full_dmg * self.p.t_dim / 100).max(1)
            } else {
                full_dmg
            };
            self.recent_slams.retain(|(id, _)| *id != u.id);
            self.recent_slams.push((u.id, tick + VOLLEY_WINDOW));

            self.mark_own_damage(tick, u.id);
            sim.deal_damage_typed(me, u.id, dmg, DamageTypeV1::Ad, AttackTypeV1::Skill);
            let hit = InputTargetV1::target(u.id);
            sim.play_view_effect(&il("p_hit"), me, &hit, 0, 0, 0);
            sim.play_sfx(&il("p_hit"), me, &hit);

            if u.champion || u.is_spirit {
                hit_champ_or_spirit = true;
            }
            self.n_strike += 1;
            if self.n_strike <= 20 || self.n_strike % 100 == 0 {
                wlog(format!(
                    "{} STRIKE #{} ({}{}): #{} for {dmg}",
                    head(sim, me),
                    self.n_strike,
                    lash.why,
                    if repeated { ", multi-dim" } else { "" },
                    u.id
                ));
            }
        }

        if hit_champ_or_spirit {
            if let Some((cur_hp, max_hp)) = sim.get_entity(me).filter(|e| e.is_alive()).map(|e| e.hp()) {
                let heal_amt = missing_hp_heal(cur_hp, max_hp, self.p.p_miss);
                if heal_amt > 0 {
                    sim.heal(me, me, heal_amt);
                }
                refresh(sim, me, &BuffV1::timed(&il("p_heal"), 36));
            }
        }
    }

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
                self.side = !self.side;
                let fb = beside(cp, Some(pos), self.p.t_place as f64, if self.side { 1.0 } else { -1.0 });
                self.grow_kind(sim, me, us, cp, fb, "leap of faith", true, true);
            }
        }
    }

    fn make_vessel(&mut self, sim: &mut StableSim<'_>, me: usize, us: &[Unit], target: usize, tp: (f64, f64), why: &str) {
        let tick = sim.tick();
        sim.entity_remove_buff(target, &il("e_spirit"));
        refresh(sim, target, &BuffV1::timed(&il("e_vessel"), self.p.e_vt));
        let mut slow = BuffV1::timed(&il("e_slow"), self.p.e_slow_t);
        slow.move_speed_mult = -(self.p.e_slow as i32);
        refresh(sim, target, &slow);
        sim.play_view_effect(&il("e_break"), me, &InputTargetV1::target(target), 0, 0, 0);
        sim.play_sfx(&il("e_break"), me, &InputTargetV1::target(target));
        self.vessels.retain(|v| v.target != target);
        self.vessels.push(VesselTrack {
            target,
            until: tick + self.p.e_vt,
            next_grow: tick + self.p.v_per,
        });
        self.n_vessel += 1;
        wlog(format!("{} VESSEL: #{target} ({why})", head(sim, me)));
        let her = sim.get_entity(me).map(|e| fpos(e.pos()));
        self.side = !self.side;
        let fb = beside(tp, her, self.p.t_place as f64, if self.side { 1.0 } else { -1.0 });
        self.grow(sim, me, us, tp, fb, "vessel");
    }

    fn echo_to_body(&mut self, sim: &mut StableSim<'_>, me: usize, target: usize, spot: (f64, f64), raw_lost: usize, attack: usize) {
        if raw_lost == 0 {
            return;
        }
        let Some(body_pos) = sim.get_entity(target).filter(|e| e.is_alive()).map(|e| fpos(e.pos())) else {
            return;
        };
        let pct = echo_ratio(&self.p, attack);
        let extra = (raw_lost * pct / 100).max(1);
        let tick = sim.tick();
        self.mark_own_damage(tick, target);
        sim.deal_damage_typed(me, target, extra, DamageTypeV1::Fixed, AttackTypeV1::Skill);
        echo_fx(sim, me, spot, body_pos);
        self.n_echo += 1;
        if self.n_echo <= 10 || self.n_echo % 100 == 0 {
            wlog(format!("{} ECHO #{}: #{target} +{extra} ({pct}% of {raw_lost})", head(sim, me), self.n_echo));
        }
    }

    fn spirits(&mut self, sim: &mut StableSim<'_>, me: usize, us: &[Unit], her: (f64, f64), attack: usize) {
        let tick = sim.tick();
        let sid = self.sim;
        let spirit_buff = il("e_spirit");

        // 1. 接收新拉出的灵魂并排入 `:spirit` 生成可攻击实体
        let new_targets: Vec<(usize, (f64, f64))> = us
            .iter()
            .filter(|u| u.enemy && u.champion && !self.spirits.iter().any(|s| s.target == u.id) && has_buff(sim, u.id, &spirit_buff))
            .map(|u| (u.id, u.pos))
            .collect();
        for (tid, upos) in new_targets {
            let spot = spirit_spot(upos, her, self.p.e_pull as f64);
            let (champion, cur_hp) = sim
                .get_entity(tid)
                .map(|e| (e.name().unwrap_or_default(), e.hp().0.max(1)))
                .unwrap_or_default();
            let left = her.0 < upos.0;
            self.spirits.push(Spirit {
                target: tid,
                spot,
                champion,
                left,
                last_x: upos.0,
                until: tick + self.p.e_t,
                pic: tick,
                unit: None,
                settled: false,
                last_hp: cur_hp,
                virtual_hp: cur_hp,
            });
            self.ask_spirit_body(sim, me, tid, spot, self.p.e_t);
            wlog(format!(
                "{} SPIRIT: #{tid} torn out to ({:.0}, {:.0}), {:.0} from its body (hp {cur_hp})",
                head(sim, me),
                spot.0,
                spot.1,
                dist(spot, upos)
            ));
        }

        // 2. 绑定 `:spirit` 交接回来的实体编号
        if sid != 0 {
            let mut map = SPIRIT_UNITS.lock().unwrap_or_else(|e| e.into_inner());
            for s in self.spirits.iter_mut().filter(|s| s.unit.is_none()) {
                if let Some(pos) = map.iter().position(|(k, _)| *k == (sid, me, s.target)) {
                    let uid = map.remove(pos).1;
                    s.unit = Some(uid);
                }
            }
        }

        // 3. 逐帧监控灵魂实体扣血传导、击杀、拉断与自然到期
        let mut echoes: Vec<(usize, (f64, f64), usize)> = Vec::new();
        let mut ended: Vec<(Spirit, Option<(f64, f64)>, SpiritEnd)> = Vec::new();
        let mut kept = Vec::with_capacity(self.spirits.len());

        for mut s in std::mem::take(&mut self.spirits) {
            let body_pos = us.iter().find(|u| u.id == s.target).map(|u| u.pos);
            let Some(bpos) = body_pos else {
                ended.push((s, None, SpiritEnd::TargetGone));
                continue;
            };

            // 检查灵魂实体生命变化与是否被击杀
            let mut killed = false;
            if let Some(uid) = s.unit {
                match sim.get_entity(uid).filter(|eu| eu.is_alive()).map(|eu| (fpos(eu.pos()), eu.hp())) {
                    Some((upos, (hp, max))) => {
                        if dist(upos, s.spot) > 300.0 {
                            let _ = sim.entity_set_pos(uid, s.spot.0.round().max(0.0) as u64, s.spot.1.round().max(0.0) as u64);
                        }
                        if !s.settled {
                            if max > 1 {
                                s.settled = true;
                                if hp < max {
                                    echoes.push((s.target, s.spot, max - hp));
                                }
                                s.last_hp = hp;
                            }
                        } else if hp < s.last_hp {
                            echoes.push((s.target, s.spot, s.last_hp - hp));
                            s.last_hp = hp;
                        }
                    }
                    _ => {
                        // 灵魂在持续时间内被击杀！将最后一击剩余生命一并传导并触发躯壳！
                        if tick < s.until {
                            if s.settled && s.last_hp > 0 {
                                echoes.push((s.target, s.spot, s.last_hp));
                                s.last_hp = 0;
                            }
                            killed = true;
                        }
                    }
                }
            } else if s.virtual_hp == 0 {
                killed = true;
            }

            if killed {
                ended.push((s, Some(bpos), SpiritEnd::Killed));
                continue;
            }
            if dist(bpos, s.spot) > self.p.e_leash as f64 {
                ended.push((s, Some(bpos), SpiritEnd::LeashBroken));
                continue;
            }
            if tick >= s.until {
                ended.push((s, Some(bpos), SpiritEnd::TimedOut));
                continue;
            }
            kept.push(s);
        }
        self.spirits = kept;

        for (tid, spot, lost) in echoes {
            self.echo_to_body(sim, me, tid, spot, lost, attack);
        }

        // 4. 绘制存活灵魂的专属英雄幽灵与连线
        let mut drawn = Vec::new();
        for s in self.spirits.iter_mut() {
            let bpos = us.iter().find(|u| u.id == s.target).map(|u| u.pos);
            let x = bpos.map_or(s.last_x, |p| p.0);
            let left = faces_left(s.left, x - s.last_x);
            s.last_x = x;
            if tick >= s.pic || left != s.left {
                s.left = left;
                s.pic = tick + SOUL_T;
                sim.play_view_effect(&soul_look(&s.champion, s.left), me, &at(s.spot), 0, 0, 0);
            }
            if let Some(bp) = bpos {
                drawn.push((s.spot, bp));
            }
        }
        for (spot, b) in drawn {
            for (c, dir) in tether_links(spot, b, LINK_STEP) {
                if !link(sim, me, c, dir) {
                    self.n_refused += 1;
                    if self.n_refused <= 3 {
                        wlog(format!("{} TETHER: a link refused by spawn_projectile", head(sim, me)));
                    }
                }
            }
        }

        // 5. 结算灵魂结束：击杀或拉断 -> 80% 减速 + 躯壳；时间自然走完 -> 守魂成功不变躯壳（英雄联盟核心博弈规则）！
        for (s, bpos, reason) in ended {
            self.put_away_spirit_unit(sim, me, &s);
            match (reason, bpos) {
                (SpiritEnd::Killed, Some(tp)) => {
                    self.make_vessel(sim, me, us, s.target, tp, "spirit killed");
                }
                (SpiritEnd::LeashBroken, Some(tp)) => {
                    self.make_vessel(sim, me, us, s.target, tp, "walked off its spirit");
                }
                (SpiritEnd::TimedOut, _) => {
                    sim.entity_remove_buff(s.target, &spirit_buff);
                    wlog(format!("{} SPIRIT FADED: #{} defended its spirit (no vessel)", head(sim, me), s.target));
                }
                _ => {}
            }
        }

        // 6. 躯壳持续期间周期性在附近新墙边催生触手（英雄联盟躯壳机制）
        let vessel_buff = il("e_vessel");
        let mut due_grows = Vec::new();
        self.vessels.retain_mut(|v| {
            if tick >= v.until || !has_buff(sim, v.target, &vessel_buff) {
                return false;
            }
            let Some(u) = us.iter().find(|u| u.id == v.target) else { return false };
            if tick >= v.next_grow {
                v.next_grow = tick + self.p.v_per;
                due_grows.push(u.pos);
            }
            true
        });
        for vp in due_grows {
            let taken = self.standing_spots();
            if min_clearance(vp, &taken) >= self.p.t_gap as f64 * 0.9 {
                self.side = !self.side;
                let fb = beside(vp, Some(her), self.p.t_place as f64, if self.side { 1.0 } else { -1.0 });
                self.grow_kind(sim, me, us, vp, fb, "vessel periodic", false, false);
            }
        }
    }

    fn lessons(&mut self, sim: &mut StableSim<'_>, me: usize, us: &[Unit], attack: usize, fast: bool) {
        let tick = sim.tick();
        let mark = il("w_mark");
        let wind = self.slam_wind(fast);
        self.marked.retain(|(_, until)| *until > tick);
        for u in us.iter().filter(|u| u.enemy && u.targetable) {
            if self.marked.iter().any(|(id, _)| *id == u.id) || !has_buff(sim, u.id, &mark) {
                continue;
            }
            sim.entity_remove_buff(u.id, &mark);
            self.marked.push((u.id, tick + W_DEDUP_T));
            self.n_marked += 1;

            // W 随总攻击力成长的额外最大生命百分比物理伤害（+w_thp_ad% / 100 AD）
            if self.p.w_thp_ad > 0 && u.max_hp > 0 {
                let bonus = u.max_hp.saturating_mul(attack).saturating_mul(self.p.w_thp_ad) / 10_000;
                if bonus > 0 {
                    self.mark_own_damage(tick, u.id);
                    sim.deal_damage_typed(me, u.id, bonus, DamageTypeV1::Ad, AttackTypeV1::Skill);
                }
            }

            let reach = slam_trigger_reach(&self.p);
            let in_reach: Vec<(Option<usize>, (f64, f64))> = self
                .tentacles
                .iter()
                .filter(|t| dist(t.pos, u.pos) <= reach)
                .map(|t| (t.unit, t.pos))
                .collect();
            let n = in_reach.len();
            for (k, (tunit, origin)) in in_reach.into_iter().enumerate() {
                self.lashes.push(Lash {
                    due: tick + wind + k * self.p.w_gap,
                    why: "lesson",
                    from_self: false,
                    tentacle_unit: tunit,
                    origin,
                    aim: u.pos,
                });
            }
            if self.n_marked <= 20 {
                wlog(format!("{} LESSON: #{} - {n} tentacles lash toward ({:.0}, {:.0})", head(sim, me), u.id, u.pos.0, u.pos.1));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fire(
        &mut self,
        sim: &mut StableSim<'_>,
        me: usize,
        us: &[Unit],
        attack: usize,
        level: usize,
        her_pos: (f64, f64),
        fast: bool,
        allow_auto: bool,
    ) {
        let tick = sim.tick();
        let vessel = il("e_vessel");
        let spirited: Vec<usize> = self.spirits.iter().map(|s| s.target).collect();
        let spirit_units: Vec<usize> = self.spirit_uids();
        let foes: Vec<Foe> = us
            .iter()
            .filter(|u| u.enemy && u.targetable)
            .map(|u| Foe {
                id: u.id,
                pos: u.pos,
                champion: u.champion || u.is_spirit,
                marked: u.is_spirit
                    || spirit_units.contains(&u.id)
                    || spirited.contains(&u.id)
                    || has_buff(sim, u.id, &vessel),
            })
            .collect();
        let per = if fast { self.p.r_per } else { self.p.t_per };
        let wind = self.slam_wind(fast);
        let reach = slam_trigger_reach(&self.p);
        let wake_r = self.p.t_wake as f64;

        for t in self.tentacles.iter_mut() {
            if !allow_auto || t.next > tick || dist(t.pos, her_pos) > wake_r {
                continue;
            }
            if let Some(f) = choose(&foes, t.pos, reach, fast) {
                t.next = tick + per;
                self.lashes.push(Lash {
                    due: tick + wind,
                    why: if f.marked { "spirit or vessel" } else { "leap of faith" },
                    from_self: false,
                    tentacle_unit: t.unit,
                    origin: t.pos,
                    aim: f.pos,
                });
            }
        }

        let (due, wait): (Vec<Lash>, Vec<Lash>) = std::mem::take(&mut self.lashes).into_iter().partition(|l| l.due <= tick);
        self.lashes = wait;
        let me_alive = sim.get_entity(me).is_some_and(|e| e.is_alive());
        for mut l in due {
            let valid = if l.from_self {
                me_alive
            } else {
                match l.tentacle_unit {
                    Some(uid) => self.tentacles.iter().find(|t| t.unit == Some(uid)).map(|t| l.origin = t.pos).is_some(),
                    None => self.tentacles.iter().any(|t| dist(t.pos, l.origin) < 1.0),
                }
            };
            if valid {
                self.execute_lash(sim, me, us, attack, level, &l);
            }
        }
    }

    fn sync_ai_snap(&self, me: usize) {
        if self.sim == 0 {
            return;
        }
        let snap = AiSnap {
            p: self.p,
            spirits: self.spirits.iter().map(|s| (s.target, s.unit, s.spot)).collect(),
            tentacles: self.standing_spots(),
        };
        let mut map = LIVE_AI.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() > MAP_CAP {
            let floor = self.sim.saturating_sub(MAP_CAP as u64);
            map.retain(|&(s, _), _| s >= floor);
        }
        map.insert((self.sim, me), snap);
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
            self.b = d.prophet.b;
            self.n_strike = d.prophet.n_strike;
            self.n_vessel = d.prophet.n_vessel;
            self.n_grown = d.prophet.n_grown;
            self.n_wall = d.prophet.n_wall;
        }
        self.lashes.clear();
        self.marked.clear();
        self.recent_slams.clear();
        self.own_strikes.clear();
        self.vessels.clear();
        let spirit_buff = il("e_spirit");
        for s in std::mem::take(&mut self.spirits) {
            self.put_away_spirit_unit(sim, me, &s);
            sim.entity_remove_buff(s.target, &spirit_buff);
        }
        purge_pending_spirits(sim, sid, me, None);
        self.tentacles.retain(|t| {
            t.until > tick && t.unit.is_none_or(|uid| sim.get_entity(uid).is_some_and(|e| e.is_alive()))
        });
        self.sync_ai_snap(me);
        wlog(format!("{} SPAWN: the add-on's Illaoi (player {player}, team {team}), {:?}", head(sim, me), self.p));
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, me: usize) {
        // 英雄联盟规则：俄洛伊阵亡时，所有激活的灵魂立即消散（不生成躯壳），触手在结算完生前已挥出的拍打后休眠。
        let sid = self.ensure_sim_tag(sim, me);
        let spirit_buff = il("e_spirit");
        for s in std::mem::take(&mut self.spirits) {
            self.put_away_spirit_unit(sim, me, &s);
            sim.entity_remove_buff(s.target, &spirit_buff);
        }
        purge_pending_spirits(sim, sid, me, None);
        self.vessels.clear();
        self.marked.clear();
        LIVE_AI.lock().unwrap_or_else(|e| e.into_inner()).remove(&(sid, me));

        if self.tentacles.is_empty() && self.lashes.is_empty() {
            return;
        }
        let (team, attack, level) = sim
            .get_entity(me)
            .map_or((0, 0, 1), |e| (e.team(), e.stat().attack, (e.level() as usize).max(1)));
        let handoff = DeadProphet {
            player: self.player,
            team,
            attack,
            level,
            prophet: self.clone(),
        };
        self.tentacles.clear();
        self.lashes.clear();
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

    fn on_attack(&mut self, sim: &mut StableSim<'_>, _: usize, me: usize, target: usize, damage: &mut usize) {
        if self.b.flock.get(me).is_some() {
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
        let from_self_fx = self
            .own_strikes
            .iter()
            .position(|&id| id == target)
            .map(|idx| {
                self.own_strikes.remove(idx);
            })
            .is_some();
        if from_self_fx {
            return;
        }

        let (me_team, me_pos, attack, level) = sim
            .get_entity(me)
            .map(|e| (e.team(), fpos(e.pos()), e.stat().attack, (e.level() as usize).max(1)))
            .unwrap_or((0, (0.0, 0.0), 0, 1));
        let is_spirit_unit = self.spirits.iter().any(|s| s.unit == Some(target));
        let enemy = is_spirit_unit || sim.get_entity(target).is_some_and(|e| e.team() != me_team);

        // 独立 Q（触手猛击）：攻击任何非建筑敌人（含清兵/刷野/打灵魂）时若 Q 就绪，直接从自身位置向前挥出矩形猛击！
        if enemy && tick >= self.q_next {
            if let Some(tp) = sim
                .get_entity(target)
                .filter(|e| e.is_alive() && e.is_targetable() && !e.is_tower() && e.kind() != Some(EntityKindV1::Nexus))
                .map(|e| fpos(e.pos()))
            {
                let fast = has_buff(sim, me, &il("r_on"));
                self.q_next = tick + q_cd_for(level, &self.p);
                self.lashes.push(Lash {
                    due: tick + self.slam_wind(fast),
                    why: "tentacle smash",
                    from_self: true,
                    tentacle_unit: None,
                    origin: me_pos,
                    aim: tp,
                });
                self.n_q += 1;
            }
        }

        // 仅在宿主不支持 `spawn_unit`（`s.unit.is_none()`）时使用 `on_attack` 兜底传导与虚拟灵魂扣血；
        // 有真实灵魂实体时，只有打中灵魂实体才传导伤害（避免打本体重复叠加）。
        let fallback_echo = if let Some(s) = self.spirits.iter_mut().find(|s| s.target == target && s.unit.is_none()) {
            s.virtual_hp = s.virtual_hp.saturating_sub(*damage);
            Some(s.spot)
        } else {
            None
        };
        if let Some(spot) = fallback_echo {
            let pct = echo_ratio(&self.p, attack);
            let extra = *damage * pct / 100;
            *damage += extra;
            if let Some(body) = sim.get_entity(target).map(|e| fpos(e.pos())) {
                echo_fx(sim, me, spot, body);
            }
            self.n_echo += 1;
            if self.n_echo <= 10 || self.n_echo % 100 == 0 {
                wlog(format!("{} ECHO #{} (fallback): #{target} +{extra}", head(sim, me), self.n_echo));
            }
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, player: usize, me: usize) {
        let Some(e) = sim.get_entity(me) else { return };
        let (team, attack, pos, alive, level) = (
            e.team(),
            e.stat().attack,
            fpos(e.pos()),
            e.is_alive(),
            (e.level() as usize).max(1),
        );
        let tick = sim.tick();
        self.ensure_sim_tag(sim, me);

        // 大招起跳砸地期间不可阻挡：除数据层 cc_immune 外同步清控兜底
        if alive && has_buff(sim, me, &il("r_leap")) {
            sim.entity_clear_cc(me);
        }

        let fast = has_buff(sim, me, &il("r_on"));
        self.bodies_tick(sim, me, player, team, pos, fast);
        let suids = self.spirit_uids();
        let us = units(sim, team, &suids);
        if alive {
            self.timer(sim, me, &us, pos, level);
        }
        self.signals(sim, me, &us, pos);
        self.spirits(sim, me, &us, pos, attack);
        // 重新刷新一次 `us` 以纳入刚绑定好的灵魂实体
        let suids = self.spirit_uids();
        let us = units(sim, team, &suids);
        self.lessons(sim, me, &us, attack, fast);
        self.pictures(sim, me);
        self.fire(sim, me, &us, attack, level, pos, fast, alive);
        self.sync_ai_snap(me);

        if tick >= self.next_report {
            self.next_report = tick + 1800;
            if tick > 0 {
                wlog(format!(
                    "{} WATCH: tentacles grown {} ({} on walls, {} standing), strikes {} (Q {}), lessons {}, echoes {}, vessels {}",
                    head(sim, me),
                    self.n_grown,
                    self.n_wall,
                    self.tentacles.len(),
                    self.n_strike,
                    self.n_q,
                    self.n_marked,
                    self.n_echo,
                    self.n_vessel
                ));
            }
        }
    }
}

// ===================== 专属连招与选敌 AI（IllaoiAi） =====================

#[derive(Clone, Default)]
struct IllaoiAi {
    recalling: bool,
}

impl StablePlayerAi for IllaoiAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:combo")
    }

    fn priority(&self) -> i32 {
        AI_PRIORITY
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name == HERO
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        self.recalling = pickup::still_recalling(self.recalling, base);
        if self.recalling {
            return None;
        }
        let player = ctx.player_id();
        let candidates = {
            let sim = ctx.sim()?;
            let pl = sim.get_player(player)?;
            let me = pl.champion()?;
            if !me.is_alive() {
                return None;
            }
            let mid = me.id();
            let me_team = me.team();
            let me_pos = fpos(me.pos());
            let (cur_hp, max_hp) = me.hp();
            let hp_pct = if max_hp > 0 { cur_hp * 100 / max_hp } else { 100 };

            let sid = sim_no(&sim, mid);
            let snap = LIVE_AI
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&(sid, mid))
                .cloned()
                .unwrap_or_default();
            let p = if snap.p.t_r > 0 { snap.p } else { Params::default() };

            let w_ready = me.cooldown(SkillSlotV1::Skill).is_some_and(|c| c.unlocked && c.remaining == 0)
                && !summon::has_buff(&me, &il("w_cd"));
            let e_ready = me.cooldown(SkillSlotV1::Skill2).is_some_and(|c| c.unlocked && c.remaining == 0)
                && !summon::has_buff(&me, &il("e_cd"));
            let r_ready = me.cooldown(SkillSlotV1::Ult).is_some_and(|c| c.unlocked && c.remaining == 0);

            let spirit_uids: Vec<usize> = snap.spirits.iter().filter_map(|s| s.1).collect();
            let mut champs: Vec<(usize, (f64, f64), bool)> = Vec::new();
            let mut blockers: Vec<(f64, f64)> = Vec::new();
            let mut fallback_foe: Option<(usize, f64)> = None;

            for i in 0..sim.entity_count() {
                let Some(e) = sim.entity_at(i) else { continue };
                if !e.is_alive() || !e.is_targetable() || e.team() == me_team {
                    continue;
                }
                let eid = e.id();
                if !sim.is_visible(me_team, eid) {
                    continue;
                }
                let ep = fpos(e.pos());
                let d = dist(me_pos, ep);
                if e.is_champion() {
                    let marked = summon::has_buff(&e, &il("e_spirit")) || summon::has_buff(&e, &il("e_vessel"));
                    champs.push((eid, ep, marked));
                } else if !e.is_tower() && e.kind() != Some(EntityKindV1::Nexus) && !spirit_uids.contains(&eid) {
                    blockers.push(ep);
                    if fallback_foe.is_none_or(|(_, bd)| d < bd) {
                        fallback_foe = Some((eid, d));
                    }
                }
            }

            let mut picks: Vec<InputV1> = Vec::new();

            // 1. E（灵魂试炼）未受小兵阻挡的清晰射击目标
            let clear_e_target = if e_ready {
                champs
                    .iter()
                    .filter(|(cid, cp, _)| {
                        dist(me_pos, *cp) <= p.e_range as f64
                            && !snap.spirits.iter().any(|(vt, _, _)| vt == cid)
                            && !line_blocked(me_pos, *cp, p.e_w as f64, &blockers)
                    })
                    .min_by(|a, b| dist(me_pos, a.1).total_cmp(&dist(me_pos, b.1)))
                    .map(|(cid, _, _)| *cid)
            } else {
                None
            };

            // 2. R（过界信仰）：优先在拉出灵魂后（E -> R 双倍触手）或多人抱团 / 半血反打时释放
            if r_ready {
                let best_r = champs
                    .iter()
                    .filter(|(_, cp, _)| dist(me_pos, *cp) <= p.r_range as f64)
                    .map(|(cid, cp, _)| {
                        let ch_n = champs.iter().filter(|(_, op, _)| dist(*cp, *op) <= p.r_r as f64).count();
                        let sp_n = snap.spirits.iter().filter(|(_, _, sp)| dist(*cp, *sp) <= p.r_r as f64).count();
                        (*cid, ch_n + sp_n)
                    })
                    .max_by_key(|&(_, score)| score);

                if let Some((rcid, score)) = best_r {
                    if score >= 2 || (score >= 1 && hp_pct <= 60) {
                        picks.push(InputV1::action(InputKindV1::Ult, InputTargetV1::target(rcid)));
                    } else if base.is_some_and(|b| b.kind == InputKindV1::Ult.code()) {
                        // 基础 AI 想对单人裸开大，而 E 刚好能无阻挡拉魂：先拉 E 再接 R！
                        if let Some(ecid) = clear_e_target {
                            picks.push(InputV1::action(InputKindV1::Skill2, InputTargetV1::target(ecid)));
                        }
                    }
                }
            }

            // 3. E（灵魂试炼）：有清晰无兵挡弹道时主动抽魂；若基础 AI 准备把 E 射向小兵背后，则改选无阻挡目标或先普攻/W
            if let Some(ecid) = clear_e_target {
                picks.push(InputV1::action(InputKindV1::Skill2, InputTargetV1::target(ecid)));
            } else if base.is_some_and(|b| b.kind == InputKindV1::Skill2.code()) {
                let base_blocked = base
                    .and_then(|b| champs.iter().find(|(cid, _, _)| *cid == b.target.target_id))
                    .is_some_and(|(_, cp, _)| line_blocked(me_pos, *cp, p.e_w as f64, &blockers));
                if base_blocked {
                    if let Some((fid, fd)) = fallback_foe {
                        if w_ready && fd <= p.w_range as f64 {
                            picks.push(InputV1::action(InputKindV1::Skill, InputTargetV1::target(fid)));
                        }
                        if fd <= 28_000.0 {
                            picks.push(InputV1::action(InputKindV1::Attack, InputTargetV1::target(fid)));
                        }
                    }
                }
            }

            // 4. W（严酷训诫）：优先跳砸射程内带标记/触手覆盖最多的敌方英雄；若敌方英雄拉出灵魂后逃出 W 射程，直接 W 跳砸面前的灵魂实体！
            if w_ready {
                let slam_r = slam_trigger_reach(&p);
                let best_w_champ = champs
                    .iter()
                    .filter(|(_, cp, _)| dist(me_pos, *cp) <= p.w_range as f64)
                    .max_by_key(|(_, cp, marked)| {
                        let tents = snap.tentacles.iter().filter(|&&tp| dist(tp, *cp) <= slam_r).count();
                        (usize::from(*marked), tents)
                    })
                    .map(|(cid, _, _)| *cid);

                if let Some(wcid) = best_w_champ {
                    picks.push(InputV1::action(InputKindV1::Skill, InputTargetV1::target(wcid)));
                } else {
                    let best_spirit = snap
                        .spirits
                        .iter()
                        .filter_map(|(_, suid, sp)| {
                            let uid = (*suid)?;
                            (dist(me_pos, *sp) <= p.w_range as f64
                                && sim.get_entity(uid).is_some_and(|e| e.is_alive() && e.is_targetable()))
                            .then_some(uid)
                        })
                        .next();
                    if let Some(suid) = best_spirit {
                        picks.push(InputV1::action(InputKindV1::Skill, InputTargetV1::target(suid)));
                    }
                }
            }

            picks
        };

        candidates.into_iter().find(|c| ctx.is_valid_input(c))
    }
}

struct Noop;
impl StableEffectType for Noop {
    fn apply(&self, _: &mut StableSim<'_>, _: u64, _: usize, _: InputTargetV1) {}
}

// ===================== 注册 =====================

pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (Illaoi: tentacles on the walls, the spirit's echo and leash, tentacles after the marked, rectangular slams & Spirit unit) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    wlog(format!(
        "TENTACLES: her tentacles have bodies of their own ('{TENTACLE_BODY}', spawn_unit: move speed 1, an attack that reaches \
         nowhere, {TENTACLE_HP_PCT}% of her health, AA-only, unbreakable in R, banished while they rise) and Spirit unit ('{SOUL_BODY}') - {}; \
         the add-on lashes in a dodgeable line, a destroyed body takes its tentacle. Test knobs ({}): {}",
        if KNOBS.off { "OFF by the test knobs: the tentacles are pictures as before" } else { "ON" },
        LOG_PATH.with_extension("cfg").display(),
        KNOBS.shown()
    ));
    module.add_native_passive(format!("{ID}:prophet"), Prophet::default());
    module.add_native_effect(format!("{ID}:noop"), Noop);
    module.add_native_effect(format!("{ID}:tentacle"), TentacleFx);
    module.add_native_effect(format!("{ID}:spirit"), SpiritFx);
    module.add_native_effect(format!("{ID}:pulse"), PulseFx);
    module.add_player_input_ai(IllaoiAi::default());
    host.log(
        LogLevel::Info,
        "league_illaoi loaded (wall-spaced AA-only tentacles, dodgeable rectangular slams, targetable Spirit unit & combo AI).",
    );
}

#[cfg_attr(league_bundle, allow(dead_code))]
fn init(host: &StableHost) -> StableMod {
    let mut module = StableMod::new(ID);
    register(host, &mut module);
    module
}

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
        let copy = include_str!("../override/league_illaoi.data_champion");
        let at = copy.find("\"passive_ref\": \"league_illaoi:prophet\"").expect("passive_ref");
        let rest = &copy[at..];
        let open = rest.find("\"params\":").expect("params") + "\"params\":".len();
        let body = rest[open..].trim_start();
        let end = body.find('}').expect("closing brace") + 1;
        assert_eq!(parse_params(&body[..end]), Params::default());
    }

    #[test]
    fn the_numbers_match_the_kit() {
        let src = include_str!("../../../tools/kit/build_illaoi.py");
        let p = Params::default();
        for (k, v) in [
            ("p_cd_1", p.p_cd_1),
            ("p_cd_18", p.p_cd_18),
            ("t_long", p.t_long),
            ("t_most", p.t_most),
            ("t_gap", p.t_gap as usize),
            ("t_w", p.t_w as usize),
            ("t_wind", p.t_wind),
            ("t_dim", p.t_dim),
            ("p_miss", p.p_miss),
            ("q_cd_1", p.q_cd_1),
            ("q_cd_18", p.q_cd_18),
            ("e_pull", p.e_pull as usize),
            ("e_echo", p.e_echo),
            ("e_slow", p.e_slow),
        ] {
            assert!(src.contains(&format!("\"{k}\": {v}")), "{k} differs from the kit");
        }
    }

    #[test]
    fn the_wall_edge_nearest_her_and_minimum_spacing() {
        let w = Walls::from_rows(&["....", "..#.", "....", "...."]);
        let her = (0.5 * CELL, 1.5 * CELL);
        let e = w.edge_near(her, 2.0 * CELL).unwrap();
        assert!((e.0 - 1.85 * CELL).abs() < 1.0 && (e.1 - 1.5 * CELL).abs() < 1.0, "{e:?}");
        // Once `e` is occupied, `edge_near_free` picks a distinct wall face at least `min_gap` away instead of stacking!
        let e2 = w.edge_near_free(her, 3.0 * CELL, &[e], 28_000.0).expect("a second distinct wall edge");
        assert!(dist(e, e2) >= 28_000.0, "stacked too close: {e:?} vs {e2:?}");
        let open = Walls::from_rows(&["......", "......", "......"]);
        assert_eq!(open.edge_near(her, 3.0 * CELL), None);
        assert_eq!(w.edge_near((0.5 * CELL, 3.5 * CELL), 0.5 * CELL), None);
    }

    #[test]
    fn the_map_is_the_one_nobody_stands_in_walls() {
        let w = pick(&[(16000.0, 16000.0), (944000.0, 944000.0), (480000.0, 160000.0)]);
        assert_eq!(w, builtin(GameModeKindV1::Moba));
        assert_eq!(builtin(GameModeKindV1::Moba).count(), 90);
    }

    type Rect = ((f64, f64), (f64, f64));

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
        let w = Walls::rift(Some(&rift_walls(&[((1_300_000.0, 1_100_000.0), (1_330_000.0, 1_200_000.0))])));
        let her = (1_280_000.0, 1_150_000.0);
        let e = w.edge_near(her, 60_000.0).expect("an edge of the Rift's wall");
        assert!(!w.is_wall(e.0, e.1) && w.is_wall(e.0 + 0.2 * w.cell, e.1), "against the wall's face: {e:?}");
        assert!((e.0 - 1_300_000.0).abs() < w.cell && (e.1 - her.1).abs() < w.cell, "{e:?}");
        assert_eq!(w.edge_near((1_200_000.0, 1_150_000.0), 60_000.0), None);
        assert!(!w.is_wall(1_000_000.0, 1_000_000.0) && builtin(GameModeKindV1::Moba).is_wall(1_000_000.0, 1_000_000.0));
        let native = (15.5 * CELL, 3.5 * CELL);
        assert!(builtin(GameModeKindV1::Moba).is_wall(native.0, native.1) && !w.is_wall(native.0, native.1));
        assert!(builtin(GameModeKindV1::Moba).edge_near((native.0 - 40_000.0, native.1), 60_000.0).is_some());
        assert_eq!(w.edge_near((native.0 - 40_000.0, native.1), 60_000.0), None);
    }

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
        assert_eq!(
            *walls_for(Map::Native, || panic!("the Rift's walls read on the game's own map"), &corners),
            builtin(GameModeKindV1::Moba)
        );
    }

    #[test]
    fn tentacles_autonomously_strike_spirits_and_vessels_only() {
        let me = (0.0, 0.0);
        let foes = [
            Foe { id: 1, pos: (5000.0, 0.0), champion: false, marked: false },
            Foe { id: 2, pos: (20000.0, 0.0), champion: true, marked: false },
            Foe { id: 3, pos: (29000.0, 0.0), champion: true, marked: true },
            Foe { id: 4, pos: (90000.0, 0.0), champion: true, marked: true },
        ];
        assert_eq!(choose(&foes, me, 30000.0, false).map(|f| f.id), Some(3));
        assert_eq!(choose(&foes[..2], me, 30000.0, false), None);
        // Even during R, unmarked champions are only slammed via W / Q, never autonomously without Spirit/Vessel!
        assert_eq!(choose(&foes[..2], me, 30000.0, true), None);
        assert_eq!(choose(&foes, me, 30000.0, true).map(|f| f.id), Some(3));
    }

    #[test]
    fn grows_on_its_timer_faster_with_her_level() {
        let p = Params::default();
        assert_eq!(grow_cd(1, &p), 1200);
        assert_eq!(grow_cd(18, &p), 450);
        assert_eq!(grow_cd(30, &p), 450);
        let mid = grow_cd(9, &p);
        assert!(mid < 1200 && mid > 450, "{mid}");
    }

    #[test]
    fn beside_her_left_and_right_of_the_enemy_and_line_geometry() {
        let a = beside((0.0, 0.0), Some((30000.0, 0.0)), 15000.0, 1.0);
        let b = beside((0.0, 0.0), Some((30000.0, 0.0)), 15000.0, -1.0);
        assert!((a.0).abs() < 1e-6 && (a.1 - 15000.0).abs() < 1e-6, "{a:?}");
        assert!((b.0).abs() < 1e-6 && (b.1 + 15000.0).abs() < 1e-6, "{b:?}");
        assert!(in_slam_rect((0.0, 0.0), (30000.0, 0.0), 45000.0, 10000.0, (42000.0, 8000.0)));
        assert!(!in_slam_rect((0.0, 0.0), (30000.0, 0.0), 45000.0, 10000.0, (25000.0, 16000.0)));
        assert!(line_blocked((0.0, 0.0), (60000.0, 0.0), 6500.0, &[(30000.0, 4000.0)]));
        assert!(!line_blocked((0.0, 0.0), (60000.0, 0.0), 6500.0, &[(30000.0, 15000.0)]));
    }

    #[test]
    fn a_tentacle_lives_a_minute_in_whole_sways() {
        let end = life_end(100, 3600);
        assert!(end >= 100 + 3600 && end < 100 + 3600 + SWAY_T, "{end}");
        assert_eq!((end - 100 - RISE_T) % SWAY_T, 0);
    }

    #[test]
    fn every_league_champion_has_its_own_spirit() {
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
        assert!(faces_left(false, -1000.0));
        assert!(!faces_left(true, 1000.0));
        assert!(faces_left(true, 100.0) && !faces_left(false, -100.0));
    }

    #[test]
    fn the_spirit_stands_toward_her_tethered_to_its_body() {
        let s = spirit_spot((100000.0, 0.0), (0.0, 0.0), 25000.0);
        assert!((s.0 - 75000.0).abs() < 1e-6 && s.1.abs() < 1e-6, "{s:?}");
        let s = spirit_spot((10000.0, 0.0), (0.0, 0.0), 25000.0);
        assert!((s.0 - 5000.0).abs() < 1e-6, "{s:?}");
        let l = tether_links((0.0, 0.0), (30000.0, 0.0), LINK_STEP);
        assert_eq!(l.len(), 3);
        assert!((l[0].0 .0 - 5000.0).abs() < 1e-6 && (l[2].0 .0 - 25000.0).abs() < 1e-6);
        assert_eq!(l[1].1, (1.0, 0.0));
        assert!(tether_links((0.0, 0.0), (1000.0, 0.0), LINK_STEP).is_empty());
    }

    #[test]
    fn the_bodies_are_built_from_her_numbers() {
        let hers = StatV1 {
            attack: 120,
            magic_power: 0,
            hp: 1500,
            defence: 50,
            magic_resistance: 40,
            move_speed: 1000,
            hp_regen: 4,
            stack: 0,
            crit_chance: 0,
        };
        let b = tentacle_spec(&hers, 2500, 3_618);
        assert_eq!((b.name.as_str(), b.life), (TENTACLE_BODY, 3_618));
        assert_eq!(
            b.stat,
            StatV1 {
                attack: 0,
                magic_power: 0,
                hp: 500,
                defence: 0,
                magic_resistance: 0,
                move_speed: 1,
                hp_regen: 0,
                stack: 0,
                crit_chance: 0
            }
        );
        assert_eq!((b.attack.attack, b.attack.attack_ratio, b.attack.range), (0, 0, TENTACLE_REACH));
        assert_eq!(tentacle_spec(&StatV1::default(), 0, 1).stat.hp, 1);
        assert!(summon::handoff(T_UID, usize::MAX).len() <= BUFF_NAME_CAP);
    }

    use super::mock::{champion, MPlayer, World};

    const GAREN: usize = 1;
    const DARIUS: usize = 2;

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

    fn world() -> (World, Prophet) {
        log_file();
        let mut w = World::default();
        let mut illaoi = champion("league_illaoi", 0, 300_000.0, 300_000.0);
        (illaoi.hp, illaoi.max) = (2500, 2500);
        illaoi.stat.attack = 100;
        let mut garen = champion("league_garen", 1, 320_000.0, 300_000.0);
        (garen.hp, garen.max) = (2000, 2000);
        garen.stat.defence = 40;
        garen.stat.magic_resistance = 35;
        w.units = vec![
            illaoi,
            garen,
            champion("league_darius", 1, 600_000.0, 600_000.0),
            champion("league_ahri", 0, 100_000.0, 100_000.0),
        ];
        w.players = vec![
            MPlayer { team: 0, champion: 0, ..Default::default() },
            MPlayer { team: 1, champion: GAREN, ..Default::default() },
        ];
        let mut me = Prophet::default();
        me.configure("{}");
        me.next_grow = usize::MAX;
        me.q_next = usize::MAX;
        w.sim(|sim| me.on_spawn(sim, 0, 0));
        (w, me)
    }

    fn tick(w: &mut World, me: &mut Prophet) {
        for (name, caster, input) in w.due() {
            w.sim(|sim| match name.as_str() {
                "league_illaoi:tentacle" => TentacleFx.apply(sim, 0, caster, input),
                "league_illaoi:spirit" => SpiritFx.apply(sim, 0, caster, input),
                "league_illaoi:pulse" => PulseFx.apply(sim, 0, caster, input),
                "league_illaoi:noop" => {}
                other => panic!("an effect nobody registered: {other}"),
            });
        }
        if w.units[0].hp > 0 {
            w.sim(|sim| me.on_update(sim, 0, 0, 0));
        }
        w.step();
    }

    fn run(w: &mut World, me: &mut Prophet, n: usize) {
        for _ in 0..n {
            tick(w, me);
        }
    }

    fn grow(w: &mut World, me: &mut Prophet, at: (f64, f64)) {
        w.sim(|sim| {
            let us = units(sim, 0, &[]);
            me.grow(sim, 0, &us, at, at, "a test");
        });
    }

    fn bodies(w: &World) -> Vec<usize> {
        w.spawns.iter().filter(|s| s.name == TENTACLE_BODY).filter_map(|s| s.gave).collect()
    }

    fn spirit_bodies(w: &World) -> Vec<usize> {
        w.spawns.iter().filter(|s| s.name == SOUL_BODY).filter_map(|s| s.gave).collect()
    }

    #[test]
    fn a_tentacle_gets_a_body_that_is_aa_only_and_lashes_in_a_dodgeable_line() {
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
        assert!(w.has(ids[0], &il("t_aa_only")), "tentacle body must have skill_damaged_reduce=100 buff");
        assert_eq!(w.viewed(&il("tentacle_rise")), 1);
        assert_eq!(me.tentacles[0].unit, Some(ids[0]));
        run(&mut w, &mut me, 200);
        assert_eq!(w.viewed(&il("tentacle_sway")), 0);

        // Harsh Lesson on Garen: after windup `t_wind`, hits Garen + heals 5% missing HP!
        let wind = me.p.t_wind;
        w.heal_on = true;
        w.units[0].hp = 1500; // missing 1000 HP -> 5% missing = 50 heal!
        w.units[GAREN].buffs.push((BuffV1::timed(&il("w_mark"), 120), 120));
        run(&mut w, &mut me, wind + 3);
        assert!(w.dealt(0, DamageTypeV1::Ad).iter().any(|d| d.0 == GAREN));
        assert_eq!(w.units[0].hp, 1550, "tentacle slam on champion must heal 5% missing HP");

        // Dodging test: Garen walks sideways out of the `2*t_w` rectangle during windup -> takes 0 slam damage!
        let before = w.dealt(0, DamageTypeV1::Ad).len();
        w.units[GAREN].buffs.push((BuffV1::timed(&il("w_mark"), 120), 120));
        run(&mut w, &mut me, 2); // W bonus %HP fires on mark consumption, slam queued
        let after_mark = w.dealt(0, DamageTypeV1::Ad).len();
        assert_eq!(after_mark, before + 1, "only W's AD %HP bonus dealt so far");
        w.units[GAREN].y += 25_000.0; // sidestep outside half-width 10,000!
        run(&mut w, &mut me, wind + 4);
        assert_eq!(w.dealt(0, DamageTypeV1::Ad).len(), after_mark, "sidestepping during windup must dodge tentacle slam");

        // Destroyed tentacle disappears
        w.hurt(ids[0], 1_000_000);
        run(&mut w, &mut me, 3);
        assert!(me.tentacles.is_empty());
    }

    #[test]
    fn standalone_q_slams_on_open_ground_with_zero_wall_tentacles_and_hits_aoe_line() {
        let (mut w, mut me) = world();
        assert!(me.tentacles.is_empty(), "0 standing tentacles");
        me.q_next = 0;
        // Put Darius right behind Garen on the same line (within 45k x 20k rectangle from Illaoi)
        (w.units[DARIUS].x, w.units[DARIUS].y) = (338_000.0, 304_000.0);
        let wind = me.p.t_wind;
        let mut dmg = 80;
        w.sim(|sim| me.on_attack(sim, 0, 0, GAREN, &mut dmg));
        assert_eq!(me.n_q, 1, "Q Tentacle Smash must trigger even with 0 standing tentacles");
        run(&mut w, &mut me, wind + 2);
        let hits = w.dealt(0, DamageTypeV1::Ad);
        assert!(hits.iter().any(|d| d.0 == GAREN), "Q rectangle hit Garen");
        assert!(hits.iter().any(|d| d.0 == DARIUS), "Q rectangle hit Darius in the same line");
    }

    #[test]
    fn spirit_spawns_targetable_unit_echoes_damage_and_only_vessels_on_kill_or_leash() {
        let (mut w, mut me) = world();
        w.units[GAREN].buffs.push((BuffV1::timed(&il("e_spirit"), 420), 420));
        run(&mut w, &mut me, 3);
        let sids = spirit_bodies(&w);
        assert_eq!(sids.len(), 1, "pulled Spirit must spawn a real targetable SOUL_BODY unit");
        let suid = sids[0];
        assert_eq!(w.units[suid].team, 1, "Spirit unit must be on enemy team so Illaoi & allies can attack it");
        assert_eq!(w.units[suid].hp, 2000, "Spirit unit starts with target's current HP");

        // Ally or Illaoi deals 400 HP damage to the Spirit unit -> echoes (25 + 8)% = 33% = 132 Fixed damage to Garen!
        w.hurt(suid, 400);
        run(&mut w, &mut me, 2);
        let echoed: Vec<_> = w.dealt(0, DamageTypeV1::Fixed);
        assert_eq!(echoed.len(), 1);
        assert_eq!(echoed[0], (GAREN, 132), "Spirit HP loss must echo post-mitigation damage to Garen");
        assert!(!w.has(GAREN, &il("e_vessel")), "not yet a Vessel while Spirit lives");

        // Kill the Spirit unit -> remaining 1600 HP echoes 528 damage AND Garen immediately becomes a slowed Vessel + grows tentacle!
        w.hurt(suid, 2000);
        run(&mut w, &mut me, 3);
        assert!(w.has(GAREN, &il("e_vessel")), "killing the Spirit must turn Garen into a Vessel");
        assert!(w.has(GAREN, &il("e_slow")), "becoming a Vessel must apply 80% slow");
        assert_eq!(me.n_vessel, 1);
        assert!(!me.tentacles.is_empty(), "Vessel immediately grows a tentacle");
    }

    #[test]
    fn spirit_defended_until_timer_expires_does_not_create_vessel() {
        let (mut w, mut me) = world();
        w.units[GAREN].buffs.push((BuffV1::timed(&il("e_spirit"), 420), 420));
        run(&mut w, &mut me, 430);
        assert!(me.spirits.is_empty());
        assert_eq!(me.n_vessel, 0, "League rule: surviving E timer without losing Spirit or breaking leash avoids Vessel");
        assert!(!w.has(GAREN, &il("e_vessel")));
    }

    #[test]
    fn multi_tentacle_volley_applies_diminishing_damage_after_first_hit() {
        let (mut w, mut me) = world();
        me.walls = Some(Cow::Owned(Walls::rift(None)));
        grow(&mut w, &mut me, (295_000.0, 295_000.0));
        grow(&mut w, &mut me, (325_000.0, 295_000.0));
        run(&mut w, &mut me, 3);
        assert_eq!(me.tentacles.len(), 2);
        let wait = me.p.t_wind + me.p.w_gap + 4;
        w.units[GAREN].buffs.push((BuffV1::timed(&il("w_mark"), 120), 120));
        run(&mut w, &mut me, wait);
        // Filter out W's flat %HP bonus (40) to inspect the two tentacle slams
        let slams: Vec<usize> = w.dealt(0, DamageTypeV1::Ad).into_iter().map(|d| d.1).filter(|&d| d != 40).collect();
        assert_eq!(slams.len(), 2);
        assert!(slams[1] < slams[0], "second tentacle in same volley must deal diminished ({slams:?})");
        assert_eq!(slams[1], slams[0] * me.p.t_dim / 100);
    }

    #[test]
    fn a_tentacle_pushed_out_puts_its_body_away() {
        let (mut w, mut me) = world();
        for k in 0..me.p.t_most {
            grow(&mut w, &mut me, (260_000.0 + 35_000.0 * k as f64, 300_000.0));
            run(&mut w, &mut me, 3);
        }
        let first = bodies(&w)[0];
        let banished = w.banishes.len();
        grow(&mut w, &mut me, (220_000.0, 300_000.0));
        assert_eq!(w.banishes.len(), banished + 1);
        let b = w.banishes.last().unwrap();
        assert!(b.2 == first && b.3 > 1000, "{:?}", b);
        assert_eq!(w.viewed(&il("tentacle_sink")), 1);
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
        let fast_wait = me.p.t_wind / 2 + 3;
        // Activate R (`r_on`): 50% faster slam windup + unbreakable tentacles
        w.units[0].buffs.push((BuffV1::timed(&il("r_on"), 480), 480));
        // W #1
        w.units[GAREN].buffs.push((BuffV1::timed(&il("w_mark"), 240), 240));
        run(&mut w, &mut me, fast_wait);
        assert!(!w.has(GAREN, &il("w_mark")), "w_mark should be consumed immediately");
        let t_body = bodies(&w)[0];
        assert!(w.has(t_body, &il("t_r_inv")), "tentacle must be unbreakable during R");
        let after_w1 = w.dealt(0, DamageTypeV1::Ad).len();
        assert_eq!(after_w1, 2, "W %HP bonus + 1 tentacle slam");
        // W #2 100 ticks later during R
        run(&mut w, &mut me, 95);
        w.units[GAREN].buffs.push((BuffV1::timed(&il("w_mark"), 240), 240));
        run(&mut w, &mut me, fast_wait);
        let after_w2 = w.dealt(0, DamageTypeV1::Ad).len();
        assert_eq!(after_w2, 4, "second W during R must slam immediately");
        run(&mut w, &mut me, 260);
        assert_eq!(w.dealt(0, DamageTypeV1::Ad).len(), 4, "no phantom delayed lash");
    }

    #[test]
    fn tentacle_strike_does_not_recurse_q_and_towers_never_trigger_q() {
        let (mut w, mut me) = world();
        me.q_next = 0;
        grow(&mut w, &mut me, (310_000.0, 300_000.0));
        run(&mut w, &mut me, 3);
        // Self-marked strike must NOT trigger Q lash
        let tick_now = w.tick;
        me.mark_own_damage(tick_now, GAREN);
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
    fn ult_tentacles_exceed_passive_cap_and_last_8s_including_pulled_spirit() {
        let (mut w, mut me) = world();
        for k in 0..me.p.t_most {
            grow(&mut w, &mut me, (250_000.0 + 35_000.0 * k as f64, 270_000.0));
            run(&mut w, &mut me, 2);
        }
        assert_eq!(me.tentacles.len(), me.p.t_most);
        // Pull Garen's spirit so R hits BOTH Garen AND his Spirit -> spawns +2 R tentacles!
        w.units[GAREN].buffs.push((BuffV1::timed(&il("e_spirit"), 420), 420));
        run(&mut w, &mut me, 2);
        w.units[0].buffs.push((BuffV1::timed(&il("r_new"), 2), 2));
        run(&mut w, &mut me, 2);
        assert_eq!(me.tentacles.len(), me.p.t_most + 2, "R hitting Garen + Spirit must spawn 2 extra tentacles beyond passive cap");
        let ult_t = me.tentacles.last().unwrap();
        assert!(ult_t.from_ult);
        assert!(ult_t.until < w.tick + ULT_TENTACLE_LIFE + SWAY_T + 10);
    }

    #[test]
    fn death_fades_spirit_without_vessel_and_finishes_in_flight_slam_only() {
        let (mut w, mut me) = world();
        grow(&mut w, &mut me, (310_000.0, 300_000.0));
        run(&mut w, &mut me, 3);
        w.units[GAREN].buffs.push((BuffV1::timed(&il("e_spirit"), 420), 420));
        w.units[GAREN].buffs.push((BuffV1::timed(&il("w_mark"), 240), 240));
        run(&mut w, &mut me, 3);
        assert_eq!(me.spirits.len(), 1);
        assert_eq!(me.lashes.len(), 1, "one W slam in windup before death");
        // Illaoi dies mid-windup: Spirit fades without Vessel, in-flight W slam finishes, no further autonomous slams!
        let wind = me.p.t_wind;
        w.units[0].hp = 0;
        w.sim(|sim| me.on_dead(sim, 0));
        assert!(!w.has(GAREN, &il("e_spirit")));
        assert_eq!(me.n_vessel, 0);
        run(&mut w, &mut me, wind + 5);
        assert!(w.dealt(0, DamageTypeV1::Ad).len() >= 2, "in-flight slam before death finished");
        let count_after_windup = w.dealt(0, DamageTypeV1::Ad).len();
        run(&mut w, &mut me, 150);
        assert_eq!(w.dealt(0, DamageTypeV1::Ad).len(), count_after_windup, "dormant tentacles while dead must not start new slams");
    }

    #[test]
    fn respawn_drops_expired_spirits_without_phantom_vessel() {
        let (mut w, mut me) = world();
        w.units[GAREN].buffs.push((BuffV1::timed(&il("e_spirit"), 300), 300));
        run(&mut w, &mut me, 2);
        assert_eq!(me.spirits.len(), 1);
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
            "TENTACLE SPAWN #",
            "banished while it rises: yes: 'league_illaoi_tentacle_body' for ",
            "attack 0 ap 30 hp 500 def 0 mr 0 speed 1",
            "TENTACLE #1 LOOK #",
            "#4 reads back as name 'league_illaoi_tentacle_body'",
            "; in a wall cell: ",
            "OVER #",
            "KILLED after ",
            "p1 gold +4",
            "the tentacle is gone: it lashes no more",
        ] {
            assert!(has(what), "missing {what:?} in the log:\n{}", mine.join("\n"));
        }
    }

    #[test]
    fn spirit_retires_cleanly_on_leash_target_death_illaoi_death_and_pending_race() {
        // 1) Leash break: removes `soul_imm` (cc_immune), banishes AND sets hp = 0 immediately (no lingering floating HP bar!)
        let (mut w, mut me) = world();
        w.units[GAREN].buffs.push((BuffV1::timed(&il("e_spirit"), 420), 420));
        run(&mut w, &mut me, 3);
        let suid = spirit_bodies(&w)[0];
        assert!(w.has(suid, &il("soul_imm")), "active Spirit must carry cc_immune");
        assert!(w.units[suid].hp > 0);
        w.units[GAREN].x += 200_000.0; // walk off `e_leash`
        run(&mut w, &mut me, 1);
        assert!(!w.has(suid, &il("soul_imm")), "cc_immune must be removed before banish so engine never refuses");
        assert!(w.units[suid].banished > 0, "Spirit unit must be banished on leash break");
        assert_eq!(w.units[suid].hp, 0, "Spirit unit HP must be zeroed immediately so no floating HP bar remains");

        // 2) Target champion dies while Spirit is out (`SpiritEnd::TargetGone`) -> immediate HP bar & entity cleanup!
        let (mut w2, mut me2) = world();
        w2.units[GAREN].buffs.push((BuffV1::timed(&il("e_spirit"), 420), 420));
        run(&mut w2, &mut me2, 3);
        let suid2 = spirit_bodies(&w2)[0];
        w2.units[GAREN].hp = 0;
        run(&mut w2, &mut me2, 1);
        assert!(!w2.has(suid2, &il("soul_imm")));
        assert!(w2.units[suid2].banished > 0);
        assert_eq!(w2.units[suid2].hp, 0, "dead target's Spirit unit must vanish on the same tick");

        // 3) 1-tick async `:spirit` queue race: Illaoi dies right after `on_update` queued `:spirit` before `SpiritFx` ran!
        let (mut w3, mut me3) = world();
        w3.units[GAREN].buffs.push((BuffV1::timed(&il("e_spirit"), 420), 420));
        w3.sim(|sim| me3.on_update(sim, 0, 0, 0)); // queues `:spirit` for next tick (`s.unit` is still None)
        w3.units[0].hp = 0;
        w3.sim(|sim| me3.on_dead(sim, 0));
        w3.step();
        run(&mut w3, &mut me3, 3);
        assert!(
            spirit_bodies(&w3).into_iter().all(|id| w3.units[id].hp == 0),
            "pending `:spirit` effect after Illaoi's death must never spawn an orphaned 7s HP bar"
        );
    }

    #[test]
    fn wall_tentacle_is_cc_immune_snaps_back_when_displaced_and_clears_cc_immune_on_put_away() {
        let (mut w, mut me) = world();
        grow(&mut w, &mut me, (310_000.0, 300_000.0));
        let anchor = me.tentacles[0].pos;
        run(&mut w, &mut me, 3);
        let tid = bodies(&w)[0];
        assert!(
            w.units[tid].buffs.iter().any(|(b, _)| b.name() == il("t_aa_only") && b.cc_immune && b.skill_damaged_reduce == 100),
            "settled wall tentacle must be both AA-only and CC-immune"
        );
        // Simulate a 40,000-unit displacement -> next tick snaps tentacle back to wall anchor without moving `t.pos`
        (w.units[tid].x, w.units[tid].y) = (anchor.0 - 40_000.0, anchor.1 + 25_000.0);
        run(&mut w, &mut me, 1);
        assert!((w.units[tid].x - anchor.0).abs() <= 1.0 && (w.units[tid].y - anchor.1).abs() <= 1.0);
        assert!((me.tentacles[0].pos.0 - anchor.0).abs() <= 1.0);

        // Push out `tid` with `t_most` new tentacles -> `t_aa_only` (`cc_immune`) must be removed before banishing!
        for k in 0..me.p.t_most {
            grow(&mut w, &mut me, (200_000.0 + 35_000.0 * k as f64, 240_000.0));
            run(&mut w, &mut me, 2);
        }
        assert!(!w.has(tid, &il("t_aa_only")), "cc_immune buff must be cleared before banishing retired tentacle");
        assert!(w.units[tid].banished >= SINK_T);
    }

    #[test]
    fn ult_tentacle_records_real_8s_life_in_flock_plays_sink_and_times_out_cleanly() {
        let (mut w, mut me) = world();
        w.units[0].buffs.push((BuffV1::timed(&il("r_new"), 2), 2));
        run(&mut w, &mut me, 3);
        let tid = bodies(&w)[0];
        let member_life = me.b.flock.get(tid).expect("ult tentacle in flock").unit.life;
        assert!(member_life < 600, "ult tentacle life in Flock must be ~535 ticks, not 3600 ({member_life})");
        run(&mut w, &mut me, member_life + 10);
        assert!(w.viewed(&il("tentacle_sink")) >= 1, "expiring ult tentacle must play tentacle_sink");
        let text = std::fs::read_to_string(log_file()).expect("the log");
        assert!(
            text.lines().any(|l| l.contains("TIMED OUT after ") && l.contains(&format!("of {member_life} ticks"))),
            "expiring ult tentacle must log TIMED OUT of its own life, not KILLED of 3600"
        );
    }

    #[test]
    fn wall_tentacle_at_58k_reaches_and_slams_pulled_spirit_and_open_ground_ult_avoids_spirit_overlap() {
        let (mut w, mut me) = world();
        me.walls = Some(Cow::Owned(Walls::rift(None)));
        // Pull Garen's spirit (`spot` is between Garen at 320k and Illaoi at 300k -> `(310_000, 300_000)`)
        w.units[GAREN].buffs.push((BuffV1::timed(&il("e_spirit"), 420), 420));
        run(&mut w, &mut me, 3);
        let spirit_pos = me.spirits[0].spot;

        // Place a tentacle 58,000 away (matching real match wall distances 49k..60k) -> must autonomously slam the Spirit!
        grow(&mut w, &mut me, (spirit_pos.0, spirit_pos.1 + 58_000.0));
        let wait = me.p.t_first + me.p.t_wind + 5;
        run(&mut w, &mut me, wait);
        assert!(
            !w.dealt(0, DamageTypeV1::Fixed).is_empty(),
            "tentacle standing 58k away on a nearby wall must reach & slam the pulled Spirit, echoing Fixed damage"
        );

        // Open-ground R tentacle spawn must NEVER overlap `(0, 0)` on top of the Spirit's exact coordinate!
        w.units[0].buffs.push((BuffV1::timed(&il("r_new"), 2), 2));
        run(&mut w, &mut me, 2);
        for t in &me.tentacles {
            assert!(
                dist(t.pos, spirit_pos) >= 10_000.0,
                "tentacle spawned on top of Spirit ({:?} vs {:?}), overlapping HP bars",
                t.pos,
                spirit_pos
            );
        }
    }
}
