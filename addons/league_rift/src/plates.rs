//! 小地图上塔下面的镀层格子（0.2.0，用户 2026-12-13：「还可以加上高地塔和水晶 还有塔皮镀层」）。
//!
//! 镀层是 Turret Plating 模组（创意工坊 3807021567，mod id `Turret Plating`）的玩法：塔的血掉过它配置里的一道线就掉一层。
//! 本包只画，不碰玩法：
//! - Turret Plating 没开（游戏目录 config/game/mods.json 的 enabled_mods 和它们的依赖里没有它）就不画格子，塔照常画；
//! - 开着就读它文件夹里的 tfm2_turret_plating.json：总开关 `enabled`，每种塔（外塔 outer、内塔 inner、水晶塔 nexus）的
//!   `plating_enabled` 和每层的 `threshold_percent`。还剩几层 = 这座塔到现在为止最低的血还高于几道线（掉了的层不会回来）。
//! - 塔的血：屏幕上放的那一场（看比赛、观战、回放的模拟）每 tick 看一遍，最低血变了就记一行；画的时候按屏幕时钟
//!   （game_places::clock，读界面上的比赛时间）取那一刻的——游戏放比赛时模拟跑在画面前面，直接用模拟现在的血会早掉。
//! - 同一场读档后换了种子重新模拟：从开局 [`FRESH_RUN`] tick 以内跑起来的新种子才算新的一遍，记录重来；旧的那一遍
//!   还在往后跑的不算（league_dragons 的 feed::this_run 的规矩）。

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use mod_api_stable::*;
use save_sync::json::{self, Value};

use super::TOWERS;

/// 一边 8 座塔（[`TOWERS`] 的次序），蓝方 0..8、红方 8..16。
pub const SLOTS: usize = 16;
/// 血的千分比：满血。
pub const FULL: u16 = 1000;
/// 塔认哪一座：离 [`TOWERS`]（红方 x、y 互换）最近、在这么远以内的。
pub const NEAR: f64 = 18_000.0;
/// 换了种子的那一遍要从开局这么多 tick 以内跑起来，才算新开的一遍。
pub const FRESH_RUN: usize = 600;
/// 一场最多记这么多行（塔挨打时每下都可能变一行；三十分钟的一场一般几千行）。
const MOST_ROWS: usize = 50_000;
/// 记几场（屏幕上换过的场次）。
const MOST_RUNS: usize = 4;
/// 一种塔最多认几层（图上的格子最多画这么多）。
pub const MOST_PLATES: usize = 5;
pub const MOD_ID: &str = "Turret Plating";
pub const CONFIG_FILE: &str = "tfm2_turret_plating.json";
/// 外塔、内塔、水晶塔（Turret Plating 配置里 tower_types 的键）。
pub const CLASSES: [&str; 3] = ["outer", "inner", "nexus"];

/// 塔在哪一格：(队伍, 位置) -> 0..16。
pub fn slot_at(team: usize, x: f64, y: f64) -> Option<usize> {
    if team > 1 {
        return None;
    }
    let mut best: Option<(usize, f64)> = None;
    for (i, (_, (tx, ty))) in TOWERS.iter().enumerate() {
        let (px, py) = if team == 0 { (*tx, *ty) } else { (*ty, *tx) };
        let d = (px as f64 - x).hypot(py as f64 - y);
        if d <= NEAR && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((team * 8 + i, d));
        }
    }
    best.map(|b| b.0)
}

/// 这一格的塔在 Turret Plating 里算哪一种（[`CLASSES`] 的下标）。
pub fn class_of(slot: usize) -> usize {
    match TOWERS[slot % 8].0 {
        "Top" | "Mid" | "Bottom" => 0,
        "Top2" | "Mid2" | "Bottom2" => 1,
        _ => 2,
    }
}

pub fn slot_name(slot: usize) -> String {
    format!("{} {}", if slot < 8 { "blue" } else { "red" }, TOWERS[slot % 8].0)
}

/// 最低血 `low`（千分比）时还剩几层：`lines` 是每层的线（百分比）。
pub fn plates_left(lines: &[u32], low: u16) -> usize {
    lines.iter().filter(|&&t| u32::from(low) > t * 10).count()
}

// ===================== Turret Plating 的配置 =====================

/// 每种塔的线（空 = 这种塔没有镀层）；`on` 为假时什么都不画。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plating {
    pub on: bool,
    pub lines: [Vec<u32>; 3],
    /// 日志里写的一句：从哪读的、读到了什么，或者为什么不画。
    pub note: String,
}

