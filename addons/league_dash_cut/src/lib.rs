//! 硬控打断冲刺（英雄联盟的规矩）。用户 2026-11-30：「关于附加包，我在想，要让英雄主动去打断/阻挡彼此的技能会有多难？
//! 比如波比挡住卡莉丝塔的位移，或者辛德拉用 WE 连招打断向前突进的雷克顿」→ 分三层，「先做一二层」：这里是第一层。
//!
//! 引擎只让击飞打断正在进行的冲刺（`.claude/skills/tfm2-hero-mod/references/champion-data.md`：「airborne also cancels the
//! target's dash」）；英雄联盟里眩晕、嘲讽、恐惧、魅惑也会打断。本包每 tick 看每个英雄：这一 tick 走了冲刺那么远
//! （[`push_rules::is_dash_step`]），身上又有这四种控制之一，就盯着他；下一 tick 还在冲（引擎没停），给他 [`UP`] tick 的
//! 击飞，引擎就把冲刺停了（`CUT`）。引擎自己停了的记 `STOPPED`：日志里两种各多少，就知道引擎对哪种控制本来就停。
//!
//! 我们代码给英雄自己挂强制位移的冲刺（卡蜜尔 E、库奇 W……）挂着 [`push_rules::FORCE_DASH`]：被控后引擎还推着他走，
//! 只停他自己那一下（[`push_rules::stop_force_dash`]，别的控制原样补回去）。
//!
//! 不管的：被别人击退、拉扯的（`ForceMove`，不是他自己在冲）；挂着 [`push_rules::DASHING`] 的（我们代码一 tick 一 tick
//! 挪的冲刺，各包自己看控制停下：第二层）；控制免疫的（墨菲特、蔚、赛恩、奥拉夫的大带 `cc_immune`，控制本来上不了身）；
//! 闪现、传送（一 tick 超过 [`push_rules::BLINK_MAX`]）；定身（英雄联盟里定身不打断冲刺）。停过的人 [`AGAIN`] tick 里
//! 不再停：没挂标记、自己又不看控制的代码冲刺，击飞停不了它，不每 tick 击飞他。
//!
//! 每份模拟一个编号（`league_dash_cut_sim:<n>`，挂在水晶和防御塔上；league.dll 的分叉校验不看带 `_sim:` 的 buff）：服务器
//! 同一局并排跑两份预演，种子、来历、实体编号全都一样，只按来历记会串。只读模拟、只按模拟的 tick，预演和画面一样。
//! 每 tick 只先读十个英雄的位置；一 tick 走得够远的（或上一 tick 盯着的）才读移速、控制和 buff，过日几乎不多花时间。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_dash_cut.log`，每次启动游戏重写，上一次的留在 .prev.log。

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use mod_api_stable::*;

pub const ID: &str = "league_dash_cut";
/// 编进合集时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把本包 mod.mod_info 的版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_dash_cut") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 停冲刺的击飞多少 tick：1 tick 引擎就把冲刺停了。
pub const UP: u64 = 1;
/// 停过的人这么多 tick 里不再停。
pub const AGAIN: usize = 30;
/// 英雄联盟里会打断冲刺、引擎不一定停的四种控制（击飞引擎本来就停）。
pub const TRIGGERS: [CcKindV1; 4] = [CcKindV1::Stun, CcKindV1::Taunt, CcKindV1::Fear, CcKindV1::Charm];

/// 一种控制在位图里的那一位（1 << code）。
pub fn bit(k: CcKindV1) -> u32 {
    1u32.checked_shl(k.code()).unwrap_or(0)
}

fn mask(kinds: &[CcKindV1]) -> u32 {
    kinds.iter().fold(0, |m, &k| m | bit(k))
}

