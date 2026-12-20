//! 嘉文四世扩展包（用户选：「全按推荐做：打野、布局A、做扩展包」）：主包数据做不到的一件事——天崩地裂的**真岩墙**。
//!
//! `mod.override_info` 把主包的嘉文四世换成 `override/` 里的副本（tools/kit/build_jarvaniv.py 的 native=1）：数据和主包一样，
//! 只是被动挂本包的 `league_jarvaniv:cataclysm`，大招落地后没有主包那套「探测 + 拉回」的近似（本包让墙真的挡路）。
//!
//! - **岩墙环**：数据在他落地那一 tick 给他挂 `league_jarvaniv_r_on`；本包看到它新出现，就以他那一 tick 的位置为圆心、`r_r` 为半径
//!   立一圈墙 `r_t` tick。立墙时在圈里的单位（英雄、小兵、野怪、召唤物，两边都算，他自己也算）出不去，在圈外的进不来：
//!   每 tick 单位的中心一碰到墙（圈里的离圆心超过 `r_r` - 单位半径，圈外的不到 `r_r` + 单位半径），就放回上一 tick 的位置
//!   （上一 tick 也不在该在的一侧时，沿圆心方向推回墙内侧 / 外侧）。
//! - **闪现、飞越过墙**（0.1.3，英雄联盟：天崩地裂的墙挡不住闪现和越墙的位移）：一 tick 里挪了 `BLINK` 以上（闪现、加里奥的
//!   英雄登场这类瞬移）不算碰墙，放过去，这个单位以后按它落在的那一侧算（飞出去的进不来，飞进来的出不去）。11-12 的日志：加里奥
//!   8 次大招没飞起来（`NO FLIGHT`），6 局里都有嘉文，同一 tick 记到 `KEPT OUT ... league_galio`——飞出去的那一下被放回了原地。
//! - **无视地形的单位穿墙**（0.1.4，英雄联盟：英雄造的墙也是地形，无视地形的位移穿得过去）：身上有 `ignore_wall` 的 buff
//!   （斯卡纳的以绪塔尔冲击、凯隐的掠影步、奥瑞利安·索尔和斯莫德的飞行，附加包里泰隆、巴德、阿萝拉的穿墙位移）时不碰墙，这个单位以后按它站的
//!   那一侧算。用户：「我们的蝎子能穿墙吗」「不能的话就改 联盟的可以穿墙」——斯卡纳冲锋每 tick 3000，不到 `BLINK`，撞上就被放回原处。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_jarvaniv.log`，每次启动游戏重写。

use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use game_places::skill_scale::sk;
use mod_api_stable::*;

const ID: &str = "league_jarvaniv";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_jarvaniv") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 单位半径读不到时用的值。
pub const BODY: u64 = 6000;
/// 一 tick 里挪了这么远就是闪现 / 飞越（0.1.3）：走路每 tick 几百、数据的冲刺最快几千，加里奥的英雄登场一下 8 万到 30 多万，
/// 闪现约 4 万。英雄联盟里这类位移越得过天崩地裂的墙。大地图版跟着乘 1.3（数据的冲刺也乘了）。
pub const BLINK: u64 = 15000;

fn sn(x: &str) -> String {
    format!("league_jarvaniv_{x}")
}

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_JARVANIV_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_jarvaniv.log");
        }
    }
    PathBuf::from("league_jarvaniv.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

pub fn wlog(msg: impl AsRef<str>) {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    pub r_r: u64,
    pub r_t: usize,
}

impl Default for Params {
    fn default() -> Self {
        Params { r_r: 36000, r_t: 210 }
    }
}

pub fn parse_params(json: &str) -> Params {
    let mut p = Params::default();
    let body = json.trim().trim_start_matches('{').trim_end_matches('}');
    for pair in body.split(',') {
        let Some((k, v)) = pair.split_once(':') else { continue };
        let k = k.trim().trim_matches('"');
        let Ok(v) = v.trim().parse::<u64>() else { continue };
        match k {
            "r_r" => p.r_r = v,
            "r_t" => p.r_t = v as usize,
            _ => {}
        }
    }
    p
}

// ===================== 计算（单元测试用） =====================

/// 一圈墙：圆心、立起的 tick。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ring {
    pub x: u64,
    pub y: u64,
    pub from: usize,
}

