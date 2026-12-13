//! 召唤师峡谷布局（用户 2026-10-23：「这游戏能改地图吗 做成lol那样」「先做 A+B：贴图换成峡谷风格，用 MapCustomizer 把塔、
//! 野怪营地、水晶、泉水挪到峡谷对应的位置，墙的形状不动」「几乎一样的布局那种 你试试吧」）。
//!
//! 游戏的 5v5 地图本来就是缩小的峡谷：三条路、四块野区、上河道大野怪（Morgard）、下河道大野怪（Serpen）。这里用地图钩子把
//! 塔和营地挪到英雄联盟里的位置（峡谷坐标按 14870 → 960000 缩放、y 轴翻转），墙和草丛不动——寻路和视野是离线烘好的，
//! 只认原来的墙（SDK `StableMapCustomizer` 的说明）。贴图（`aseprite_resources/ingame/5v5/`）由 `paint_rift.py` 画。
//!
//! 摆法：
//! - 每路两座塔对应峡谷的外塔和内塔（游戏没有高地塔、召唤水晶：塔的种类是引擎写死的枚举）。塔只沿兵线挪，离兵线的距离
//!   保持原样（上路 x = 48000、下路 y = 912000、中路在 x + y = 960000 上）。
//! - 四种营地：Stump = 蓝 buff、Mushroom = 三狼、Rhino = 红 buff、Bee = 石甲虫。峡谷的位置贴墙、在草丛里或两个营地挤在
//!   一起的，取最近的离墙 32000 以上、离草丛 24000 以上、离兵线 80000 以上（原版 Bee 就是 80000）、同一块野区的两个营地
//!   相隔 90000 以上的点（三狼偏 23000、红 buff 偏 37000、石甲虫偏 7000）。
//! - 大野怪在河道（x = y）上：峡谷的大龙 / 小龙投影到对角线上。
//! - 水晶、泉水不动：峡谷位置只差 11000，而波比、悠米的附加包按原来的水晶坐标找家。
//! - 红方：原版地图沿河道对角线镜像（红方坐标 = 蓝方的 x、y 互换），墙也是这样摆的，所以红方照这个规矩，不按峡谷的中心对称。
//!
//! 营地后来不挪了：游戏刷野怪不看地图文档里的营地。11-20 实测文档改成峡谷位置后，小龙照样刷在 (672000, 672000)、
//! 大龙在 (288000, 288000)，小地图上的野怪图标也在原处。所以现在只挪塔，营地留原版，贴图也按原版营地画（0.1.2）。
//! 下面的 CAMPS 是峡谷里的营地位置，留着备查。
//!
//! 0.2.0 小地图（用户 2026-12-13：「小地图也可以更新一下 … 还原出来一个小版本的召唤师峡谷地图 还可以加上高地塔和水晶 还有
//! 塔皮镀层」「改 league_rift」「按照你推荐的来」）：底图按英雄联盟小地图的配色重画，高地塔、召唤水晶画在底图上；游戏画的
//! 塔、基地水晶的图标每帧换成本包的（本机有英雄联盟的图标就用它们），开着 Turret Plating 时塔下面画还剩几层镀层。
//! 见 src/minimap.rs、src/plates.rs。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_rift.log`，每种地图第一次建图时写一次挪了什么；小地图换没换成
//! （`MINIMAP`）、镀层读到了什么（`PLATING`）、塔的格子变了（`PLATES`）。

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use mod_api_stable::*;

pub mod minimap;
pub mod plates;
pub mod ui;

const ID: &str = "league_rift";
/// 本包的版本（mod.mod_info 的）：和大小龙、海克斯大乱斗、电竞一样，league_addons 的 build.rs 给每个 league_* 文件夹
/// ADDON_VERSION_<id>；单独编的时候（没有那个变量）用 Cargo 的，两边一样（0.2.0）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_rift") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 蓝方的塔：（种类，位置）。红方是 x、y 互换。
pub const TOWERS: [(&str, (i64, i64)); 8] = [
    ("Top", (48_000, 286_000)),      // 峡谷上路外塔 (981, 10441)
    ("Top2", (48_000, 528_000)),     // 上路内塔 (1512, 6699)
    ("Mid", (395_000, 565_000)),     // 中路外塔 (5846, 6396)
    ("Mid2", (318_000, 642_000)),    // 中路内塔 (5048, 4812)
    ("Bottom", (678_000, 912_000)),  // 下路外塔 (10504, 1029)
    ("Bottom2", (447_000, 912_000)), // 下路内塔 (6919, 1483)
    ("TwinA", (113_000, 813_000)),   // 水晶塔 (1748, 2270)
    ("TwinB", (141_000, 843_000)),   // 水晶塔 (2177, 1807)
];