/// 位图里有哪些控制（日志用）。
pub fn kinds_text(m: u32) -> String {
    let names = [(CcKindV1::Stun, "stun"), (CcKindV1::Taunt, "taunt"), (CcKindV1::Fear, "fear"), (CcKindV1::Charm, "charm"),
                 (CcKindV1::Airborne, "airborne"), (CcKindV1::Bind, "root"), (CcKindV1::ForceMove, "forced move")];
    let v: Vec<&str> = names.iter().filter(|(k, _)| m & bit(*k) != 0).map(|(_, n)| *n).collect();
    if v.is_empty() { "-".into() } else { v.join("+") }
}

// ===================== 判定（纯函数，测试在下面） =====================

/// 一个英雄这一 tick 的样子：[`decide`] 只看这些。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// 这一 tick 走了多远（上一 tick 没看见他：None）。
    pub step: Option<f64>,
    /// 走路一 tick 走多远（移速，buff 算在内）。
    pub walk: f64,
    /// 身上的控制（[`bit`] 拼的位图）。
    pub cc: u32,
    /// 控制免疫。
    pub immune: bool,
    /// 挂着 [`push_rules::DASHING`]：我们代码在挪他。
    pub marked: bool,
    /// 挂着 [`push_rules::FORCE_DASH`]：他自己挂的强制位移冲刺，那个强制位移的速度。
    pub fm_speed: Option<u64>,
}

/// 这一 tick 对他做什么。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Nothing,
    /// 在冲刺、身上有控制：下一 tick 看引擎停没停。
    Watch(u32),
    /// 上一 tick 起就在冲刺、身上有控制，引擎没停：我们停。
    Cut(u32),
    /// 上一 tick 在冲刺、身上有控制，这一 tick 不冲了：引擎自己停了（或者正好冲完）。
    Stopped(u32),
}

/// 他在不在冲刺（他自己的冲刺）：被强制位移的只有挂着 [`push_rules::FORCE_DASH`] 才是自己在冲（别的是被人推着走）；
/// 挂着 [`push_rules::DASHING`] 的是我们代码在挪，各包自己看控制停；控制免疫的不算。
pub fn dashing(look: &Look) -> bool {
    look.step.is_some_and(|s| push_rules::is_dash_step(s, look.walk))
        && (look.cc & bit(CcKindV1::ForceMove) == 0 || look.fm_speed.is_some())
        && !look.marked
        && !look.immune
}

/// `watched`：上一 tick 盯着他时他身上的控制；`cut_at`：上次我们停他的 tick。
pub fn decide(look: &Look, watched: Option<u32>, cut_at: Option<usize>, now: usize) -> Act {
    let trig = look.cc & mask(&TRIGGERS);
    match (dashing(look) && trig != 0, watched) {
        (true, Some(before)) if cut_at.is_none_or(|t| now >= t + AGAIN) => Act::Cut(trig | before),
        // 刚停过还在冲：是我们代码挪的冲刺（没挂标记），击飞停不了，别每 tick 击飞
        (true, Some(_)) => Act::Nothing,
        (true, None) => Act::Watch(trig),
        (false, Some(before)) => Act::Stopped(before),
        (false, None) => Act::Nothing,
    }
}

// ===================== 每份模拟的编号 =====================

/// 这份模拟的编号，挂在水晶和防御塔上（league.dll 的分叉校验不看带 `_sim:` 的 buff）。
pub const SIM_TAG: &str = "league_dash_cut_sim:";

pub fn sim_tag(n: u64) -> String {
    format!("{SIM_TAG}{n}")
}

pub fn parse_tag(buff: &str) -> Option<u64> {
    buff.strip_prefix(SIM_TAG).and_then(|v| v.parse().ok())
}

/// (种子, 来历种类, 比赛, 小局)：两份并排的预演一样，靠建筑上的编号分开。
type Origin = (u64, u32, u64, u64);

static NEXT_SIM: AtomicU64 = AtomicU64::new(1);
/// 每种来历见过的编号和挂着它的建筑。
static SIMS: LazyLock<Mutex<HashMap<Origin, Vec<(u64, Vec<usize>)>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
const SIMS_MOST: usize = 4096;

fn origin(sim: &StableSim<'_>) -> Origin {
    let o = sim.sim_origin().unwrap_or_default();
    (sim.seed(), o.kind, o.match_id, o.set_index)
}