impl Plating {
    fn off(note: String) -> Plating {
        Plating { on: false, lines: Default::default(), note }
    }

    /// 这一格的塔：(还剩几层, 一共几层)；没有镀层：None。
    pub fn of(&self, slot: usize, low: u16) -> Option<(usize, usize)> {
        let lines = &self.lines[class_of(slot)];
        (self.on && !lines.is_empty()).then(|| (plates_left(lines, low), lines.len()))
    }
}

/// tfm2_turret_plating.json 的原文 -> 每种塔的线。
pub fn parse_config(text: &str) -> Result<Plating, String> {
    let v = json::parse(text.trim_start_matches('\u{feff}'))?;
    if v.get("enabled").is_some_and(|e| !e.truthy()) {
        return Ok(Plating::off("Turret Plating's own switch \"enabled\" is false".into()));
    }
    let types = v.get("tower_types").ok_or("no \"tower_types\"")?;
    let mut out = Plating { on: true, ..Default::default() };
    let mut said = Vec::new();
    for (k, class) in CLASSES.iter().enumerate() {
        let Some(t) = types.get(class) else {
            said.push(format!("{class} -"));
            continue;
        };
        if !t.get("plating_enabled").is_some_and(Value::truthy) {
            said.push(format!("{class} off"));
            continue;
        }
        let mut lines = Vec::new();
        if let Some(Value::Arr(layers)) = t.get("layers") {
            for l in layers {
                match l.get("threshold_percent").and_then(Value::as_int) {
                    Some(p) if (0..100).contains(&p) => lines.push(p as u32),
                    other => return Err(format!("{class}: a layer's threshold_percent is {other:?}")),
                }
            }
        }
        if lines.len() > MOST_PLATES {
            said.push(format!("{class} {} layers (more than {MOST_PLATES}: not drawn)", lines.len()));
            continue;
        }
        said.push(format!("{class} {}", lines.iter().map(u32::to_string).collect::<Vec<_>>().join("/")));
        out.lines[k] = lines;
    }
    out.on = out.lines.iter().any(|l| !l.is_empty());
    out.note = said.join(", ");
    Ok(out)
}

/// 游戏目录（EXE 所在的文件夹）。
fn game_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// 现在 Turret Plating 开没开、它的线是什么（每进一场新的读一次）。
pub fn read_plating() -> Plating {
    let Some(game) = game_dir() else { return Plating::off("the game's folder is unknown".into()) };
    let ws = save_sync::sync::workshop_of(&game);
    let mods = match save_sync::mods::Mods::discover(&game, ws.as_deref()) {
        Ok(m) => m,
        Err(e) => return Plating::off(format!("the game's mod list cannot be read ({e})")),
    };
    if !mods.is_loaded(MOD_ID) {
        return Plating::off(format!("{MOD_ID} is not enabled (config/game/mods.json)"));
    }
    let Some(info) = mods.by_id.get(MOD_ID) else { return Plating::off(format!("{MOD_ID}: its folder is unknown")) };
    let path = info.dir.join(CONFIG_FILE);
    let text = match std::fs::read(&path) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) => return Plating::off(format!("{} cannot be read ({e})", path.display())),
    };
    match parse_config(&text) {
        Ok(mut p) => {
            p.note = format!("{MOD_ID} {} at {}: {}", info.version, path.display(), p.note);
            p
        }
        Err(e) => Plating::off(format!("{} cannot be understood ({e})", path.display())),
    }
}

// ===================== 屏幕上那一场的塔血 =====================

struct Run {
    m: u64,
    s: u64,
    seed: u64,
    /// 记到第几 tick 了（同一个种子快跑的第二遍不重复记）。
    last: Option<usize>,
    /// 每座塔到现在为止最低的血（千分比）。
    low: [u16; SLOTS],
    /// (tick, 那一刻的 low)：变了才记。
    rows: Vec<(usize, [u16; SLOTS])>,
}

static RUNS: Mutex<Vec<Run>> = Mutex::new(Vec::new());
/// 屏幕上放的是哪一场（最近一个跑着的屏幕模拟）。
static SCREEN: Mutex<Option<(u64, u64)>> = Mutex::new(None);

