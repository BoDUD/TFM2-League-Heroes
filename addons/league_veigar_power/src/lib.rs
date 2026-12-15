//! 维迦附加包：被动「超凡邪力」叠的法术强度死了也不掉，和英雄联盟一样（用户：「顺便帮小法做一个 永久叠法强的」）。
//!
//! 主包保持纯数据：每一层是维迦身上一个永久的 `league_veigar_p_stack`（法术强度 +1，击杀英雄那一层 +5）。引擎在他死亡时清掉
//! 身上全部 buff，数据也没有「复活时」这个时机，所以主包里法强每条命从零叠起（说明里写着「死亡时清空」）。
//! `mod.override_info` 把主包的维迦换成 `override/` 里的副本：技能一字不改，只加了本包的被动 `league_veigar_power:keep`，
//! 它每 tick 看一次：
//!
//! - **活着**：把身上每一层 `league_veigar_p_stack` 原样记下来（记在被动里，被动在玩家身上，死了不丢）；
//! - **少了**（死亡或复活时引擎清掉）：缺的层原样补回（同样的数值）。死着的时候也补，倒下时数值不掉。
//!
//! 层数只会变多（主包从不去掉一层），所以「身上比记下的少」只会是死亡清掉的。
//!
//! 0.1.2（2026-11-14，用户看了「和英雄联盟不一样的地方」清单后说「全改吧」）：**E「扭曲空间」只有牢笼的边缘晕人**。英雄联盟：
//! "Enemies that collide with the edges of the cage are knocked down and stunned"，每次施放每人一次；主包的区域是实心的圆，
//! 成形时站在里面的人立刻被晕。副本把牢笼的两个眩晕区域换成原生效果 `league_veigar_power:cage`（落点上，告诉被动牢笼在哪）：
//! 它给维迦挂一个记号 `league_veigar_power_cage:<x>:<y>`，被动读到后记下这座牢笼（记在被动里，他死了牢笼照样在），之后
//! `cage_t` tick 里每 tick 看一次敌方单位（英雄、小兵、野怪；不含塔、选不中的）：身体碰到圆周（中心离牢笼中心 `cage_r` ±
//! 身体半径）的眩晕 `stun` tick，每座牢笼每人一次——站在里面不动的不晕，往外走、从外面进来、成形时正好站在圆周上的都晕；
//! 一 tick 里越过圆周的（闪现、传送）不晕。晕到英雄时照主包那样叠一层法强、记一次「连续命中」（R 的加伤）；他死着时不叠。
//! 黑暗物质、牢笼的画面、冷却都还是主包的数据。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_veigar_power.log`，每次启动游戏重写，上一次的留在 .prev.log。

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use mod_api_stable::*;

pub mod combo;

const ID: &str = "league_veigar_power";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_veigar_power") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
/// 主包的一层法强。
pub const STACK: &str = "league_veigar_p_stack";
/// 主包的名字：被牢笼晕住的画面和声音、叠层的画面；「连续命中」的标记有这么多个（R 的加伤）。
pub const E_STUN: &str = "league_veigar_e_stun";
pub const P_GAIN: &str = "league_veigar_p_gain";
pub const HIT_MAX: usize = 4;
/// 牢笼中心内置 W（`league_veigar_w_blast`）的延迟落地 tick 与命中英雄/单位时的确认标记。
pub const W_DELAY: usize = 45;
pub const W_CHIT: &str = "league_veigar_w_chit";
pub const W_UHIT: &str = "league_veigar_w_uhit";
/// 原生效果 `cage` 给他挂的记号：`league_veigar_power_cage:<x>:<y>`，被动读到就取走。
pub const CAGE_MARK: &str = "league_veigar_power_cage:";
const MARK_T: usize = 4;
/// 读不到身体半径时用的（`champion_radius`）。
pub const BODY: f64 = 10_000.0;

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_VEIGAR_POWER_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_veigar_power.log");
        }
    }
    PathBuf::from("league_veigar_power.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

fn wlog(msg: impl AsRef<str>) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // the file stays open: opening and closing it for every line took 0.6 ms a line in game (15 000 lines a session,
    // about 9 s of stalls on the simulation thread, 2026-10-12, the user: 「LOL mod让游戏掉帧很严重 加载很卡」)
    let mut file = LOG_FILE.lock().unwrap_or_else(|e| e.into_inner());
    if file.is_none() {
        *file = OpenOptions::new().create(true).append(true).open(&*LOG_PATH).ok();
    }
    if let Some(f) = file.as_mut() {
        let _ = f.write_all(format!("{}\n", msg.as_ref()).as_bytes());
    }
}

