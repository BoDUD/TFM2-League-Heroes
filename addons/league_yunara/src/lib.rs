//! 芸阿娜附加包（用户 2026-10-17：「方案可以，全按推荐做（下路 ADC，基础暴击 10%，做附加包，R 形态换待机/跑步，PPU 1.5）」）。主包保持纯
//! 数据；`mod.override_info` 把主包的芸阿娜换成 `override/` 里的副本（`make_override.py` 用 tools/kit/build_yunara.py 的 `native=1`
//! 生成：被动 `league_yunara:faith`），本包补数据做不到的事：
//!
//! - **夜影翻往哪冲**（超凡形态里的 E）：每 tick 判断，挂 `re_f` / `re_b` 标记给数据；数据播翻身动作时挂 `re_go`，本包看到就逐 tick
//!   把她挪过去（`re_v` x `re_t`）。最近的敌方英雄残血（35% 以下）又在攻击距离 80% 以外，就往前冲把它拉进射程；它贴身（`e_close` 内）
//!   或她自己残血（40% 以下）就往后冲、背离它。身边没有敌方英雄时两个标记都不挂，数据照主包：贴身往后冲，不然加速。
//! - **明踪步朝英雄跑时更快**：主包副本里明踪步只给 `e_ms`%；她身上有明踪步的加速、而且实际在朝最近的敌方英雄移动（3 tick 里走了 300 以上，
//!   方向和指向它的方向夹角小于 45°）时，本包挂 `e_toward`（移速再加 `e_ms2 - e_ms`%），连着 `TOWARD_GRACE` tick 在走、却不是朝它
//!   走才摘掉（`toward_grace`；站着的 tick——普攻前摇、两下普攻之间站着等、被定住——不算，0.1.3），明踪步的加速没了立刻摘
//!   （英雄联盟的 1.5 倍）。
//! - **定圣诀按真实血量开**：主包只看人数（附近 2 个以上敌方英雄）和控制；本包另外在大招射程内有敌方英雄残血（40% 以下），或她自己残血
//!   （50% 以下）而且有敌方英雄在攻击距离内时挂 `r_ok`，数据看到就开。
//! - **超凡形态整身换待机 / 跑步**（view.rs）：大招期间（身上有 `league_yunara_r_on`）站着、跑着都画成带金边和光环的 `r_idle` / `r_run`。
//!
//! 0.1.2（2026-11-08 日志审查：`TOWARD` 隔 1-20 tick 就一开一关，B 组 20 场数到 #550——她一 tick 没朝英雄跑（普攻前摇就够）
//! 加成就摘）：开着时没朝它跑先数着，连着 `TOWARD_GRACE` tick 才摘，这期间照样续 `e_toward`；`TOWARD off` 行写出为什么摘。
//! 0.1.3（2026-11-08 夜里的日志：还是每场预演开关 ~33 次，开着的中位数 8 tick，45 次关里 37 次是「6 tick not running」——她的普攻
//! 动作 24 tick，6 tick 的宽限在一次前摇里就数完了）：站着的 tick 不数，只数「在走、却不是朝它走」的 tick（移速加成只在走的时候
//! 有用，站着时开着关着都一样）；她往别处走 `TOWARD_GRACE` tick 照旧摘。
//! 两张 5v5 地图（2026-11-10）：夜影翻的每一步夹在这一场的地图里（`game_places::terrain::map_of_sim`：游戏自己的 960000 见方，
//! Rin 的召唤师峡谷 1614545 见方；以前一律按 960000，峡谷上过了 960000 就被夹回半张图的边）。峡谷上每一步还要落在能站的
//! 地方（`game_places::terrain::stand_ok`：峡谷的墙往外长一格，和作者的寻路一致）：下一步站不住就冲到这里为止，停在上一个
//! 能站的地方，从不挪进墙里（用户 2026-11-10：「有的地方会走路卡住」）。没有墙体文件时只有地图边。
//!
//! 只有单元测试（经典 SDK 跑不了原生代码），要在游戏里看日志：
//! `%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_yunara.log`，每次启动游戏重写，上一次的留在 .prev.log：
//! `DASH`（往哪冲、为什么）、`DASH DONE`（实际挪了多远）、`TOWARD`（明踪步加成开关）、`RISE`（大招开了，是本包的 r_ok 还是主包的条件）、
//! `FORM`（显示里换形态），都限了条数。

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use game_places::terrain::{map_of_sim, rift_status, stand_ok, Map};
use mod_api_stable::*;