/// 屏幕放的那些模拟（自己的比赛、观战、回放）。
fn screen_of(o: &SimOriginV1) -> Option<(u64, u64)> {
    matches!(SimOriginKindV1::from_code(o.kind),
             Some(SimOriginKindV1::ClientMatchView | SimOriginKindV1::ClientSpectate | SimOriginKindV1::ClientReplay))
        .then_some((o.match_id, o.set_index))
}

/// 一座塔这一刻：(格子, 血的千分比)。
pub type Seen = (usize, u16);

/// 比赛钩子每 tick 调：屏幕上那一场的塔血记下来。
pub fn on_tick(sim: &StableSim<'_>) {
    let Some(o) = sim.sim_origin() else { return };
    let Some((m, s)) = screen_of(&o) else { return };
    let mut seen = Vec::with_capacity(SLOTS);
    for i in 0..sim.tower_count() {
        let Some(e) = sim.get_entity(sim.tower_id_at(i)) else { continue };
        let (cur, max) = e.hp();
        let (x, y) = e.pos();
        if max == 0 {
            continue;
        }
        if let Some(slot) = slot_at(e.team(), x as f64, y as f64) {
            let alive = e.is_alive();
            let per_mille = if alive { (cur.min(max) as u64 * 1000 / max as u64) as u16 } else { 0 };
            seen.push((slot, per_mille));
        }
    }
    note(m, s, sim.seed(), sim.tick(), &seen);
}

/// 记一 tick（测试也走这里）。-> 这一 tick 记进去了没有。
pub fn note(m: u64, s: u64, seed: u64, tick: usize, seen: &[Seen]) -> bool {
    let Ok(mut runs) = RUNS.lock() else { return false };
    let at = match runs.iter().position(|r| (r.m, r.s) == (m, s)) {
        None => {
            if runs.len() >= MOST_RUNS {
                runs.remove(0);
            }
            runs.push(Run { m, s, seed, last: None, low: [FULL; SLOTS], rows: Vec::new() });
            runs.len() - 1
        }
        Some(i) if runs[i].seed == seed => i,
        Some(i) if tick <= FRESH_RUN => {
            runs[i] = Run { m, s, seed, last: None, low: [FULL; SLOTS], rows: Vec::new() };
            i
        }
        Some(_) => return false,
    };
    let r = &mut runs[at];
    if r.last.is_some_and(|l| tick <= l) {
        return false;
    }
    r.last = Some(tick);
    let mut changed = false;
    for &(slot, v) in seen {
        if slot < SLOTS && v < r.low[slot] {
            r.low[slot] = v;
            changed = true;
        }
    }
    if changed && r.rows.len() < MOST_ROWS {
        let low = r.low;
        r.rows.push((tick, low));
    }
    drop(runs);
    if let Ok(mut sc) = SCREEN.lock() {
        *sc = Some((m, s));
    }
    true
}

/// 屏幕上那一场在 tick `t` 时每座塔最低的血（还没记到的是满血）；屏幕上还没放过比赛：None。
pub fn low_at(t: usize) -> Option<((u64, u64), [u16; SLOTS])> {
    let screen = SCREEN.lock().ok().and_then(|s| *s)?;
    let runs = RUNS.lock().ok()?;
    let r = runs.iter().find(|r| (r.m, r.s) == screen)?;
    let i = r.rows.partition_point(|row| row.0 <= t);
    Some((screen, if i == 0 { [FULL; SLOTS] } else { r.rows[i - 1].1 }))
}