/// 岩墙特效 `r_ring` 的透视纵横比（不透明岩墙 76×32 游戏像素，大地图等比放大）：纵半轴 = `r_r * Y_RATIO`。
/// 此前按正圆判定（纵半轴也取 `r_r = 36000` / 大地图 `46800`），导致圈内人往上下能走出可见岩墙 15000–20000 单位才碰壁，
/// 画面上看就像圈还没消失人直接走出去了（同 `league_camille_wall::arena` v0.4.5/v0.4.14 的椭圆画面对齐）。
pub const Y_RATIO: f64 = 0.50;

fn axes(p: &Params, delta: f64) -> (f64, f64) {
    let rx = (p.r_r as f64 + delta).max(1.0);
    let ry = (p.r_r as f64 * Y_RATIO + delta * Y_RATIO).max(1.0);
    (rx, ry)
}

fn reach(r: &Ring, x: u64, y: u64, ax: f64, ay: f64) -> f64 {
    let dx = (x as f64 - r.x as f64) / ax;
    let dy = (y as f64 - r.y as f64) / ay;
    (dx * dx + dy * dy).sqrt()
}

/// 立墙那一 tick 单位在岩墙椭圆里吗。
pub fn starts_inside(r: &Ring, p: &Params, x: u64, y: u64) -> bool {
    let (rx, ry) = axes(p, 0.0);
    reach(r, x, y, rx, ry) < 1.0
}

/// 这个位置对这个单位合法吗（圈里的不碰内岩墙，圈外的不碰外岩墙；按 `r_ring` 透视椭圆判定）。
pub fn allowed(r: &Ring, p: &Params, inside: bool, x: u64, y: u64, body: u64) -> bool {
    if inside {
        let (ax, ay) = axes(p, -(body as f64));
        reach(r, x, y, ax, ay) <= 1.0
    } else {
        let (ax, ay) = axes(p, body as f64);
        reach(r, x, y, ax, ay) >= 1.0
    }
}

/// 沿圆心方向放到岩墙椭圆内侧 / 外侧。
pub fn clamp(r: &Ring, p: &Params, inside: bool, x: u64, y: u64, body: u64) -> (u64, u64) {
    let (ax, ay) = if inside {
        let (a, b) = axes(p, -(body as f64));
        ((a - 2.0).max(1.0), (b - 2.0).max(1.0))
    } else {
        let (a, b) = axes(p, body as f64);
        (a + 2.0, b + 2.0)
    };
    let dx = x as f64 - r.x as f64;
    let dy = y as f64 - r.y as f64;
    let k = ((dx / ax).powi(2) + (dy / ay).powi(2)).sqrt();
    let (tx, ty) = if k < 1e-6 {
        (ax, 0.0)
    } else {
        (dx / k, dy / k)
    };
    let nx = (r.x as f64 + tx).round().max(0.0) as u64;
    let ny = (r.y as f64 + ty).round().max(0.0) as u64;
    (nx, ny)
}

/// 这一 tick 和上一 tick 之间挪了 BLINK 以上：闪现 / 飞越过来的（0.1.3）。
pub fn leapt(last: Option<(u64, u64)>, now: (u64, u64)) -> bool {
    last.is_some_and(|l| {
        let (dx, dy) = (now.0 as f64 - l.0 as f64, now.1 as f64 - l.1 as f64);
        (dx * dx + dy * dy).sqrt() > sk(BLINK) as f64
    })
}

/// 墙对这个单位这一 tick 的处理（0.1.3）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wall {
    /// 没碰墙。
    Free,
    /// 碰墙：放回这里。
    Held((u64, u64)),
    /// 闪现 / 飞越：放过去，以后它在这一侧（true：圈里）。
    Leapt(bool),
    /// 无视地形（身上有 `ignore_wall` 的 buff，0.1.4）：穿过去，以后它在这一侧（true：圈里）。
    Ghost(bool),
}