pub mod view;

const ID: &str = "league_yunara";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_yunara") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
/// 数据和本包之间的标记（主包数据的施法者 buff 名）。
pub const RE_F: &str = "league_yunara_re_f";
pub const RE_B: &str = "league_yunara_re_b";
pub const RE_GO: &str = "league_yunara_re_go";
pub const E_MS: &str = "league_yunara_e_ms";
pub const E_TOWARD: &str = "league_yunara_e_toward";
pub const R_OK: &str = "league_yunara_r_ok";
pub const R_ON: &str = "league_yunara_r_on";
/// 游戏自己的 5v5 地图边长（坐标 0..MAP）；峡谷的看 `Map::extent`。
const MAP: f64 = 960_000.0;
/// 明踪步朝英雄跑的加成：连着这么多 tick 在走、却不是朝它走才摘（2026-11-08 的日志里普攻前摇站一下就摘，1-20 tick 一开一关；
/// 0.1.3 起站着的 tick 不数）。
pub const TOWARD_GRACE: usize = 6;
/// 这几 tick 走了这么远以上算「在走」（`moving_toward` 的 `min_step`）。
pub const STEP_MIN: f64 = 300.0;

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_YUNARA_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_yunara.log");
        }
    }
    PathBuf::from("league_yunara.log")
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
const LOG_EVERY: usize = 50;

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

fn who(sim: &StableSim<'_>, id: usize) -> String {
    sim.get_entity(id).and_then(|e| e.name()).map_or_else(|| format!("#{id}"), |n| format!("{n}#{id}"))
}

/// 这次启动已经在日志里说过峡谷了。
static RIFT_TOLD: AtomicBool = AtomicBool::new(false);

/// 这一场的地图；第一次碰到峡谷（一次启动）时日志写一行。
fn map_here(sim: &StableSim<'_>) -> Map {
    let map = map_of_sim(sim);
    if map == Map::Rift && !RIFT_TOLD.swap(true, Ordering::Relaxed) {
        wlog(format!("== Rift: Untouchable Shadow's steps are kept on the Rift's {:.0} square (not the game's own {MAP:.0}) \
                      and stop at the last spot off the Rift's walls (stand_ok); {} ==", map.extent(), rift_status()));
    }
    map
}

// ===================== 参数 =====================

/// 主包参数表 P 里本包用到的数字（`passive.params`，make_override.py 从 P 写进副本）。
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    pub atk_range: usize,
    pub e_close: usize,
    pub re_v: usize,
    pub re_t: usize,
    pub r_range: usize,
    pub e_ms: usize,
    pub e_ms2: usize,
}

impl Default for Params {
    fn default() -> Self {
        Self { atk_range: 57500, e_close: 35000, re_v: 2600, re_t: 14, r_range: 70000, e_ms: 40, e_ms2: 60 }
    }
}

pub fn parse_params(json: &str) -> Params {
    let mut p = Params::default();
    let body = json.trim().trim_start_matches('{').trim_end_matches('}');
    for pair in body.split(',') {
        let Some((k, v)) = pair.split_once(':') else { continue };
        let k = k.trim().trim_matches('"');
        let Ok(v) = v.trim().parse::<usize>() else { continue };
        match k {
            "atk_range" => p.atk_range = v,
            "e_close" => p.e_close = v,
            "re_v" => p.re_v = v,
            "re_t" => p.re_t = v,
            "r_range" => p.r_range = v,
            "e_ms" => p.e_ms = v,
            "e_ms2" => p.e_ms2 = v,
            _ => {}
        }
    }
    p
}

static SHARED: LazyLock<Mutex<Params>> = LazyLock::new(|| Mutex::new(Params::default()));