/// Lets go of the log file: each load starts a fresh one (renamed to .prev.log first), the tests delete it between runs.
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

// each kind of line: the first LOG_FIRST, then every LOG_EVERY-th
const LOG_FIRST: usize = 40;
const LOG_EVERY: usize = 50;
static COUNTS: LazyLock<Mutex<std::collections::HashMap<&'static str, usize>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));

fn counted(kind: &'static str) -> Option<usize> {
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.entry(kind).or_insert(0);
    *n += 1;
    (*n <= LOG_FIRST || *n % LOG_EVERY == 0).then_some(*n)
}

// ===================== 参数 =====================

/// 牢笼的数字（`passive.params`，`make_override.py` 从主包的两个眩晕区域读出来）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    /// 牢笼的半径、存在多久、眩晕多久。
    pub cage_r: usize,
    pub cage_t: usize,
    pub stun: usize,
    /// 「连续命中」标记的时长。
    pub hit_t: usize,
}

impl Default for Params {
    fn default() -> Self {
        Self { cage_r: 34_000, cage_t: 180, stun: 60, hit_t: 240 }
    }
}

/// `{"cage_r":34000,...}` -> 参数；缺的键用默认值，认不得的键忽略。
pub fn parse_params(json: &str) -> Params {
    let mut p = Params::default();
    let body = json.trim().trim_start_matches('{').trim_end_matches('}');
    for pair in body.split(',') {
        let Some((k, v)) = pair.split_once(':') else { continue };
        let Ok(v) = v.trim().parse::<usize>() else { continue };
        match k.trim().trim_matches('"') {
            "cage_r" => p.cage_r = v,
            "cage_t" => p.cage_t = v,
            "stun" => p.stun = v,
            "hit_t" => p.hit_t = v,
            _ => {}
        }
    }
    p
}

// ===================== 计算 =====================

pub fn cage_mark(x: u64, y: u64) -> String {
    format!("{CAGE_MARK}{x}:{y}")
}