fn tag_on(sim: &StableSim<'_>, id: usize) -> Option<u64> {
    let e = sim.get_entity(id)?;
    (0..e.buff_count()).filter_map(|i| e.buff_at(i)).find_map(|b| parse_tag(b.name()))
}

/// 活着的建筑（游戏把水晶和防御塔列在一起）。
fn buildings(sim: &StableSim<'_>) -> Vec<usize> {
    (0..sim.tower_count())
        .map(|i| sim.tower_id_at(i))
        .filter(|&id| sim.get_entity(id).is_some_and(|e| e.is_alive()))
        .collect()
}

fn remember(key: Origin, n: u64, carriers: Vec<usize>) {
    let mut sims = SIMS.lock().unwrap_or_else(|e| e.into_inner());
    if sims.len() >= SIMS_MOST && !sims.contains_key(&key) {
        sims.clear();
    }
    let list = sims.entry(key).or_default();
    list.retain(|(m, _)| *m != n);
    list.push((n, carriers));
    if list.len() > 32 {
        list.remove(0);
    }
}

/// 这份模拟的编号：记得的编号先在它们的建筑上找，找不到就读一遍建筑，都没有就抽一个挂上。0：没有建筑（死斗）。
pub fn sim_no(sim: &mut StableSim<'_>) -> u64 {
    let key = origin(sim);
    let known = SIMS.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned();
    if let Some(known) = &known {
        for (n, carriers) in known.iter().rev() {
            if carriers.iter().any(|&a| tag_on(sim, a) == Some(*n)) {
                return *n;
            }
        }
    }
    let all = buildings(sim);
    if let Some(n) = all.iter().find_map(|&a| tag_on(sim, a)) {
        let carriers = all.iter().copied().filter(|&a| tag_on(sim, a) == Some(n)).collect();
        remember(key, n, carriers);
        return n;
    }
    if all.is_empty() {
        return 0;
    }
    let n = NEXT_SIM.fetch_add(1, Ordering::Relaxed);
    let tag = sim_tag(n);
    for &a in &all {
        sim.entity_remove_buff(a, &tag);
        sim.add_buff(a, &BuffV1::named(&tag));
    }
    let carriers: Vec<usize> = all.iter().copied().filter(|&a| tag_on(sim, a) == Some(n)).collect();
    if carriers.is_empty() {
        return 0;
    }
    remember(key, n, carriers);
    n
}

// ===================== 每 tick =====================

/// 一份模拟记着的：上一 tick 是哪个 tick、每个英雄在哪、盯着谁、停过谁。
#[derive(Clone, Debug, Default)]
struct Book {
    tick: usize,
    at: Vec<(usize, (f64, f64))>,
    watched: Vec<(usize, u32)>,
    cut_at: Vec<(usize, usize)>,
    stamp: u64,
}

static BOOKS: LazyLock<Mutex<HashMap<u64, Book>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
const BOOKS_MOST: usize = 1024;
static STAMP: AtomicU64 = AtomicU64::new(1);

fn take_book(n: u64) -> Book {
    BOOKS.lock().unwrap_or_else(|e| e.into_inner()).remove(&n).unwrap_or_default()
}

/// 放回去；太多了丢掉最久没跑的一半（打完的比赛）。
fn put_book(n: u64, mut book: Book) {
    book.stamp = STAMP.fetch_add(1, Ordering::Relaxed);
    let mut books = BOOKS.lock().unwrap_or_else(|e| e.into_inner());
    if books.len() >= BOOKS_MOST {
        let mut ages: Vec<u64> = books.values().map(|b| b.stamp).collect();
        ages.sort_unstable();
        let cut = ages[ages.len() / 2];
        books.retain(|_, b| b.stamp > cut);
    }
    books.insert(n, book);
}

fn cc_bits(e: &StableEntity<'_, '_>) -> u32 {
    (0..e.cc_count()).filter_map(|i| e.cc_at(i)).fold(0, |m, c| m | 1u32.checked_shl(c.kind).unwrap_or(0))
}