fn shared() -> Params {
    SHARED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

// ===================== 计算（单元测试用） =====================

pub type Pt = (f64, f64);

pub fn dist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// 夹在 `map` 上（坐标 0..边长-1）。
pub fn clamp(map: Map, p: Pt) -> Pt {
    let e = map.extent();
    (p.0.clamp(0.0, e - 1.0), p.1.clamp(0.0, e - 1.0))
}

/// 一个看得见的敌方英雄：id、位置、生命百分比。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foe {
    pub id: usize,
    pub at: Pt,
    pub hp_pct: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dash {
    /// 朝 `Foe` 冲。
    Forward(Foe),
    /// 背离 `Foe` 冲。
    Back(Foe),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DashWhy {
    /// 它残血又快出射程：追。
    Chase,
    /// 它贴身：拉开。
    Close,
    /// 她自己残血：退。
    SelfLow,
}

pub fn nearest(me: Pt, foes: &[Foe], within: f64) -> Option<Foe> {
    foes.iter().filter(|f| dist(me, f.at) <= within).min_by(|a, b| dist(me, a.at).total_cmp(&dist(me, b.at))).copied()
}

/// 夜影翻往哪冲（只看攻击距离 1.4 倍内最近的敌方英雄；没有就 None，数据照主包）。
pub fn dash_choice(me: Pt, my_hp_pct: usize, foes: &[Foe], p: &Params) -> Option<(Dash, DashWhy)> {
    let near = nearest(me, foes, p.atk_range as f64 * 1.4)?;
    let d = dist(me, near.at);
    if near.hp_pct < 35 && d > p.atk_range as f64 * 0.8 && my_hp_pct >= 40 {
        return Some((Dash::Forward(near), DashWhy::Chase));
    }
    if d <= p.e_close as f64 {
        return Some((Dash::Back(near), DashWhy::Close));
    }
    if my_hp_pct < 40 {
        return Some((Dash::Back(near), DashWhy::SelfLow));
    }
    None
}

/// 单位方向：往前 = 朝目标，往后 = 背离目标；重合时往后朝画面左边（-x）、往前朝右。
pub fn dash_dir(me: Pt, dash: Dash) -> Pt {
    let (to, sign) = match dash {
        Dash::Forward(f) => (f.at, 1.0),
        Dash::Back(f) => (f.at, -1.0),
    };
    let (dx, dy) = (to.0 - me.0, to.1 - me.1);
    let l = (dx * dx + dy * dy).sqrt();
    if l < 1.0 {
        return (sign, 0.0);
    }
    (sign * dx / l, sign * dy / l)
}

/// 冲的一步：从 `at` 朝 `dir` 走 `step`，夹在 `map` 上；落点站不住（`ok` 说不行：运行时是 `stand_ok`，峡谷的墙往外长一格；
/// 游戏自己的地图上总是行）就不走（None：冲到这里为止，她停在上一个能站的地方）。
pub fn dash_step(map: Map, at: Pt, dir: Pt, step: f64, ok: impl Fn(Pt) -> bool) -> Option<Pt> {
    let next = clamp(map, (at.0 + dir.0 * step, at.1 + dir.1 * step));
    ok(next).then_some(next)
}

/// 「在走」：从 `before` 到 `now` 走了 `min_step` 以上（往哪都算）。
pub fn moving(before: Pt, now: Pt, min_step: f64) -> bool {
    dist(before, now) >= min_step
}

/// 「朝它跑」：从 `before` 到 `now` 走了 `min_step` 以上，方向和指向 `foe` 的方向夹角小于 45°。
pub fn moving_toward(before: Pt, now: Pt, foe: Pt, min_step: f64) -> bool {
    let (mx, my) = (now.0 - before.0, now.1 - before.1);
    let ml = (mx * mx + my * my).sqrt();
    let (fx, fy) = (foe.0 - now.0, foe.1 - now.1);
    let fl = (fx * fx + fy * fy).sqrt();
    if ml < min_step || fl < 1.0 {
        return false;
    }
    (mx * fx + my * fy) / (ml * fl) > std::f64::consts::FRAC_1_SQRT_2
}

/// 明踪步的加成开不开：`was` 现在开着没有，`quick` 她身上有明踪步的加速，`running` 这一 tick 在朝最近的敌方英雄跑
/// （`moving_toward`），`walking` 这一 tick 在走（`moving`，往哪都算），`away` 开着时已经数了几 tick。朝它跑就开（从 0 数）；
/// 开着时站着（普攻前摇、等下一下普攻、被定住：加成本来就没用）不数，在走却不是朝它走才数，连着 `TOWARD_GRACE` tick 才关；
/// 加速没了立刻关。返回 (开不开, 新的 `away`)。
pub fn toward_grace(was: bool, quick: bool, running: bool, walking: bool, away: usize) -> (bool, usize) {
    if !quick {
        (false, 0)
    } else if running {
        (true, 0)
    } else if was && !walking {
        (true, away)
    } else if was && away + 1 < TOWARD_GRACE {
        (true, away + 1)
    } else {
        (false, 0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RiseWhy {
    /// 大招射程内有残血（40% 以下）的敌方英雄。
    Kill,
    /// 她自己残血（50% 以下）而且有敌方英雄在攻击距离内。
    Desperate,
}

/// 定圣诀的本包条件（主包的人数 / 控制条件之外）。
pub fn rise_arm(me: Pt, my_hp_pct: usize, foes: &[Foe], p: &Params) -> Option<RiseWhy> {
    if foes.iter().any(|f| f.hp_pct < 40 && dist(me, f.at) <= p.r_range as f64) {
        return Some(RiseWhy::Kill);
    }
    if my_hp_pct < 50 && nearest(me, foes, p.atk_range as f64).is_some() {
        return Some(RiseWhy::Desperate);
    }
    None
}

// ===================== 被动：不破之誓 =====================

#[derive(Clone, Copy)]
struct Dashing {
    dir: Pt,
    left: usize,
    /// 起点、游戏拒绝挪人的次数（日志 DASH DONE 用：Kalista 的教训，挪人一定要记实际挪了多远）。
    from: Pt,
    refused: usize,
}

#[derive(Clone, Default)]
struct Faith {
    /// 现在挂着的冲刺方向标记、上次挂的 tick。
    dash_flag: Option<(&'static str, usize)>,
    dashing: Option<Dashing>,
    /// 最近几 tick 的位置（明踪步判断朝哪跑）。
    trail: Vec<(usize, Pt)>,
    toward: bool,
    /// 明踪步的加成开着时连着几 tick 没朝它跑（`toward_grace`）。
    away: usize,
    /// r_ok 上次挂的 tick、为什么。
    rise: Option<(usize, RiseWhy)>,
    /// 上一 tick 她身上有没有 r_on（大招刚开时记一行 RISE）。
    risen: bool,
}

fn ent_has(e: &StableEntity<'_, '_>, name: &str) -> bool {
    (0..e.buff_count()).filter_map(|i| e.buff_at(i)).any(|b| b.name() == name)
}

fn has_buff(sim: &StableSim<'_>, id: usize, name: &str) -> bool {
    sim.get_entity(id).is_some_and(|e| ent_has(&e, name))
}

/// 硬控（击飞、晕眩、定身、嘲讽、恐惧、魅惑、被强制位移）。不是 `cc_count() > 0`：游戏把正在播的施法动作也记成一种控制
/// （`CcKindV1::Animation`），翻身的动作一开始就会把挪人叫停（卡莉丝塔附加包的教训）。
const HARD_CC: [CcKindV1; 7] = [CcKindV1::Airborne, CcKindV1::Stun, CcKindV1::Bind, CcKindV1::Taunt, CcKindV1::Fear,
                                CcKindV1::Charm, CcKindV1::ForceMove];

fn hard_cc(sim: &StableSim<'_>, id: usize) -> bool {
    sim.get_entity(id).is_some_and(|e| {
        (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| HARD_CC.iter().any(|k| k.code() == c.kind)))
    })
}

fn pos_of(sim: &StableSim<'_>, id: usize) -> Option<Pt> {
    sim.get_entity(id).map(|e| (e.pos().0 as f64, e.pos().1 as f64))
}

fn hp_pct(sim: &StableSim<'_>, id: usize) -> usize {
    sim.get_entity(id).map_or(100, |e| {
        let (hp, max) = e.hp();
        if max == 0 { 100 } else { hp * 100 / max }
    })
}

fn foes(sim: &StableSim<'_>, team: usize) -> Vec<Foe> {
    let mut out = Vec::new();
    for i in 0..sim.entity_count() {
        let Some(u) = sim.entity_at(i) else { continue };
        if u.team() == team || !u.is_alive() || !u.is_champion() || !u.is_targetable() || !sim.is_visible(team, u.id()) {
            continue;
        }
        let (hp, max) = u.hp();
        out.push(Foe { id: u.id(), at: (u.pos().0 as f64, u.pos().1 as f64), hp_pct: if max == 0 { 100 } else { hp * 100 / max } });
    }
    out
}

fn set_flag(sim: &mut StableSim<'_>, me: usize, name: &str, ticks: usize) {
    sim.entity_remove_buff(me, name);
    sim.add_buff(me, &BuffV1::timed(name, ticks));
}

impl Faith {
    fn update_dash(&mut self, sim: &mut StableSim<'_>, me: usize, at: Pt, fs: &[Foe], p: &Params) {
        let tick = sim.tick();
        let my_hp = hp_pct(sim, me);
        // the way only matters in the Transcendent State (E is the dash there); off it the flags come down
        let choice = if has_buff(sim, me, R_ON) { dash_choice(at, my_hp, fs, p) } else { None };
        let want = match choice {
            Some((Dash::Forward(_), _)) => Some(RE_F),
            Some((Dash::Back(_), _)) => Some(RE_B),
            None => None,
        };
        let had = self.dash_flag.map(|(n, _)| n);
        if want != had || self.dash_flag.is_some_and(|(_, t)| tick >= t + 3) {
            if let Some(old) = had.filter(|o| Some(*o) != want) {
                sim.entity_remove_buff(me, old);
            }
            self.dash_flag = None;
            if let Some(n) = want {
                set_flag(sim, me, n, 5);
                self.dash_flag = Some((n, tick));
            }
        }
        // the data played the flip: move her
        if has_buff(sim, me, RE_GO) && self.dashing.is_none() {
            sim.entity_remove_buff(me, RE_GO);
            if let Some((dash, why)) = choice {
                self.dashing = Some(Dashing { dir: dash_dir(at, dash), left: p.re_t.max(1), from: at, refused: 0 });
                if let Some(k) = counted("dash") {
                    let (way, f) = match dash {
                        Dash::Forward(f) => ("FORWARD to", f),
                        Dash::Back(f) => ("BACK from", f),
                    };
                    wlog(format!("{} DASH {way} {} ({why:?}, {:.0} away, {}% hp, hers {my_hp}%) #{k}", head(sim, me),
                                 who(sim, f.id), dist(at, f.at), f.hp_pct));
                }
            }
        }
        if let Some(d) = self.dashing.as_mut() {
            let held = hard_cc(sim, me);
            // 峡谷上这一步落在站不住的地方（离墙比峡谷的寻路允许的近）就冲到这里为止：她停在上一个能站的地方，不进墙
            // （游戏自己的地图上 stand_ok 总是 true，照旧冲满 re_t 步）
            let next = if d.left == 0 || held {
                None
            } else {
                let map = map_here(sim);
                dash_step(map, at, d.dir, p.re_v as f64, |q| stand_ok(map, q))
            };
            match next {
                Some(next) => {
                    if !sim.entity_set_pos(me, next.0.round() as u64, next.1.round() as u64) {
                        d.refused += 1;
                    }
                    // 0.1.6：冲的时候挂「正在冲刺」的标记，波比的 W 认得出（用户 2026-11-30：「先做一二层」）
                    push_rules::mark_dashing(sim, me);
                    d.left -= 1;
                }
                None => {
                    if let Some(k) = counted("dash_done") {
                        let why = if held { ", cut by CC" } else if d.left > 0 { ", stopped at the Rift's wall" } else { "" };
                        wlog(format!("{} DASH DONE moved {:.0} of {} ({} steps refused{why}) #{k}", head(sim, me),
                                     dist(d.from, at), p.re_v * p.re_t, d.refused));
                    }
                    self.dashing = None;
                }
            }
        }
    }

    fn update_toward(&mut self, sim: &mut StableSim<'_>, me: usize, at: Pt, fs: &[Foe], p: &Params) {
        let tick = sim.tick();
        self.trail.retain(|(t, _)| tick < t + 4 && *t <= tick);
        self.trail.push((tick, at));
        let before = self.trail.first().map(|(_, b)| *b).unwrap_or(at);
        let quick = has_buff(sim, me, E_MS);
        let near = nearest(at, fs, p.atk_range as f64 * 2.0);
        let running = near.is_some_and(|f| moving_toward(before, at, f.at, STEP_MIN));
        let (on, away) = toward_grace(self.toward, quick, running, moving(before, at, STEP_MIN), self.away);
        self.away = away;
        if on {
            // a few ticks at a time, refreshed while she keeps running at it (and through the grace)
            let mut b = BuffV1::timed(E_TOWARD, 4);
            b.move_speed_mult = p.e_ms2.saturating_sub(p.e_ms) as i32;
            sim.entity_remove_buff(me, E_TOWARD);
            sim.add_buff(me, &b);
        } else if self.toward {
            sim.entity_remove_buff(me, E_TOWARD);
        }
        if on != self.toward {
            if let Some(k) = counted("toward") {
                let f = near.map_or("-".into(), |f| who(sim, f.id));
                let why = if on {
                    String::new()
                } else if quick {
                    format!(" - {TOWARD_GRACE} ticks walking, not at a champion")
                } else {
                    " - Kanmei's Steps' haste ended".to_string()
                };
                wlog(format!("{} TOWARD {} ({f}){why} #{k}", head(sim, me), if on { "on: +speed" } else { "off" }));
            }
            self.toward = on;
        }
    }

    fn update_rise(&mut self, sim: &mut StableSim<'_>, me: usize, at: Pt, fs: &[Foe], p: &Params) {
        let tick = sim.tick();
        let why = rise_arm(at, hp_pct(sim, me), fs, p);
        match why {
            Some(w) if self.rise.is_none_or(|(t, _)| tick >= t + 3) => {
                set_flag(sim, me, R_OK, 6);
                self.rise = Some((tick, w));
            }
            None if self.rise.is_some() => {
                sim.entity_remove_buff(me, R_OK);
                self.rise = None;
            }
            _ => {}
        }
        let risen = has_buff(sim, me, R_ON);
        if risen && !self.risen {
            if let Some(k) = counted("rise") {
                let by = match self.rise {
                    Some((t, w)) if tick <= t + 6 => format!("the add-on's r_ok ({w:?})"),
                    _ => "the main pack's gate (2+ champions or one in CC)".into(),
                };
                wlog(format!("{} RISE Transcend One's Self by {by}, {} enemy champions seen #{k}", head(sim, me), fs.len()));
            }
        }
        self.risen = risen;
    }
}

impl StablePassive for Faith {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        let p = parse_params(params_json);
        let mut s = SHARED.lock().unwrap_or_else(|e| e.into_inner());
        if *s != p {
            wlog(format!("params {params_json} -> {p:?}"));
            *s = p;
        }
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, _player: usize, entity: usize) {
        *self = Faith::default();
        if let Some(k) = counted("spawn") {
            wlog(format!("{} SPAWN {} (the add-on's Yunara) #{k}", head(sim, entity), who(sim, entity)));
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _player: usize, me: usize) {
        if !sim.get_entity(me).is_some_and(|e| e.is_alive()) {
            return;
        }
        let Some(at) = pos_of(sim, me) else { return };
        let team = sim.get_entity(me).map_or(0, |e| e.team());
        let fs = foes(sim, team);
        let p = shared();
        self.update_dash(sim, me, at, &fs, &p);
        self.update_toward(sim, me, at, &fs, &p);
        self.update_rise(sim, me, at, &fs, &p);
    }
}

// ===================== 注册 =====================

pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (Yunara: Untouchable Shadow's way, Kanmei's Steps toward a champion, Transcend One's Self by real health, the Transcendent body) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_passive(format!("{ID}:faith"), Faith::default());
    view::install_once();
    host.log(LogLevel::Info, "league_yunara loaded (dash way, E toward a champion, R by real health, Transcendent body).");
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
mod tests {
    use super::*;
    use game_places::terrain::Walls;

    fn foe(id: usize, at: Pt, hp_pct: usize) -> Foe {
        Foe { id, at, hp_pct }
    }

    #[test]
    fn params_from_the_main_pack() {
        assert_eq!(parse_params("{}"), Params::default());
        let p = parse_params(r#"{"re_v":3000,"junk":3,"e_ms2":70}"#);
        assert_eq!((p.re_v, p.e_ms2, p.re_t), (3000, 70, 14));
    }

    #[test]
    fn the_dash_stays_on_the_map_it_is_played_on() {
        // the game's own map: its edge at 960000, as before
        assert_eq!(clamp(Map::Native, (962_600.0, -5.0)), (MAP - 1.0, 0.0));
        // the Rift: past 960000 is its ground, its own edge at 1614545
        assert_eq!(clamp(Map::Rift, (962_600.0, 1_500_000.0)), (962_600.0, 1_500_000.0));
        assert_eq!(clamp(Map::Rift, (2_000_000.0, -5.0)), (Map::Rift.extent() - 1.0, 0.0));
    }

    /// 2026-11-10 (the user on the Rift: 「有的地方会走路卡住」): the dash moved her step by step into the Rift's walls and
    /// she stood stuck there. A piece of the Rift as `stand_ok` sees it with the walls file (`!is_wall` on `rift_ground`):
    /// cells of 60000/11, 40 x 40 from (1100000, 1100000), columns 20 and 21 wall, grown by one cell (`padded`): no hero
    /// stands at x 1203636..1225455.
    #[test]
    fn on_the_rift_the_dash_stops_at_its_walls() {
        let p = Params::default();
        let e = Map::Rift.extent();
        let row = format!("{}##{}", ".".repeat(20), ".".repeat(18));
        let g = Walls::from_rows(&vec![row.as_str(); 40], 60_000.0 / 11.0, (1_100_000.0, 1_100_000.0), (e, e)).padded();
        let ok = |q: Pt| !g.is_wall(q.0, q.1);
        let dash = |map: Map, from: Pt, dir: Pt, ok: &dyn Fn(Pt) -> bool| {
            let (mut at, mut steps) = (from, 0);
            while steps < p.re_t {
                let Some(next) = dash_step(map, at, dir, p.re_v as f64, ok) else { break };
                (at, steps) = (next, steps + 1);
            }
            (at, steps)
        };
        let y = 1_200_000.0;
        assert!(ok((1_150_000.0, y)) && !ok((1_205_600.0, y)), "past 960000 is ground; the wall's cell is not");
        // dashing at the wall: 5 of 14 steps, on her last good spot (the 6th, 1205600, is in the grown wall)
        assert_eq!(dash(Map::Rift, (1_190_000.0, y), (1.0, 0.0), &ok), ((1_203_000.0, y), 5));
        // away from it: the whole dash
        assert_eq!(dash(Map::Rift, (1_190_000.0, y), (-1.0, 0.0), &ok), ((1_153_600.0, y), p.re_t));
        // the game's own map: stand_ok never stops her - every step as before
        let native = |q: Pt| stand_ok(Map::Native, q);
        assert_eq!(dash(Map::Native, (500_000.0, 500_000.0), (1.0, 0.0), &native), ((536_400.0, 500_000.0), p.re_t));
        assert_eq!(dash_step(Map::Native, (958_000.0, 5.0), (1.0, 0.0), 2_600.0, native),
                   Some(clamp(Map::Native, (960_600.0, 5.0))));
    }

    #[test]
    fn the_copy_carries_the_params_and_the_flags() {
        let copy = include_str!("../override/league_yunara.data_champion");
        let at = copy.find("\"passive_ref\": \"league_yunara:faith\"").expect("no league_yunara:faith passive in the copy");
        let params = &copy[at..];
        let d = Params::default();
        for (k, v) in [("atk_range", d.atk_range), ("e_close", d.e_close), ("re_v", d.re_v), ("re_t", d.re_t),
                       ("r_range", d.r_range), ("e_ms", d.e_ms), ("e_ms2", d.e_ms2)] {
            assert!(params.contains(&format!("\"{k}\": {v}")), "{k} is not {v} in the copy's passive params");
        }
        for name in [RE_F, RE_B, RE_GO, E_MS, R_OK, R_ON] {
            assert!(copy.contains(&format!("\"{name}\"")), "{name} is not in the copy");
        }
        // the add-on's dash flags first; the main pack's MoveBack stays only for no enemy champion near (neither flag)
        let f = copy.find(RE_F).expect("the copy has no re_f switch");
        let back = copy.find("\"MoveBack\"").expect("the copy has no fallback dash");
        assert!(f < back, "the copy's MoveBack comes before the add-on's dash flags");
    }

    #[test]
    fn dash_back_when_close_or_low_forward_after_a_low_one() {
        let p = Params::default();
        let me = (0.0, 0.0);
        let close = foe(1, (20_000.0, 0.0), 100);
        assert_eq!(dash_choice(me, 100, &[close], &p), Some((Dash::Back(close), DashWhy::Close)));
        assert_eq!(dash_dir(me, Dash::Back(close)), (-1.0, 0.0));
        // a low one slipping out of range: chase it (not when she is low herself)
        let low = foe(2, (0.0, 60_000.0), 20);
        assert_eq!(dash_choice(me, 100, &[low], &p), Some((Dash::Forward(low), DashWhy::Chase)));
        assert_eq!(dash_dir(me, Dash::Forward(low)), (0.0, 1.0));
        assert_eq!(dash_choice(me, 30, &[low], &p), Some((Dash::Back(low), DashWhy::SelfLow)));
        // a healthy one at a comfortable range: no flag (the main pack's rule)
        assert_eq!(dash_choice(me, 100, &[foe(3, (50_000.0, 0.0), 90)], &p), None);
        // nobody near
        assert_eq!(dash_choice(me, 10, &[foe(4, (300_000.0, 0.0), 10)], &p), None);
    }

    #[test]
    fn toward_means_running_at_it() {
        let foe_at = (100_000.0, 0.0);
        assert!(moving_toward((0.0, 0.0), (1_000.0, 0.0), foe_at, 300.0));
        assert!(moving_toward((0.0, 0.0), (1_000.0, 800.0), foe_at, 300.0)); // 39 degrees off
        assert!(!moving_toward((0.0, 0.0), (1_000.0, 1_200.0), foe_at, 300.0)); // 50 degrees off
        assert!(!moving_toward((0.0, 0.0), (-1_000.0, 0.0), foe_at, 300.0)); // away
        assert!(!moving_toward((0.0, 0.0), (100.0, 0.0), foe_at, 300.0)); // standing
    }

    #[test]
    fn toward_holds_through_a_wind_up() {
        // 2026-11-08 log: on at 5795, off at 5801, on at 5802, off at 5821 - an attack's wind-up was enough to drop it
        let (mut on, mut away) = (false, 0);
        let mut seen = Vec::new();
        // runs at him 3 ticks, walks off 5, runs again 2, then walks off TOWARD_GRACE ticks
        for running in [true, true, true, false, false, false, false, false, true, true, false, false, false, false, false,
                        false] {
            (on, away) = toward_grace(on, true, running, true, away);
            seen.push(on);
        }
        let n = seen.len();
        assert!(seen[..n - 1].iter().all(|&o| o), "dropped during a turn shorter than the grace: {seen:?}");
        assert!(!seen[n - 1], "still on after {TOWARD_GRACE} ticks walking elsewhere");
        assert_eq!(toward_grace(true, true, false, true, TOWARD_GRACE - 2), (true, TOWARD_GRACE - 1));
        assert_eq!(toward_grace(true, true, false, true, TOWARD_GRACE - 1), (false, 0), "the grace's end");
        // not running at him from the start: never on
        assert_eq!(toward_grace(false, true, false, true, 0), (false, 0));
        assert_eq!(toward_grace(false, true, false, false, 0), (false, 0));
        // Kanmei's Steps' haste gone: off at once, whatever the grace
        assert_eq!(toward_grace(true, false, true, true, 0), (false, 0));
        assert_eq!(toward_grace(true, false, false, false, 1), (false, 0));
    }

    #[test]
    fn standing_ticks_are_not_counted() {
        // 11-08 night: still ~33 flips a presim match, 37 of 45 offs "6 ticks not running" - her attack plays 24 ticks
        // (atk_dur), the 6-tick grace ran out inside one wind-up. Run at him, stand through two attacks and the wait
        // between them (60 ticks), run at him again: on all along
        let (mut on, mut away) = (false, 0);
        let mut flips = 0;
        let ticks = std::iter::repeat_n((true, true), 3)
            .chain(std::iter::repeat_n((false, false), 60))
            .chain(std::iter::repeat_n((true, true), 2));
        for (running, walking) in ticks {
            let (now, a) = toward_grace(on, true, running, walking, away);
            flips += usize::from(now != on);
            (on, away) = (now, a);
        }
        assert_eq!((on, flips), (true, 1), "the stand dropped it");
        // standing does not reset the count either: two ticks off, a stand, then the rest of the grace walking off
        let mut st = (true, 0);
        for walking in [true, true, false, false, false, true, true, true] {
            st = toward_grace(st.0, true, false, walking, st.1);
        }
        assert_eq!(st, (true, TOWARD_GRACE - 1));
        assert_eq!(toward_grace(st.0, true, false, true, st.1), (false, 0));
        // "walking" is any way at all, past STEP_MIN in the trail
        assert!(moving((0.0, 0.0), (-300.0, 0.0), STEP_MIN) && !moving((0.0, 0.0), (200.0, 100.0), STEP_MIN));
    }

    #[test]
    fn rise_by_a_low_foe_or_when_she_is_low_in_a_fight() {
        let p = Params::default();
        let me = (0.0, 0.0);
        assert_eq!(rise_arm(me, 100, &[foe(1, (60_000.0, 0.0), 30)], &p), Some(RiseWhy::Kill));
        assert_eq!(rise_arm(me, 100, &[foe(1, (90_000.0, 0.0), 30)], &p), None); // out of R's range
        assert_eq!(rise_arm(me, 40, &[foe(2, (50_000.0, 0.0), 90)], &p), Some(RiseWhy::Desperate));
        assert_eq!(rise_arm(me, 40, &[foe(2, (80_000.0, 0.0), 90)], &p), None); // nobody in attack range
        assert_eq!(rise_arm(me, 90, &[foe(2, (50_000.0, 0.0), 90)], &p), None);
    }
}