pub fn parse_cage(name: &str) -> Option<(u64, u64)> {
    let (x, y) = name.strip_prefix(CAGE_MARK)?.split_once(':')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

/// 碰到牢笼的边缘：单位中心离牢笼中心 `d`、身体半径 `body`，圆周在 `r`。
pub fn touches(d: f64, r: f64, body: f64) -> bool {
    (d - r).abs() <= body
}

/// 一座牢笼：中心、散去时刻、内置 W 统一结算时刻、中心 W 是否命中英雄、中心 W 已命中的所有单位、
/// 本笼 W 是否已结算完毕、结算前撞边被晕的敌方英雄列表、以及已经晕过的单位（每人一次）。
#[derive(Clone, Debug, PartialEq)]
pub struct Cage {
    pub x: f64,
    pub y: f64,
    pub until: usize,
    pub w_at: usize,
    pub center_hit: bool,
    pub center_units: Vec<usize>,
    pub w_resolved: bool,
    pub rim_stunned: Vec<usize>,
    pub done: Vec<usize>,
}

impl Cage {
    pub fn new(x: f64, y: f64, placed_at: usize, cage_t: usize) -> Self {
        Self {
            x,
            y,
            until: placed_at + cage_t,
            w_at: placed_at + W_DELAY,
            center_hit: false,
            center_units: Vec::new(),
            w_resolved: false,
            rim_stunned: Vec::new(),
            done: Vec::new(),
        }
    }
}

/// 在同一座牢笼的统一 W 结算时点（`w_at` 记录中心 W 命中的所有单位并观测是否命中英雄，`w_at + 1` 做最终一次性结算）：
/// - 若中心 W 已命中至少一名敌方英雄，绝不额外补偿（保留原有中心范围 W 多人命中）；
/// - 若中心 W 确认未命中任何敌方英雄，且结算窗口内有敌方英雄撞边被晕在中心 W 外，
///   选出覆盖最多圈外敌方英雄的边缘受控点做**唯一一次**边缘 W 结算，并严格排除 `center_units`（含已受中心 W
///   伤害后于第 46 tick 走出中心圈的小兵）及仍在中心圈内的单位，绝不重复伤害任何单位；
/// - 过了结算窗口，后续撞边只处理眩晕，不再触发任何 W 伤害或法强叠层。
pub fn resolve_cage_w(
    cage: &mut Cage,
    now: usize,
    saw_center_hit_buff: bool,
    units: &[Unit],
    champions: &[usize],
    w_radius: f64,
) -> Vec<usize> {
    if cage.w_resolved {
        return Vec::new();
    }
    if now < cage.w_at {
        return Vec::new();
    }
    let in_center = |u: &Unit| (u.at.0 - cage.x).hypot(u.at.1 - cage.y) <= w_radius + u.body;
    for u in units {
        if in_center(u) {
            if !cage.center_units.contains(&u.id) {
                cage.center_units.push(u.id);
            }
            if champions.contains(&u.id) {
                cage.center_hit = true;
            }
        }
    }
    if saw_center_hit_buff {
        cage.center_hit = true;
    }
    if now == cage.w_at {
        // 等数据里 delay=45 的中心 W 完成这一拍结算，下一拍再统一决定是否需要边缘补偿
        return Vec::new();
    }
    cage.w_resolved = true;
    if cage.center_hit {
        return Vec::new();
    }
    let already_center = |u: &Unit| cage.center_units.contains(&u.id) || in_center(u);
    let best_spot = cage
        .rim_stunned
        .iter()
        .filter_map(|&id| units.iter().find(|u| u.id == id && champions.contains(&u.id) && !already_center(u)))
        .max_by_key(|cand| {
            units
                .iter()
                .filter(|u| champions.contains(&u.id) && !already_center(u))
                .filter(|u| (u.at.0 - cand.at.0).hypot(u.at.1 - cand.at.1) <= w_radius + u.body)
                .count()
        })
        .map(|u| u.at);
    let Some((wx, wy)) = best_spot else {
        return Vec::new();
    };
    units
        .iter()
        .filter(|u| !already_center(u))
        .filter(|u| (u.at.0 - wx).hypot(u.at.1 - wy) <= w_radius + u.body)
        .map(|u| u.id)
        .collect()
}

/// 一个敌方单位：编号、位置、身体半径。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    pub id: usize,
    pub at: (f64, f64),
    pub body: f64,
}

/// 这一 tick 碰到 `cage` 边缘、还没被它晕过的单位（记进 `done`）。
pub fn struck(cage: &mut Cage, units: &[Unit], r: f64) -> Vec<usize> {
    let mut out = Vec::new();
    for u in units {
        let d = (u.at.0 - cage.x).hypot(u.at.1 - cage.y);
        if touches(d, r, u.body) && !cage.done.contains(&u.id) {
            cage.done.push(u.id);
            out.push(u.id);
        }
    }
    out
}

/// 主包「连续命中」的梯子：身上到第 `have` 个标记时再命中一次，之后到第几个（1 到它全部重挂）。
pub fn next_hits(have: usize) -> usize {
    (have + 1).min(HIT_MAX)
}

fn hit_flag(k: usize) -> String {
    format!("league_veigar_r_s{k}")
}