/// 这一 tick 墙怎么处理这个单位：无视地形的（`ghost`，0.1.4）穿过去、一下挪了 BLINK 以上的放过去（在哪一侧就算哪一侧），
/// 别的照 [`hold`]。
pub fn wall(r: &Ring, p: &Params, inside: bool, last: Option<(u64, u64)>, now: (u64, u64), body: u64, ghost: bool) -> Wall {
    if ghost {
        return Wall::Ghost(starts_inside(r, p, now.0, now.1));
    }
    if leapt(last, now) {
        return Wall::Leapt(starts_inside(r, p, now.0, now.1));
    }
    match hold(r, p, inside, last, now, body) {
        Some(q) => Wall::Held(q),
        None => Wall::Free,
    }
}

/// 这一 tick 单位该在哪（None：不用动）：碰墙就回到上一 tick 的位置，上一 tick 也不合法就推回去。
pub fn hold(r: &Ring, p: &Params, inside: bool, last: Option<(u64, u64)>, now: (u64, u64), body: u64) -> Option<(u64, u64)> {
    if allowed(r, p, inside, now.0, now.1, body) {
        return None;
    }
    match last {
        Some(l) if allowed(r, p, inside, l.0, l.1, body) => Some(l),
        _ => Some(clamp(r, p, inside, now.0, now.1, body)),
    }
}

// ===================== 被动 =====================

fn has(sim: &StableSim<'_>, id: usize, name: &str) -> bool {
    sim.get_entity(id).is_some_and(|e| e.any_buff(|b| b.name() == name))
}

/// 这些 buff 里无视地形的那个（`ignore_wall`）的名字：英雄联盟里英雄造的墙也是地形，斯卡纳的以绪塔尔冲击、凯隐的掠影步这类
/// 无视地形的位移穿得过去（2026-11-12，用户：「我们的蝎子能穿墙吗」「不能的话就改 联盟的可以穿墙」）。
pub fn ghost_of(buffs: impl IntoIterator<Item = BuffV1>) -> Option<String> {
    buffs.into_iter().find(|b| b.ignore_wall).map(|b| b.name().to_string())
}

#[derive(Clone, Default)]
struct Cataclysm {
    p: Params,
    me: usize,
    had_r_on: bool,
    ring: Option<Ring>,
    /// 立墙时每个单位在圈里还是圈外。
    side: HashMap<usize, bool>,
    /// 每个单位上一 tick 的位置。
    last_pos: HashMap<usize, (u64, u64)>,
    /// 这道墙已经记过 `KEPT` 的单位（0.1.2：一个单位一道墙一行，以前每 tick 一行）。
    logged: HashSet<usize>,
    /// 这道墙已经记过 `LEAPT` 的单位（0.1.3）。
    leapt_logged: HashSet<usize>,
    /// 这道墙已经记过 `THROUGH` 的单位（0.1.4）。
    ghost_logged: HashSet<usize>,
    /// 阵亡期间交给 `:pulse` 接力维护的岩墙编号。
    dead_id: Option<u64>,
}

static NEXT_DEAD: AtomicU64 = AtomicU64::new(1);
static DEAD: LazyLock<Mutex<HashMap<u64, Cataclysm>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
const MAX_DEAD: usize = 64;

struct PulseFx;
impl StableEffectType for PulseFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        let id = input.x;
        let Some(mut c) = DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) else { return };
        let now = sim.tick();
        c.block(sim, now);
        if c.ring.is_some() {
            let mut map = DEAD.lock().unwrap_or_else(|e| e.into_inner());
            if map.len() >= MAX_DEAD {
                if let Some(&old) = map.keys().min() {
                    map.remove(&old);
                }
            }
            map.insert(id, c);
            drop(map);
            sim.queue_effect(&format!("{ID}:pulse"), AttackTypeV1::Skill, caster, &InputTargetV1::pos(id, 0), 1);
        }
    }
}