fn immune(e: &StableEntity<'_, '_>) -> bool {
    (0..e.buff_count()).filter_map(|i| e.buff_at(i)).any(|b| b.cc_immune)
}

fn head(sim: &StableSim<'_>) -> String {
    let o = sim.sim_origin().unwrap_or_default();
    format!("[o{} m={} s={}] t={}", o.kind, o.match_id, o.set_index, sim.tick())
}

fn who(sim: &StableSim<'_>, id: usize) -> String {
    sim.get_entity(id).and_then(|e| e.name()).unwrap_or_else(|| "?".into())
}

/// 引擎自己停了 / 我们停的，按控制种类数（日志的 SUM）。
static TALLY: LazyLock<Mutex<HashMap<(&'static str, &'static str), usize>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn tally(what: &'static str, m: u32) -> usize {
    let mut t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    for (k, n) in [(CcKindV1::Stun, "stun"), (CcKindV1::Taunt, "taunt"), (CcKindV1::Fear, "fear"), (CcKindV1::Charm, "charm")] {
        if m & bit(k) != 0 {
            *t.entry((what, n)).or_insert(0) += 1;
        }
    }
    t.iter().filter(|((w, _), _)| *w == what).map(|(_, n)| *n).sum()
}

fn tally_text() -> String {
    let t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
    let row = |what: &str| -> String {
        ["stun", "taunt", "fear", "charm"].iter().map(|k| format!("{k} {}", t.get(&(what, *k)).copied().unwrap_or(0)))
            .collect::<Vec<_>>().join(", ")
    };
    format!("we cut: {}; the game stopped by itself: {}", row("cut"), row("stopped"))
}

fn run(sim: &mut StableSim<'_>) {
    let n = sim_no(sim);
    if n == 0 {
        return;
    }
    let now = sim.tick();
    let floor = push_rules::DASH_STEP * mod_api_stable::rift_skill::factor();
    let mut book = take_book(n);
    let next = book.tick + 1 == now;
    let mut at_now = Vec::with_capacity(10);
    let mut acts: Vec<(usize, Act, f64, Option<u64>)> = Vec::new();
    for i in 0..sim.champion_count() {
        let id = sim.champion_id_at(i);
        let Some(e) = sim.get_entity(id) else { continue };
        if !e.is_alive() {
            continue;
        }
        let p = e.pos();
        let p = (p.0 as f64, p.1 as f64);
        at_now.push((id, p));
        let prev = next.then(|| book.at.iter().find(|(x, _)| *x == id).map(|(_, q)| *q)).flatten();
        let step = prev.map(|q| ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt());
        let watched = next.then(|| book.watched.iter().find(|(x, _)| *x == id).map(|(_, m)| *m)).flatten();
        // 走得不够远、上一 tick 也没盯着他：不读别的（每 tick 绝大多数英雄都在这里走掉）
        if step.is_none_or(|s| s < floor) && watched.is_none() {
            continue;
        }
        let look = Look { step, walk: e.stat().move_speed as f64, cc: cc_bits(&e), immune: immune(&e),
                          marked: push_rules::dashing_marked(&e), fm_speed: push_rules::force_dash_speed(&e) };
        let cut_at = book.cut_at.iter().find(|(x, _)| *x == id).map(|(_, t)| *t);
        let act = decide(&look, watched, cut_at, now);
        if act != Act::Nothing {
            acts.push((id, act, step.unwrap_or(0.0), look.fm_speed));
        }
    }
    let mut watched_now = Vec::new();
    for (id, act, step, fm_speed) in acts {
        match act {
            Act::Watch(m) => watched_now.push((id, m)),
            Act::Cut(m) => {
                // 他自己挂的强制位移冲刺：只停那一下（别的控制原样补回去）；引擎的冲刺：击飞 1 tick
                let how = match fm_speed {
                    Some(speed) => format!("his own forced move (speed {speed}) taken off, {} other crowd control kept",
                                           push_rules::stop_force_dash(sim, id, speed)),
                    None => {
                        sim.apply_cc(id, &CcV1::of_kind(CcKindV1::Airborne, UP));
                        format!("a {UP}-tick knock-up stops it")
                    }
                };
                book.cut_at.retain(|(x, _)| *x != id);
                book.cut_at.push((id, now));
                let total = tally("cut", m);
                if let Some(k) = counted("cut") {
                    wlog(format!("{} CUT #{id} {}: {step:.0} in a tick under {} - the game kept the dash going, {how} #{k}",
                                 head(sim), who(sim, id), kinds_text(m)));
                }
                if total % 100 == 0 {
                    wlog(format!("{} SUM {}", head(sim), tally_text()));
                }
            }
            Act::Stopped(m) => {
                let total = tally("stopped", m);
                if let Some(k) = counted("stopped") {
                    wlog(format!("{} STOPPED #{id} {}: dashing under {} a tick ago, not now - the game stopped it (or the \
                                  dash was over) #{k}", head(sim), who(sim, id), kinds_text(m)));
                }
                if total % 100 == 0 {
                    wlog(format!("{} SUM {}", head(sim), tally_text()));
                }
            }
            Act::Nothing => {}
        }
    }
    book.cut_at.retain(|(_, t)| now < t + AGAIN * 4);
    book.at = at_now;
    book.watched = watched_now;
    book.tick = now;
    put_book(n, book);
}