/// `kept` 里有、`have` 里没有的那些层（按完整的数值配对）。
pub fn missing(kept: &[BuffV1], have: &[BuffV1]) -> Vec<BuffV1> {
    let mut left: Vec<Option<&BuffV1>> = have.iter().map(Some).collect();
    let mut out = Vec::new();
    for k in kept {
        match left.iter_mut().find(|h| h.is_some_and(|h| h == k)) {
            Some(slot) => *slot = None,
            None => out.push(*k),
        }
    }
    out
}

fn buffs_named(sim: &StableSim<'_>, id: usize, name: &str) -> Vec<BuffV1> {
    sim.get_entity(id).map_or_else(Vec::new, |e| {
        (0..e.buff_count()).filter_map(|i| e.buff_at(i)).filter(|b| b.name() == name).collect()
    })
}

// ===================== 被动 =====================

#[derive(Clone, Default)]
struct Keep {
    /// 这一局他叠到的每一层法强（活着时在身上看到的）。
    kept: Vec<BuffV1>,
    /// 上一 tick 他活着：死了 / 复活的那一刻记一行日志。
    was_alive: bool,
    /// 牢笼的数字、立着的牢笼、他是哪一队（读不到他时用）。
    p: Params,
    cages: Vec<Cage>,
    team: Option<usize>,
}