/// 峡谷里蓝方的营地。红方是 x、y 互换；大野怪在对角线上，两边同一个点。
/// 写进地图文档不生效（见开头），现在没用上。
pub const CAMPS: [(&str, (i64, i64)); 6] = [
    ("Stump", (247_000, 450_000)),    // 蓝 buff (3821, 7901)
    ("Mushroom", (222_000, 545_000)), // 三狼 (3783, 6496)
    ("Rhino", (482_000, 729_000)),    // 红 buff (7765, 4064)
    ("Bee", (552_000, 787_000)),      // 石甲虫 (8482, 2756)
    ("Morgard", (304_000, 304_000)),  // 大龙 (5007, 10471)
    ("Serpen", (656_000, 656_000)),   // 小龙 (9866, 4414)
];

// ===================== 日志 =====================

static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
static DUMPED: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_RIFT_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_rift.log");
        }
    }
    PathBuf::from("league_rift.log")
}

fn wlog(msg: impl AsRef<str>) {
    // 测试不写真的日志（用户的 data 文件夹）
    if cfg!(test) && std::env::var_os("LEAGUE_RIFT_LOG").is_none() {
        return;
    }
    let mut file = LOG_FILE.lock().unwrap_or_else(|e| e.into_inner());
    if file.is_none() {
        let path = log_path();
        let _ = std::fs::rename(&path, path.with_extension("prev.log"));
        *file = OpenOptions::new().create(true).write(true).truncate(true).open(&path).ok();
        if let Some(f) = file.as_mut() {
            let _ = f.write_all(format!("league_rift v{VERSION}\n").as_bytes());
        }
    }
    if let Some(f) = file.as_mut() {
        let _ = f.write_all(format!("{}\n", msg.as_ref()).as_bytes());
    }
}

/// 同一种日志：头 [`LOG_FIRST`] 条都写，以后每 [`LOG_EVERY`] 条写一条。-> 这是第几条（不写：None）。
const LOG_FIRST: usize = 40;
const LOG_EVERY: usize = 500;
static COUNTS: Mutex<Option<HashMap<&'static str, usize>>> = Mutex::new(None);

fn counted(kind: &'static str) -> Option<usize> {
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.get_or_insert_with(HashMap::new).entry(kind).or_insert(0);
    *n += 1;
    (*n <= LOG_FIRST || *n % LOG_EVERY == 0).then_some(*n)
}

// ===================== 地图 =====================

fn pair((x, y): (i64, i64)) -> String {
    format!("[[{x},{y}],[{y},{x}]]")
}

/// 把 `list` 里每个已知种类的 `pos` 换成峡谷的。返回（挪了的，不认得的种类）。
fn place(doc: &mut StableJsonDoc<'_>, list: &str, table: &[(&str, (i64, i64))]) -> (Vec<String>, Vec<String>) {
    let (mut moved, mut unknown) = (Vec::new(), Vec::new());
    for i in 0.. {
        let Some(ty) = doc.get_string(&format!("{list}.{i}.ty")) else { break };
        let path = format!("{list}.{i}.pos");
        match table.iter().find(|(t, _)| *t == ty) {
            Some(&(_, at)) => {
                let old = doc.get_json(&path).unwrap_or_default();
                if doc.set_json(&path, &pair(at)) {
                    moved.push(format!("{ty} {old} -> {}", pair(at)));
                } else {
                    unknown.push(format!("{ty} (write refused)"));
                }
            }
            None => unknown.push(ty),
        }
    }
    (moved, unknown)
}