impl Cataclysm {
    fn watch(&mut self, sim: &mut StableSim<'_>, me: usize, now: usize) {
        let on = has(sim, me, &sn("r_on"));
        if on && !self.had_r_on {
            let (x, y) = sim.get_entity(me).map_or((0, 0), |e| e.pos());
            self.ring = Some(Ring { x, y, from: now });
            self.side.clear();
            self.last_pos.clear();
            self.logged.clear();
            self.leapt_logged.clear();
            self.ghost_logged.clear();
            if let Some(k) = counted("ring") {
                wlog(format!("{} RING #{k}: rock ring at ({x}, {y}), radius {}, {} ticks", head(sim, me), self.p.r_r,
                             self.p.r_t));
            }
        }
        self.had_r_on = on;
    }

    fn block(&mut self, sim: &mut StableSim<'_>, now: usize) {
        let Some(ring) = self.ring else { return };
        if now >= ring.from + self.p.r_t {
            self.ring = None;
            self.side.clear();
            self.last_pos.clear();
            return;
        }
        let mut moves = Vec::new();
        let mut seen = HashMap::new();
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
            let pos = e.pos();
            let body = match e.radius() as u64 { 0 => BODY, r => r };
            let inside = *self.side.entry(id).or_insert_with(|| starts_inside(&ring, &self.p, pos.0, pos.1));
            let last = self.last_pos.get(&id).copied();
            let ghost = ghost_of((0..e.buff_count()).filter_map(|i| e.buff_at(i)));
            let at = match wall(&ring, &self.p, inside, last, pos, body, ghost.is_some()) {
                Wall::Held(q) => {
                    moves.push((id, q, inside));
                    q
                }
                Wall::Leapt(now_inside) => {
                    // a blink or a flight over the wall (0.1.3): let through, on the side it landed from now on
                    self.side.insert(id, now_inside);
                    if now_inside != inside && self.leapt_logged.insert(id) {
                        if let Some(k) = counted("leapt") {
                            let from = last.unwrap_or(pos);
                            wlog(format!("{} LEAPT {} #{k}: {} crossed the wall in one tick, ({}, {}) -> ({}, {}) - let through",
                                         head(sim, self.me), if now_inside { "IN" } else { "OUT" }, who(sim, id), from.0,
                                         from.1, pos.0, pos.1));
                        }
                    }
                    pos
                }
                Wall::Ghost(now_inside) => {
                    // ignoring terrain (0.1.4): through the wall, on the side it stands from now on
                    self.side.insert(id, now_inside);
                    if now_inside != inside && self.ghost_logged.insert(id) {
                        if let Some(k) = counted("through") {
                            wlog(format!("{} THROUGH {} #{k}: {} ignores terrain ({}) - walked through the wall at ({}, {})",
                                         head(sim, self.me), if now_inside { "IN" } else { "OUT" }, who(sim, id),
                                         ghost.as_deref().unwrap_or("?"), pos.0, pos.1));
                        }
                    }
                    pos
                }
                Wall::Free => pos,
            };
            seen.insert(id, at);
        }
        for (id, (x, y), inside) in moves {
            sim.entity_set_pos(id, x, y);
            // one line a unit a ring (0.1.2; 11-04's logs: 976 lines for 42 rings, one every tick a held unit)
            if !self.logged.insert(id) {
                continue;
            }
            if let Some(k) = counted(if inside { "kept_in" } else { "kept_out" }) {
                wlog(format!("{} {} #{k}: {} held at ({x}, {y}) (first of this ring)", head(sim, self.me),
                             if inside { "KEPT IN" } else { "KEPT OUT" }, who(sim, id)));
            }
        }
        self.last_pos = seen;
    }
}