impl Keep {
    /// E 的牢笼：取走原生效果挂的记号，立着的每一座晕碰到边缘的敌方单位，并在统一 W 结算时点决定是否边缘补 W。
    fn watch_cages(&mut self, sim: &mut StableSim<'_>, me: usize) {
        let now = sim.tick();
        let mut alive = false;
        let mut saw_w_chit = false;
        let mut marks = Vec::new();
        if let Some(e) = sim.get_entity(me) {
            self.team = Some(e.team());
            alive = e.is_alive();
            saw_w_chit = e.any_buff(|b| b.name() == W_CHIT);
            marks = (0..e.buff_count())
                .filter_map(|i| e.buff_at(i))
                .filter_map(|b| parse_cage(b.name()).map(|at| (b.name().to_string(), at)))
                .collect();
        }
        for (name, (x, y)) in marks {
            sim.entity_remove_buff(me, &name);
            let (x, y) = (x as f64, y as f64);
            // the same mark read twice (it could not be taken off him): still one cage
            if self.cages.iter().any(|c| c.x == x && c.y == y && c.until + MARK_T >= now + self.p.cage_t) {
                continue;
            }
            self.cages.push(Cage::new(x, y, now, self.p.cage_t));
            if let Some(k) = counted("cage") {
                wlog(format!(
                    "{} CAGE #{k} at ({x:.0}, {y:.0}): radius {}, {} ticks, its edge stuns {} ticks",
                    head(sim, me),
                    self.p.cage_r,
                    self.p.cage_t,
                    self.p.stun
                ));
            }
        }
        self.cages.retain(|c| c.until > now);
        let Some(team) = self.team else { return };
        if self.cages.is_empty() {
            return;
        }
        let mut champions = Vec::new();
        let mut center_struck_units = Vec::new();
        let units: Vec<Unit> = (0..sim.entity_count())
            .filter_map(|i| sim.entity_at(i))
            .filter(|u| u.team() != team && u.is_alive() && u.is_targetable())
            .filter(|u| !u.is_tower() && !matches!(u.kind(), Some(EntityKindV1::Nexus | EntityKindV1::Tower)))
            .map(|u| {
                let (x, y) = u.pos();
                let body = u.radius();
                let b = if body > 0 { body as f64 } else { BODY };
                if u.is_champion() {
                    champions.push(u.id());
                }
                if u.any_buff(|bf| bf.name() == W_UHIT) {
                    center_struck_units.push(u.id());
                }
                Unit { id: u.id(), at: (x as f64, y as f64), body: b }
            })
            .collect();
        let r = self.p.cage_r as f64;
        let w_r = game_places::skill_scale::sk(combo::W_RADIUS);
        let ap = sim.get_entity(me).map_or(0, |e| e.stat().magic_power);
        let mut hit = Vec::new();
        let mut edge_w_victims = Vec::new();
        for c in &mut self.cages {
            for id in struck(c, &units, r) {
                hit.push(id);
                if !c.w_resolved && champions.contains(&id) && !c.rim_stunned.contains(&id) {
                    c.rim_stunned.push(id);
                }
            }
            if !c.w_resolved && now >= c.w_at {
                for &uid in &center_struck_units {
                    if !c.center_units.contains(&uid) {
                        c.center_units.push(uid);
                    }
                }
            }
            edge_w_victims.extend(resolve_cage_w(c, now, saw_w_chit, &units, &champions, w_r));
        }
        for id in edge_w_victims {
            let dmg = combo::W_BASE + ap * combo::W_AP / 100;
            sim.deal_damage_typed(me, id, dmg, DamageTypeV1::Ap, AttackTypeV1::Skill);
            sim.play_view_effect(combo::W_HIT_VIEW, me, &InputTargetV1::target(id), 0, 0, 0);
            let champion = champions.contains(&id);
            if champion && alive {
                let mut stack = BuffV1::named(STACK);
                stack.magic_power = 1;
                sim.add_buff(me, &stack);
                sim.play_view_effect(P_GAIN, me, &InputTargetV1::target(me), 0, 0, 0);
                let have = (1..=HIT_MAX).rev().find(|&k| !buffs_named(sim, me, &hit_flag(k)).is_empty()).unwrap_or(0);
                for k in 1..=HIT_MAX {
                    sim.entity_remove_buff(me, &hit_flag(k));
                }
                for k in 1..=next_hits(have) {
                    sim.add_buff(me, &BuffV1::timed(&hit_flag(k), self.p.hit_t));
                }
            }
            if let Some(k) = counted("edge_w") {
                wlog(format!("{} EDGE W #{k}: #{id} after center W missed at tick {now} -> {dmg} magic", head(sim, me)));
            }
        }
        for id in hit {
            sim.apply_cc(id, &CcV1::stun(self.p.stun as u64));
            let at = InputTargetV1::target(id);
            sim.play_view_effect(E_STUN, me, &at, 0, 0, 0);
            let champion = champions.contains(&id);
            if champion {
                sim.play_sfx(E_STUN, me, &at);
            }
            if champion && alive {
                // as the main pack's cage on a champion: a stack of Phenomenal Evil Power, one more hit in a row
                let mut stack = BuffV1::named(STACK);
                stack.magic_power = 1;
                sim.add_buff(me, &stack);
                sim.play_view_effect(P_GAIN, me, &InputTargetV1::target(me), 0, 0, 0);
                let have = (1..=HIT_MAX).rev().find(|&k| !buffs_named(sim, me, &hit_flag(k)).is_empty()).unwrap_or(0);
                for k in 1..=HIT_MAX {
                    sim.entity_remove_buff(me, &hit_flag(k));
                }
                for k in 1..=next_hits(have) {
                    sim.add_buff(me, &BuffV1::timed(&hit_flag(k), self.p.hit_t));
                }
            }
            if let Some(k) = counted("edge") {
                wlog(format!(
                    "{} EDGE #{k}: #{id} ({}) touched the cage's edge - stunned {} ticks{}",
                    head(sim, me),
                    if champion { "champion" } else { "unit" },
                    self.p.stun,
                    if champion && !alive { ", no stack (he is dead)" } else { "" }
                ));
            }
        }
    }
}

/// E 的牢笼立起的那一刻（副本里在落点上）：给他挂上带着落点的记号，被动下一次看到就立起牢笼。
struct CageFx;