pub struct Rift;
impl StableMapCustomizer for Rift {
    fn customize(&self, mode: Option<GameModeKindV1>, doc: &mut StableJsonDoc<'_>) {
        if mode != Some(GameModeKindV1::Moba) {
            return;
        }
        // 营地不动，游戏不从这里取刷怪点
        let towers = place(doc, "towers", &TOWERS);
        let first = {
            let mut dumped = DUMPED.lock().unwrap_or_else(|e| e.into_inner());
            !dumped.contains(&0) && {
                dumped.push(0);
                true
            }
        };
        if first {
            let mut out = format!("== {ID} v{VERSION}: 5v5 map laid out as Summoner's Rift ==\n");
            for (name, (moved, unknown)) in [("towers", &towers)] {
                out += &format!("{name}: {} moved", moved.len());
                if !unknown.is_empty() {
                    out += &format!(", left as they were: {unknown:?}");
                }
                out += "\n";
                for m in moved {
                    out += &format!("  {m}\n");
                }
            }
            for key in ["towers", "camps"] {
                out += &format!("{key} now = {}\n", doc.get_json(key).unwrap_or_else(|| "<none>".into()));
            }
            wlog(out);
        }
    }
}

// ===================== 小地图 =====================

/// 比赛钩子：屏幕上那一场的塔血（镀层格子用）。
pub struct Hook;
impl StableMatchHook for Hook {
    fn on_match_tick(&self, sim: &mut StableSim<'_>, _rng_seed: u64) {
        plates::on_tick(sim);
    }
}

/// 不是比赛画面的界面（经营主界面、阵容、结算……：`is_in_game()` 说的是整份经营游戏，这些也算）。
fn off_match(scene: Option<ClientSceneKindV1>) -> bool {
    use ClientSceneKindV1::*;
    matches!(scene, Some(Main | Lineup | StadiumEntrance | MatchResult | LockerRoom | ChampionshipCelebration | AwardsCeremony
                         | SetFeedback | MvpHighlight))
}

fn shown(ctx: &StableClient<'_>, path: &str) -> bool {
    let parts: Vec<&str> = path.split('.').collect();
    (1..=parts.len()).all(|n| ctx.ui_visible(&parts[..n].join(".")) == Some(true))
}

/// 客户端扩展：喂屏幕时钟（game_places::clock：镀层格子按屏幕上这一刻的塔血），每帧换小地图的底图和图标。
pub struct Client;
impl StableExtension for Client {
    fn post_update(&self, ctx: &mut StableClient<'_>, _dt: u64) {
        if !ctx.is_in_game() || off_match(ctx.client_scene_kind()) {
            game_places::clock::observe(false, None);
            return;
        }
        let path = game_places::clock::CLOCK_PATH;
        let text = shown(ctx, path).then(|| ctx.ui_text(path)).flatten();
        game_places::clock::observe(true, text.as_deref());
    }

    fn post_render(&self, ctx: &mut StableClient<'_>) {
        if ctx.is_in_game() && !off_match(ctx.client_scene_kind()) {
            minimap::fix(ctx);
        }
    }
}

pub fn register(host: &StableHost, module: &mut StableMod) {
    module.set_map_customizer(Rift);
    module.set_match_hook(Hook);
    module.set_extension(Client);
    host.log(LogLevel::Info, "league_rift loaded (5v5 towers at their Summoner's Rift places; camps stay where the game spawns them; \
                              League-style minimap with turret plates).");
}

fn init(host: &StableHost) -> StableMod {
    let mut module = StableMod::new(ID);
    register(host, &mut module);
    module
}

declare_stable_mod!(init, requires = 10);

#[cfg(test)]
mod tests {
    use super::*;

    /// 日志头印的版本就是 mod.mod_info 的（游戏 MOD 菜单里显示的那个）。
    #[test]
    fn the_version_is_the_mod_infos() {
        let info = include_str!("../mod.mod_info");
        assert!(info.contains(&format!("\"version\": \"{VERSION}\"")), "VERSION {VERSION} is not mod.mod_info's");
    }

    #[test]
    fn red_is_blue_mirrored_over_the_river() {
        assert_eq!(pair((48_000, 286_000)), "[[48000,286000],[286000,48000]]");
    }

    #[test]
    fn epic_camps_sit_on_the_river() {
        for (ty, (x, y)) in CAMPS {
            if ty == "Morgard" || ty == "Serpen" {
                assert_eq!(x, y, "{ty}");
            }
        }
    }