/// 每份模拟每 tick 跑一次。游戏一个 mod 只有一个比赛钩子：单独装时本包自己设；附加包合集里由 league_addons 的
/// `BundleMatch` 转发。
pub struct Cut;

impl StableMatchHook for Cut {
    fn on_match_tick(&self, sim: &mut StableSim<'_>, _rng_seed: u64) {
        run(sim);
    }
}

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_DASH_CUT_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_dash_cut.log");
        }
    }
    PathBuf::from("league_dash_cut.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

fn wlog(msg: impl AsRef<str>) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // 文件一直开着：每行开关一次会卡住模拟线程（2026-10-12，#242）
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

/// 每种前这么多行、之后每这么多行记一行。
const LOG_FIRST: usize = 60;
const LOG_EVERY: usize = 200;

static COUNTS: LazyLock<Mutex<HashMap<&'static str, usize>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn counted(kind: &'static str) -> Option<usize> {
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.entry(kind).or_insert(0);
    *n += 1;
    (*n <= LOG_FIRST || *n % LOG_EVERY == 0).then_some(*n)
}

// ===================== 注册 =====================

/// 本包注册的：自己的 DLL（`init`）或者附加包合集（league_addons，全部附加包在一个里）。
pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (hard crowd control interrupts dashes: a stun, taunt, fear or charm on a dashing champion stops \
         the dash the game would keep going) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    // 合集（league_addons）在所有 register 之后设自己的比赛钩子，转发到这里
    module.set_match_hook(Cut);
    host.log(LogLevel::Info, "league_dash_cut loaded (hard crowd control interrupts dashes).");
}

#[cfg_attr(league_bundle, allow(dead_code))]
fn init(host: &StableHost) -> StableMod {
    let mut module = StableMod::new(ID);
    register(host, &mut module);
    module
}

// league_addons 把这个文件当成它的一个模块编进去，和别的附加包一起注册
#[cfg(not(league_bundle))]
declare_stable_mod!(init, requires = 9);

#[cfg(test)]
mod tests {
    use super::*;

    fn dash(cc: &[CcKindV1]) -> Look {
        Look { step: Some(3_000.0), walk: 1_000.0, cc: mask(cc), immune: false, marked: false, fm_speed: None }
    }