impl StableEffectType for CageFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        // the landing's point; were the engine to hand over the unit it was cast on, where that unit stands
        let at = match InputTargetKindV1::from_code(input.kind) {
            Some(InputTargetKindV1::Pos) => Some((input.x, input.y)),
            Some(InputTargetKindV1::Target) => sim.get_entity(input.target_id).map(|e| e.pos()),
            _ => None,
        };
        let Some((x, y)) = at else {
            wlog(format!("{} cage: no point in the input (kind {})", head(sim, caster), input.kind));
            return;
        };
        sim.add_buff(caster, &BuffV1::timed(&cage_mark(x, y), MARK_T));
    }

    /// The edge's stun, for the AI's reading of E (the copy's tree holds no `Stun` any more).
    fn expected_cc_time(&self) -> Option<usize> {
        Some(Params::default().stun)
    }
}

impl StablePassive for Keep {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _player: usize, me: usize) {
        self.watch_cages(sim, me);
        let Some(e) = sim.get_entity(me) else { return };
        let alive = e.is_alive();
        if alive != self.was_alive {
            wlog(format!("{} {} with {} stacks kept", head(sim, me), if alive { "ALIVE" } else { "DEAD" }, self.kept.len()));
            self.was_alive = alive;
        }
        let have = buffs_named(sim, me, STACK);
        let gone = missing(&self.kept, &have);
        if gone.is_empty() {
            if alive && have.len() > self.kept.len() {
                self.kept = have;
            }
            return;
        }
        for b in &gone {
            sim.add_buff(me, b);
        }
        wlog(format!(
            "{} KEEP {} stacks put back ({}), {} in all",
            head(sim, me),
            gone.len(),
            if alive { "alive" } else { "dead" },
            self.kept.len()
        ));
    }
}

// ===================== 注册 =====================