impl StablePassive for Cataclysm {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        self.me = me;
        self.had_r_on = false;
        self.last_pos.clear();
        // 复活时收回尚未过期的阵亡接力岩墙（避免旧 last_pos 干扰或双份拦截）
        if let Some(id) = self.dead_id.take() {
            if let Some(d) = DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) {
                self.ring = d.ring;
                self.side = d.side;
                self.last_pos = d.last_pos;
                self.logged = d.logged;
                self.leapt_logged = d.leapt_logged;
                self.ghost_logged = d.ghost_logged;
            }
        }
        let team = sim.get_entity(me).map_or(0, |e| e.team());
        if let Some(k) = counted("spawn") {
            wlog(format!("{} SPAWN #{k}: the add-on's Jarvan IV (player {player}, team {team}), {:?}", head(sim, me), self.p));
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, me: usize) {
        let now = sim.tick();
        if sim.get_entity(me).is_some_and(|e| e.is_alive()) {
            self.watch(sim, me, now);
        } else {
            self.had_r_on = false;
        }
        self.block(sim, now);
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, _: usize) {
        self.had_r_on = false;
        let Some(ring) = self.ring.take() else {
            self.side.clear();
            self.last_pos.clear();
            return;
        };
        if sim.tick() >= ring.from + self.p.r_t {
            self.side.clear();
            self.last_pos.clear();
            return;
        }
        let id = NEXT_DEAD.fetch_add(1, Ordering::Relaxed);
        let handed = Cataclysm {
            p: self.p,
            me: self.me,
            had_r_on: false,
            ring: Some(ring),
            side: std::mem::take(&mut self.side),
            last_pos: std::mem::take(&mut self.last_pos),
            logged: std::mem::take(&mut self.logged),
            leapt_logged: std::mem::take(&mut self.leapt_logged),
            ghost_logged: std::mem::take(&mut self.ghost_logged),
            dead_id: None,
        };
        {
            let mut map = DEAD.lock().unwrap_or_else(|e| e.into_inner());
            if map.len() >= MAX_DEAD {
                if let Some(&old) = map.keys().min() {
                    map.remove(&old);
                }
            }
            map.insert(id, handed);
        }
        self.dead_id = Some(id);
        sim.queue_effect(&format!("{ID}:pulse"), AttackTypeV1::Skill, self.me, &InputTargetV1::pos(id, 0), 1);
    }
}

// ===================== 注册 =====================

pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (Jarvan IV: Cataclysm's real rock ring) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_passive(format!("{ID}:cataclysm"), Cataclysm::default());
    module.add_native_effect(format!("{ID}:pulse"), PulseFx);
    host.log(LogLevel::Info, "league_jarvaniv loaded (Cataclysm's real rock ring).");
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

    fn p() -> Params {
        Params::default()
    }

    const RING: Ring = Ring { x: 500000, y: 400000, from: 0 };

    #[test]
    fn params_from_the_kit() {
        assert_eq!(parse_params(r#"{"r_r":36000,"r_t":210}"#), Params::default());
    }

    #[test]
    fn inside_stays_inside() {
        // walking out east: back to the last tick's spot
        assert_eq!(hold(&RING, &p(), true, Some((525000, 400000)), (532000, 400000), 6000), Some((525000, 400000)));
        // well inside: free
        assert_eq!(hold(&RING, &p(), true, Some((510000, 400000)), (512000, 400000), 6000), None);
        // no good last spot (east): pushed back onto the inner ellipse along the ray
        let clamped_e = hold(&RING, &p(), true, None, (540000, 400000), 6000).expect("clamped east");
        assert!(allowed(&RING, &p(), true, clamped_e.0, clamped_e.1, 6000));
        assert!(clamped_e.0 <= 500000 + 30000 && clamped_e.0 >= 500000 + 29995);
        // walking out north/south past visible rock rim (ry = 18000, inner ry = 15000): HELD instead of escaping!
        assert_eq!(hold(&RING, &p(), true, Some((500000, 412000)), (500000, 417000), 6000), Some((500000, 412000)));
        let clamped_s = hold(&RING, &p(), true, None, (500000, 425000), 6000).expect("clamped south");
        assert!(allowed(&RING, &p(), true, clamped_s.0, clamped_s.1, 6000));
        assert!(clamped_s.1 <= 400000 + 15000 && clamped_s.1 >= 400000 + 14995);
    }

    #[test]
    fn outside_stays_outside() {
        assert_eq!(hold(&RING, &p(), false, Some((550000, 400000)), (538000, 400000), 6000), Some((550000, 400000)));
        assert_eq!(hold(&RING, &p(), false, Some((560000, 400000)), (555000, 400000), 6000), None);
        // outside south trying to enter past outer ry (18000 + 3000 = 21000): pushed cleanly outside
        let clamped_out = hold(&RING, &p(), false, None, (500000, 415000), 6000).expect("clamped out south");
        assert!(allowed(&RING, &p(), false, clamped_out.0, clamped_out.1, 6000));
        assert!(clamped_out.1 >= 400000 + 21000 && clamped_out.1 <= 400000 + 21005);
    }

    #[test]
    fn bigmap_ellipse_scales_both_axes() {
        // Big Map scales r_r to 46800 (x1.3): ry = 23400, inner ry = 20400 (blocks walking past visual top/bottom rock rim!)
        let big = Params { r_r: 46800, r_t: 210 };
        assert!(starts_inside(&RING, &big, 500000, 420000));
        assert!(!starts_inside(&RING, &big, 500000, 425000));
        assert_eq!(hold(&RING, &big, true, Some((500000, 418000)), (500000, 422000), 6000), Some((500000, 418000)));
    }

    #[test]
    fn a_blink_or_a_flight_crosses_the_wall() {
        // walking out of the ring: held back (as before)
        assert_eq!(wall(&RING, &p(), true, Some((525000, 400000)), (532000, 400000), 6000, false),
                   Wall::Held((525000, 400000)));
        // Galio's flight out of it (11-12: 80000 to 330000 in one tick): let through, outside from now on
        assert_eq!(wall(&RING, &p(), true, Some((510000, 400000)), (600000, 450000), 6000, false), Wall::Leapt(false));
        // a Flash in from outside: let through, inside from now on
        assert_eq!(wall(&RING, &p(), false, Some((540000, 400000)), (515000, 400000), 6000, false), Wall::Leapt(true));
        // a fast dash step (under BLINK a tick) still meets the wall
        assert_eq!(wall(&RING, &p(), true, Some((525000, 400000)), (539000, 400000), 6000, false),
                   Wall::Held((525000, 400000)));
        assert!(!leapt(None, (900000, 900000)), "a unit first seen did not leap");
        assert!(leapt(Some((0, 0)), (BLINK + 1, 0)) && !leapt(Some((0, 0)), (BLINK, 0)));
    }

    #[test]
    fn a_unit_ignoring_terrain_walks_through_the_wall() {
        // Skarner's Ixtal's Impact (3000 a tick, ignore_wall) out of the ring: through, outside once past the radius
        assert_eq!(wall(&RING, &p(), true, Some((528000, 400000)), (531000, 400000), 6000, true), Wall::Ghost(true));
        assert_eq!(wall(&RING, &p(), true, Some((534000, 400000)), (537000, 400000), 6000, true), Wall::Ghost(false));
        // and in from outside
        assert_eq!(wall(&RING, &p(), false, Some((539000, 400000)), (533000, 400000), 6000, true), Wall::Ghost(true));
        // the same step without it: held (back onto the inner side, the last tick was in the wall too)
        let held = wall(&RING, &p(), true, Some((534000, 400000)), (537000, 400000), 6000, false);
        assert!(matches!(held, Wall::Held((x, 400000)) if x <= 500000 + 30000 && x >= 500000 + 29995));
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
    fn the_side_is_where_it_stood() {
        assert!(starts_inside(&RING, &p(), 520000, 410000));
        assert!(!starts_inside(&RING, &p(), 540000, 400000));
        // vertically outside the visual rock ellipse (ry = 18000) starts outside
        assert!(!starts_inside(&RING, &p(), 500000, 420000));
    }
}