#[cfg(test)]
pub(crate) fn clear() {
    RUNS.lock().unwrap().clear();
    *SCREEN.lock().unwrap() = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 用户装的 Turret Plating（创意工坊 0.4.34-game080.1）的配置，原样。
    const USERS: &str = r#"{
  "version": 9,
  "enabled": true,
  "tower_types": {
    "outer": {"plating_enabled": true, "range_world_units": 80000, "layers": [
        {"threshold_percent": 80, "gold_total": 125, "experience_each": 0},
        {"threshold_percent": 60, "gold_total": 125, "experience_each": 0},
        {"threshold_percent": 40, "gold_total": 125, "experience_each": 0},
        {"threshold_percent": 20, "gold_total": 125, "experience_each": 0}],
      "buff_rules": [], "experience_enabled": false},
    "inner": {"plating_enabled": true, "range_world_units": 80000, "layers": [
        {"threshold_percent": 80, "gold_total": 125, "experience_each": 0},
        {"threshold_percent": 60, "gold_total": 125, "experience_each": 0},
        {"threshold_percent": 40, "gold_total": 125, "experience_each": 0},
        {"threshold_percent": 20, "gold_total": 125, "experience_each": 0}],
      "buff_rules": [], "experience_enabled": false},
    "nexus": {"plating_enabled": false, "range_world_units": 80000, "layers": [
        {"threshold_percent": 80, "gold_total": 125, "experience_each": 0}],
      "buff_rules": [], "experience_enabled": false}
  },
  "strategic_points": {"enabled": false, "provider": "", "options": {}},
  "ui": {"show_plating_separators": true, "bar_width": 28.0},
  "bounty": {"enabled": true, "maximum_bonus": 700},
  "first_turret": {"enabled": true, "gold_total": 300}
}"#;

    #[test]
    fn the_users_config_gives_four_plates_on_outer_and_inner_towers() {
        let p = parse_config(USERS).unwrap();
        assert!(p.on);
        assert_eq!(p.lines[0], vec![80, 60, 40, 20]);
        assert_eq!(p.lines[1], vec![80, 60, 40, 20]);
        assert!(p.lines[2].is_empty());
        assert_eq!(p.note, "outer 80/60/40/20, inner 80/60/40/20, nexus off");
        let top = TOWERS.iter().position(|t| t.0 == "Top").unwrap();
        let twin = TOWERS.iter().position(|t| t.0 == "TwinA").unwrap();
        assert_eq!(p.of(top, FULL), Some((4, 4)));
        assert_eq!(p.of(8 + top, 790), Some((3, 4)));
        assert_eq!(p.of(twin, FULL), None);
    }

    #[test]
    fn a_plate_falls_when_the_health_drops_to_its_line() {
        let lines = [80, 60, 40, 20];
        assert_eq!(plates_left(&lines, 1000), 4);
        assert_eq!(plates_left(&lines, 801), 4);
        assert_eq!(plates_left(&lines, 800), 3);
        assert_eq!(plates_left(&lines, 201), 1);
        assert_eq!(plates_left(&lines, 200), 0);
        assert_eq!(plates_left(&lines, 0), 0);
    }

    #[test]
    fn switched_off_or_unreadable_configs_draw_no_plates() {
        let off = parse_config(&USERS.replacen("\"enabled\": true", "\"enabled\": false", 1)).unwrap();
        assert!(!off.on && off.of(0, FULL).is_none(), "{off:?}");
        let none = parse_config(&USERS.replace("\"plating_enabled\": true", "\"plating_enabled\": false")).unwrap();
        assert!(!none.on, "{none:?}");
        assert!(parse_config("{\"enabled\": true}").is_err());
        assert!(parse_config("not json").is_err());
    }

    #[test]
    fn every_tower_is_found_at_its_place_on_both_sides() {
        for (i, (_, (x, y))) in TOWERS.iter().enumerate() {
            assert_eq!(slot_at(0, *x as f64, *y as f64), Some(i));
            assert_eq!(slot_at(1, *y as f64, *x as f64), Some(8 + i));
            assert_eq!(slot_at(0, *x as f64 + 9_000.0, *y as f64 - 9_000.0), Some(i));
        }
        assert_eq!(slot_at(0, 480_000.0, 480_000.0), None);
        assert_eq!(slot_at(2, 48_000.0, 286_000.0), None);
    }

    #[test]
    fn the_screen_gets_the_lowest_health_up_to_its_tick() {
        clear();
        assert!(note(5, 1, 77, 10, &[(0, 1000), (8, 1000)]));
        assert!(note(5, 1, 77, 20, &[(0, 790), (8, 1000)]));
        assert!(note(5, 1, 77, 30, &[(0, 820), (8, 400)])); // 塔回了血：掉了的层不回来
        assert_eq!(low_at(5).unwrap().1[0], FULL);
        assert_eq!(low_at(25).unwrap().1[0], 790);
        let (screen, at_40) = low_at(40).unwrap();
        assert_eq!(screen, (5, 1));
        assert_eq!((at_40[0], at_40[8]), (790, 400));
        // 同一个种子快跑的第二遍：不重复记
        assert!(!note(5, 1, 77, 15, &[(0, 100)]));
        assert_eq!(low_at(40).unwrap().1[0], 790);
        // 旧种子跑到后面：不算；新种子从开局跑起来：重来
        assert!(!note(5, 1, 99, 4000, &[(0, 100)]));
        assert!(note(5, 1, 99, 3, &[(0, 1000)]));
        assert_eq!(low_at(40).unwrap().1[0], FULL);
        clear();
    }
}