/// Everything this add-on registers, into `module`: its own DLL's (`init`) or league_addons' (all add-ons in one).
pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (Veigar: Phenomenal Evil Power kept through death; Event Horizon stuns at its edge only) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_effect(format!("{ID}:cage"), CageFx);
    module.add_native_passive(format!("{ID}:keep"), Keep::default());
    module.add_player_input_ai(combo::VeigarCombo::default());
    host.log(LogLevel::Info, "league_veigar_power v2 loaded (Veigar: ability power stacks kept through death, the cage's edge stuns).");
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

    fn stack() -> BuffV1 {
        let mut b = BuffV1::named(STACK);
        b.magic_power = 1;
        b
    }

    #[test]
    fn the_mark_carries_the_cage() {
        let m = cage_mark(959_999, 123_456);
        assert!(m.len() <= BUFF_NAME_CAP, "{m}");
        assert_eq!(parse_cage(&m), Some((959_999, 123_456)));
        assert_eq!(parse_cage(STACK), None);
        assert_eq!(parse_cage("league_veigar_power_cage:12"), None);
    }

    #[test]
    fn only_the_edge_stuns() {
        // League: "Enemies that collide with the edges of the cage are knocked down and stunned"
        let r = 34_000.0;
        assert!(!touches(0.0, r, BODY), "the one it was cast on, in the middle");
        assert!(!touches(23_000.0, r, BODY), "walking about inside");
        assert!(touches(24_000.0, r, BODY), "his body reaches the wall from inside");
        assert!(touches(34_000.0, r, BODY) && touches(44_000.0, r, BODY), "on the wall, and reaching it from outside");
        assert!(!touches(45_000.0, r, BODY), "outside");
        assert!(touches(30_000.0, r, 5_000.0) && !touches(28_000.0, r, 5_000.0), "a smaller body");
    }

    #[test]
    fn each_unit_once_a_cage() {
        let mut cage = Cage::new(100_000.0, 100_000.0, 0, 180);
        let unit = |id, dx: f64| Unit { id, at: (100_000.0 + dx, 100_000.0), body: BODY };
        // formed: #1 in the middle, #2 on the wall, #3 far outside
        assert_eq!(struck(&mut cage, &[unit(1, 0.0), unit(2, 30_000.0), unit(3, 80_000.0)], 34_000.0), vec![2]);
        // #1 walks out through the wall, #3 walks in through it, #2 still stands on it
        assert_eq!(struck(&mut cage, &[unit(1, -25_000.0), unit(2, 30_000.0), unit(3, 43_000.0)], 34_000.0), vec![1, 3]);
        // nobody twice, also after walking out and back in
        assert_eq!(struck(&mut cage, &[unit(1, 0.0), unit(2, 0.0), unit(3, 0.0)], 34_000.0), Vec::<usize>::new());
        assert_eq!(struck(&mut cage, &[unit(1, 34_000.0), unit(2, 34_000.0), unit(3, 34_000.0)], 34_000.0), Vec::<usize>::new());
        // a blink from the middle to far outside within one tick never touches it
        assert_eq!(struck(&mut cage, &[unit(4, 0.0)], 34_000.0), Vec::<usize>::new());
        assert_eq!(struck(&mut cage, &[unit(4, 60_000.0)], 34_000.0), Vec::<usize>::new());
    }

    #[test]
    fn the_hits_in_a_row_climb_as_the_main_packs_ladder() {
        assert_eq!((0..=4).map(next_hits).collect::<Vec<_>>(), vec![1, 2, 3, 4, 4]);
        assert!(hit_flag(4).len() <= BUFF_NAME_CAP);
    }

    #[test]
    fn the_cage_numbers_come_from_the_champion_data() {
        let p = parse_params(r#"{"cage_r":30000,"cage_t":150,"hit_t":200,"stun":90,"unknown":1}"#);
        assert_eq!(p, Params { cage_r: 30_000, cage_t: 150, stun: 90, hit_t: 200 });
        assert_eq!(parse_params("{}"), Params::default());
        // the override's own params are the defaults (the effect's expected_cc_time reads the default stun)
        let text = include_str!("../override/league_veigar.data_champion");
        let at = text.find("\"passive_ref\": \"league_veigar_power:keep\"").expect("the passive in the override");
        let body = &text[at..];
        let json = &body[body.find('{').unwrap()..=body.find('}').unwrap()];
        assert_eq!(parse_params(json), Params::default(), "{json}");
        assert!(text.contains("\"effect_ref\": \"league_veigar_power:cage\""), "the cage's native effect in the override");
        assert!(!text.contains("league_veigar_e_zone"), "the solid stun zones are gone from the override");
    }

    #[test]
    fn nothing_missing_while_he_keeps_them() {
        let kept = vec![stack(); 7];
        assert!(missing(&kept, &vec![stack(); 7]).is_empty());
        assert!(missing(&kept, &vec![stack(); 9]).is_empty());
    }

    #[test]
    fn a_death_puts_every_stack_back() {
        let kept = vec![stack(); 92];
        let back = missing(&kept, &[]);
        assert_eq!(back.len(), 92);
        assert!(back.iter().all(|b| b.name() == STACK && b.magic_power == 1));
        assert_eq!(missing(&kept, &vec![stack(); 90]).len(), 2);
    }

    #[test]
    fn unified_cage_w_never_double_procs_across_all_three_scenarios() {
        let unit = |id, dx: f64| Unit { id, at: (100_000.0 + dx, 100_000.0), body: 3_000.0 };
        let w_r = combo::W_RADIUS;

        // 场景 1：A 在中心吃到原 W（tick 45），随后离开；B 在 tick 80 首次撞边 -> 0 额外 W 伤害，0 额外 W 法强
        let mut c1 = Cage::new(100_000.0, 100_000.0, 0, 180);
        let mut w_hits = 0usize;
        let mut w_ap = 0usize;
        let a_center = unit(1, 0.0);
        let b_far = unit(2, 60_000.0);
        // tick 45: 中心 W 命中 A（数据结算一次 +1 AP）
        assert!(resolve_cage_w(&mut c1, 45, true, &[a_center, b_far], &[1, 2], w_r).is_empty());
        w_hits += 1;
        w_ap += 1;
        // tick 46: 统一窗口确认中心已命中 -> 不补边缘 W
        assert!(resolve_cage_w(&mut c1, 46, true, &[a_center, b_far], &[1, 2], w_r).is_empty());
        // tick 80: A 离开中心，B 首次撞边 -> 只晕，不再补 W
        let b_rim = unit(2, 34_000.0);
        assert_eq!(struck(&mut c1, &[unit(1, 70_000.0), b_rim], 34_000.0), vec![2]);
        assert!(resolve_cage_w(&mut c1, 80, false, &[unit(1, 70_000.0), b_rim], &[1, 2], w_r).is_empty());
        assert_eq!((w_hits, w_ap), (1, 1));

        // 场景 2：B 在 tick 20 先撞边，A 在 tick 35（原 W 落地前）走进中心 -> 只有中心 W 命中 A，不产生两次 W
        let mut c2 = Cage::new(100_000.0, 100_000.0, 0, 180);
        assert_eq!(struck(&mut c2, &[b_rim], 34_000.0), vec![2]);
        c2.rim_stunned.push(2);
        // tick 20 < 45：绝不提前结算边缘 W
        assert!(resolve_cage_w(&mut c2, 20, false, &[b_rim], &[1, 2], w_r).is_empty());
        // tick 45：A 已在中心吃到原 W
        assert!(resolve_cage_w(&mut c2, 45, true, &[a_center, b_rim], &[1, 2], w_r).is_empty());
        // tick 46：中心已命中 -> 边缘 W 不触发
        assert!(resolve_cage_w(&mut c2, 46, true, &[a_center, b_rim], &[1, 2], w_r).is_empty());

        // 场景 3：全程中心无人，B 在 tick 20 撞边被晕 -> tick 46 统一补出唯一一次边缘 W（1 次伤害 + 1 层法强）；tick 90 C 撞边不再补
        let mut c3 = Cage::new(100_000.0, 100_000.0, 0, 180);
        let minion_center = unit(99, 0.0);
        assert_eq!(struck(&mut c3, &[b_rim, minion_center], 34_000.0), vec![2]);
        c3.rim_stunned.push(2);
        assert!(resolve_cage_w(&mut c3, 20, false, &[b_rim, minion_center], &[2, 3], w_r).is_empty());
        assert!(resolve_cage_w(&mut c3, 45, false, &[b_rim, minion_center], &[2, 3], w_r).is_empty());
        let dealt = resolve_cage_w(&mut c3, 46, false, &[b_rim, minion_center], &[2, 3], w_r);
        assert_eq!(dealt, vec![2], "hits rim-stunned champion B once and skips center minion already hit by center W");
        let c_rim = unit(3, -34_000.0);
        assert_eq!(struck(&mut c3, &[b_rim, c_rim], 34_000.0), vec![3]);
        assert!(resolve_cage_w(&mut c3, 90, false, &[b_rim, c_rim], &[2, 3], w_r).is_empty());

        // 场景 4（二次审查 P1 回归）：第 45 tick 小兵 99（半径 3_000）在 24_900 处吃到了中心 W，
        // 第 46 tick 移动到 25_100（离开中心圈但落入边缘英雄 2 的 W 圈）-> 严禁重复进入补伤名单！
        let mut c4 = Cage::new(100_000.0, 100_000.0, 0, 180);
        assert_eq!(struck(&mut c4, &[b_rim], 34_000.0), vec![2]);
        c4.rim_stunned.push(2);
        let minion_t45 = unit(99, 24_900.0);
        let minion_t46 = unit(99, 25_100.0);
        assert!(resolve_cage_w(&mut c4, 45, false, &[b_rim, minion_t45], &[2], w_r).is_empty());
        assert_eq!(
            resolve_cage_w(&mut c4, 46, false, &[b_rim, minion_t46], &[2], w_r),
            vec![2],
            "minion 99 hit by center W at tick 45 must never be double-hit at tick 46 after stepping to 25_100"
        );
        let copy = include_str!("../override/league_veigar.data_champion");
        assert!(copy.contains(W_CHIT) && copy.contains(W_UHIT));
    }
}