    #[test]
    fn a_stun_on_a_dash_is_watched_then_cut() {
        // 第一 tick 只盯着，看引擎自己停不停
        assert_eq!(decide(&dash(&[CcKindV1::Stun]), None, None, 100), Act::Watch(bit(CcKindV1::Stun)));
        // 下一 tick 还在冲：我们停
        assert_eq!(decide(&dash(&[CcKindV1::Stun]), Some(bit(CcKindV1::Stun)), None, 101), Act::Cut(bit(CcKindV1::Stun)));
        // 不冲了：引擎自己停了
        let walking = Look { step: Some(900.0), ..dash(&[CcKindV1::Stun]) };
        assert_eq!(decide(&walking, Some(bit(CcKindV1::Stun)), None, 101), Act::Stopped(bit(CcKindV1::Stun)));
        for k in [CcKindV1::Taunt, CcKindV1::Fear, CcKindV1::Charm] {
            assert_eq!(decide(&dash(&[k]), Some(bit(k)), None, 101), Act::Cut(bit(k)), "{k:?}");
        }
    }

    #[test]
    fn what_is_left_alone() {
        // 没控制、定身、击飞（引擎本来就停）
        for cc in [&[][..], &[CcKindV1::Bind], &[CcKindV1::Airborne]] {
            assert_eq!(decide(&dash(cc), None, None, 100), Act::Nothing, "{cc:?}");
        }
        // 被别人推着走的、我们代码在挪的、控制免疫的
        assert_eq!(decide(&dash(&[CcKindV1::Stun, CcKindV1::ForceMove]), Some(bit(CcKindV1::Stun)), None, 101), Act::Stopped(bit(CcKindV1::Stun)));
        let marked = Look { marked: true, ..dash(&[CcKindV1::Stun]) };
        assert_eq!(decide(&marked, None, None, 100), Act::Nothing);
        let immune = Look { immune: true, ..dash(&[CcKindV1::Stun]) };
        assert_eq!(decide(&immune, None, None, 100), Act::Nothing);
        // 走路、闪现、上一 tick 没看见他
        assert_eq!(decide(&Look { step: Some(1_200.0), ..dash(&[CcKindV1::Stun]) }, None, None, 100), Act::Nothing);
        assert_eq!(decide(&Look { step: Some(60_000.0), ..dash(&[CcKindV1::Stun]) }, None, None, 100), Act::Nothing);
        assert_eq!(decide(&Look { step: None, ..dash(&[CcKindV1::Stun]) }, None, None, 100), Act::Nothing);
    }

    #[test]
    fn our_own_forced_dashes_are_cut_others_pushes_are_not() {
        let stun = bit(CcKindV1::Stun);
        // 卡蜜尔 E 这种：他自己挂的强制位移 + 标记，被眩晕还在冲：停
        let own = Look { fm_speed: Some(3_200), ..dash(&[CcKindV1::Stun, CcKindV1::ForceMove]) };
        assert_eq!(decide(&own, None, None, 100), Act::Watch(stun));
        assert_eq!(decide(&own, Some(stun), None, 101), Act::Cut(stun));
        // 辛德拉 E 这种：被别人推（强制位移，没标记）、还被眩晕：不碰
        let pushed = dash(&[CcKindV1::Stun, CcKindV1::ForceMove]);
        assert_eq!(decide(&pushed, None, None, 100), Act::Nothing);
    }

    #[test]
    fn a_dash_just_cut_is_not_cut_again() {
        let stun = bit(CcKindV1::Stun);
        assert_eq!(decide(&dash(&[CcKindV1::Stun]), Some(stun), Some(90), 101), Act::Nothing);
        assert_eq!(decide(&dash(&[CcKindV1::Stun]), Some(stun), Some(90), 90 + AGAIN), Act::Cut(stun));
    }

    #[test]
    fn the_sim_tag_and_the_log_words() {
        assert_eq!(parse_tag(&sim_tag(42)), Some(42));
        assert_eq!(parse_tag("league_kogmaw_sim:42"), None);
        assert!(SIM_TAG.contains("_sim:"), "league.dll's fork check skips these");
        assert_eq!(kinds_text(mask(&[CcKindV1::Stun, CcKindV1::Charm])), "stun+charm");
        assert_eq!(kinds_text(0), "-");
    }
}