    /// 0.5.1 引擎 `MapDef::moba` 的墙（30 × 30，每格 32000；0.6.4 日志里的一样）。
    const WALLS: [&str; 30] = [
        "..............................",
        "..............................",
        "..............................",
        "...............##.####........",
        "......#...###........#........",
        "...............#.....#........",
        "....#..........#..............",
        "............#.................",
        "............#...##.......##...",
        "............##...#.....#..#...",
        "....#..................#..#...",
        "....#........#.......#........",
        "....#..###..........##........",
        ".........#.#........#..###....",
        ".........................#....",
        "...#.##..................#....",
        "...#....#.........#.#.........",
        "........##..........##........",
        "...#............#.............",
        "...#....................#.....",
        "...#........##..##......#.....",
        "...###.....##....#......#.....",
        "..............................",
        ".........##..#...........#....",
        ".............#.....###........",
        "........#....###.......#......",
        "........###...................",
        "..............................",
        "..............................",
        "..............................",
    ];

    fn wall_distance(x: i64, y: i64) -> f64 {
        grid_distance(&WALLS, b'.', x, y)
    }

    /// 草丛格子（非 0 是草丛）。
    const BUSHES: [&str; 30] = [
        "111000000000000000022200000000",
        "100000000000000000000000000000",
        "100000000000000000000000000000",
        "000000000000000000000000000000",
        "000000033300000000004000000000",
        "000000000000000000004000000000",
        "000000000000500000000000000000",
        "000060000000000000000000000000",
        "000060000000000000000000000007",
        "000060000000008000000000000007",
        "000000000000000000000000000007",
        "000000000000000000000000009000",
        "000000A00000BB0000000000009000",
        "000000000000B00000000000009000",
        "000000000C00000000000000009000",
        "00000000000000000000DD00000000",
        "00000000000000000E000D00000000",
        "0000000000000000EE000000000000",
        "0000000000000000000000000F0000",
        "G000000000000000000000000F0000",
        "G000HH000000000I000000000F0000",
        "G00000000000000II00000000F0000",
        "0000000000000000000000000F0000",
        "000000000000000000000000000000",
        "00000000000000000000000000000J",
        "000000000000000000KKKKK000000J",
        "00000000000LLLL00000000000000J",
        "000000000000000000000000000000",
        "0000000000000000000000000000MM",
        "00000000NNN0000000000000OOO0MM",
    ];

    fn grid_distance(grid: &[&str; 30], empty: u8, x: i64, y: i64) -> f64 {
        let mut best = f64::MAX;
        for (r, row) in grid.iter().enumerate() {
            for (c, cell) in row.bytes().enumerate() {
                if cell != empty {
                    let (x0, y0) = (c as i64 * 32_000, r as i64 * 32_000);
                    let dx = (x0 - x).max(x - (x0 + 32_000)).max(0) as f64;
                    let dy = (y0 - y).max(y - (y0 + 32_000)).max(0) as f64;
                    best = best.min(dx.hypot(dy));
                }
            }
        }
        best
    }

    #[test]
    fn camps_stand_out_of_the_bushes_and_apart() {
        for (ty, (x, y)) in CAMPS {
            // 红方是 x、y 互换，草丛也是这样对称的，两边都查
            for (px, py) in [(x, y), (y, x)] {
                let d = grid_distance(&BUSHES, b'0', px, py);
                assert!(d >= 24_000.0, "{ty} at ({px}, {py}): bush {d:.0}");
            }
        }
        let at = |ty: &str| CAMPS.iter().find(|c| c.0 == ty).unwrap().1;
        for (a, b) in [("Stump", "Mushroom"), ("Rhino", "Bee")] {
            let ((ax, ay), (bx, by)) = (at(a), at(b));
            assert!(((ax - bx) as f64).hypot((ay - by) as f64) >= 90_000.0, "{a} - {b}");
        }
    }

    #[test]
    fn walls_are_symmetric_over_the_river() {
        for (r, row) in WALLS.iter().enumerate() {
            for (c, cell) in row.bytes().enumerate() {
                assert_eq!(cell, WALLS[c].as_bytes()[r], "({r}, {c})");
            }
        }
    }

    #[test]
    fn nothing_lands_in_or_against_a_wall() {
        for (ty, (x, y)) in TOWERS.iter().chain(CAMPS.iter()) {
            assert!(wall_distance(*x, *y) >= 32_000.0, "{ty} at ({x}, {y}): {:.0}", wall_distance(*x, *y));
        }
    }

    #[test]
    fn mid_towers_stay_on_the_mid_lane() {
        for (ty, (x, y)) in TOWERS {
            if ty.starts_with("Mid") {
                assert_eq!(x + y, 960_000, "{ty}");
            }
        }
    }
}
