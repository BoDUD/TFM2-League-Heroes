//! 艾尼维亚扩展包（用户选：「主包不做蛋，寒霜涅槃只放在扩展包里」「冰墙我要的是真的墙 可以卡住人的那种」）：主包数据做不到的三件事。
//!
//! `mod.override_info` 把主包的艾尼维亚换成 `override/` 里的副本（tools/kit/build_anivia.py 的 native=1）：数据和主包一样，只是
//! 被动挂本包的 `league_anivia:rebirth`，冰墙没有主包那圈 99% 减速（本包让墙真的挡路），E 不再用主包「被控 / 风暴成形」的近似翻倍。
//!
//! - **蛋的样子**（0.1.9，`view.rs`）：显示世界不一定收得到原生加的 buff，游戏画定身的英雄时还会把存着的 `run` 画成普通的 `idle`，
//!   所以不再靠 `egg_on` 和「正在播 idle / hit」：被动在屏幕放的那场模拟里记下每颗蛋的起止 tick，显示钩子按屏幕上的比赛
//!   时钟把她整段画成蛋，缩进蛋、孵化的动作也由钩子播。
//! - **寒霜涅槃**：每 `egg_cd` tick 一次（阵亡不重置），受到致命伤害时不倒下（本包一直挂着「不死」`league_anivia_p_guard`，
//!   生命停在 1 就触发），变成冰蛋 `egg_t` tick：生命回满当作蛋的生命，**不能动**、不能普攻、不能放技能（[`EGG_CC`]，被净化掉
//!   就补挂；0.1.7 前蛋还能走，AI 带着它跑开、满血孵化）；主包数据看到 `league_anivia_egg_go`
//!   播缩进蛋里的动作、挂双抗降低的 `league_anivia_egg_on`、每 30 tick 续一次蛋的动作。蛋被打碎就是她阵亡（击杀算打碎蛋的人）；
//!   撑过 `egg_t` tick 就挂 `league_anivia_egg_hatch`，数据播孵化，她带着蛋剩下的生命继续打（英雄联盟一样）。
//!   别人给的「不死」在身上时不触发。
//! - **真冰墙**：数据在 Q 炸开、炸点里有敌方英雄的那一 tick 立墙（她身上新出现 `league_anivia_w_cd`），墙心就是那一 tick 她新放出、不在她脚下的
//!   区域的位置（投射物信息里没有名字，只有位置）。之后 `w_t` tick 里，每个单位（英雄、小兵、野怪，两边都算，她自己也算）的中心
//!   一进墙（竖着的长方形，半宽 `w_w`/2 + 单位半径，半高 `w_h`/2 + 单位半径）：走路的贴着墙滑（这一步顺着墙面的那一份照走，
//!   进墙的那一份只走到墙面），冲刺的放回上一 tick 的位置；立墙时站在墙上的被推到她那一侧（和主包数据的拖出一样：墙在被晕的人身后）。
//!   身上有无视地形的 buff（`ignore_wall`：斯卡纳的以绪塔尔冲击、凯隐的掠影步这类）的单位不挡，穿过去（0.1.10，英雄联盟：
//!   英雄造的墙也是地形）。
//! - **冰冻翻倍**：数据给 Q 打中、成形风暴打中的英雄挂 `league_anivia_iced`（`ice_t` tick）；E 打中时她身上亮 1 tick 的
//!   `league_anivia_e_now`，本包在 `on_attack` 里看到它、目标身上又有冰冻，就把这一下伤害翻倍。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_anivia.log`，每次启动游戏重写。`HOLD` / `PUSH` 只记一面墙
//! 第一次挡住一个单位的那一 tick，墙倒了记一行 `HELD`（挡过几个单位、几个英雄、一共和最久多少 tick），你看的那场每条都记
//! （0.1.5：以前每个单位每 tick 一次，每 50 次记一行，一次启动数到 #111200，日志的八成多是 `HOLD`）。

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use game_places::skill_scale::sk;
use mod_api_stable::*;

#[cfg(windows)]
pub mod view;

/// 主包数据的蛋 buff（双抗降低，蛋在就有）：显示钩子按它把 idle / hit 换成蛋。
pub const FORM: &str = "league_anivia_egg_on";

const ID: &str = "league_anivia";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_anivia") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 「不死」挂多久、多久续一次。
pub const GUARD_T: usize = 30;
pub const GUARD_EVERY: usize = 10;
/// 主包数据读标记的余量：数据的蛋监视每 2 tick 看一次。
pub const FLAG_T: usize = 6;
/// 单位半径读不到时用的值。
pub const BODY: u64 = 6000;
/// 立墙那一 tick 她脚下这么近的新投射物不算墙（普攻、E 从她身上出发）。0.1.0 是 25000：被晕的近战英雄贴着她时，
/// 墙也被当成她脚下的东西丢掉。
pub const NEAR_ME: u64 = 3000;
/// `w_cd` 出现后最多再找这么多 tick 的墙心。
pub const WALL_LOOK: usize = 3;
/// 一 tick 走了这么远以上算冲刺（走路约 1000，加速后约 1500，冲刺 2500 起；同奥恩附加包的柱子）：冲刺撞上墙停住，走路的贴着墙滑。
/// 大地图版跟着乘 1.3（冲刺也快了 1.3 倍，走路没变）。
pub const DASH_STEP: f64 = 2_200.0;
/// 蛋里的控制（0.1.7，用户 2026-11-11：「冰鸟死后满血复活」）：英雄联盟的蛋「无法行动」——不能动、不能普攻、不能放技能。
/// 0.1.6 只禁了普攻和技能：数据播的蛋动作（`CasterAnimation`）不定身，AI 带着蛋走开（卢锡安大招的笔记：动作照放、人照滑），
/// 敌人追不上、换了目标，蛋几乎不掉血，6 秒后她满血孵化。
pub const EGG_CC: [CcKindV1; 3] = [CcKindV1::Bind, CcKindV1::BlockSkill, CcKindV1::BlockAttack];

fn sn(x: &str) -> String {
    format!("league_anivia_{x}")
}

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_ANIVIA_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_anivia.log");
        }
    }
    PathBuf::from("league_anivia.log")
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
    noted(kind, false)
}

/// One more line of `kind` (the count of the whole launch, every sim): its number when it is to be written - the first
/// `LOG_FIRST`, then every `LOG_EVERY`-th, and every one when `shown`.
fn noted(kind: &'static str, shown: bool) -> Option<usize> {
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.entry(kind).or_insert(0);
    *n += 1;
    (shown || *n <= LOG_FIRST || *n % LOG_EVERY == 0).then_some(*n)
}

/// The match on screen (the client's view, spectating, a replay), not a server presim.
fn on_screen(sim: &StableSim<'_>) -> bool {
    sim.sim_origin().and_then(|o| SimOriginKindV1::from_code(o.kind)).is_some_and(|k| {
        matches!(k, SimOriginKindV1::ClientMatchView | SimOriginKindV1::ClientSpectate | SimOriginKindV1::ClientReplay)
    })
}

/// The match and set of a sim the screen replays, else None: the display hook draws its eggs by the screen clock
/// (`view.rs`; the display world's entity keys are this sim's entity ids).
fn screen_of(sim: &StableSim<'_>) -> Option<(u64, u64)> {
    let o = sim.sim_origin()?;
    on_screen(sim).then_some((o.match_id, o.set_index))
}

/// An egg of the screen's sim begins (`due`: the tick it hatches if it is not broken) / ends, for the display hook.
#[cfg(windows)]
fn note_egg(sim: &StableSim<'_>, me: usize, from: usize, due: usize) {
    if let Some((m, s)) = screen_of(sim) {
        view::note_egg(m, s, me, from, due);
    }
}

#[cfg(windows)]
fn note_end(sim: &StableSim<'_>, me: usize, hatched: bool) {
    if let Some((m, s)) = screen_of(sim) {
        view::note_end(m, s, me, sim.tick(), hatched);
    }
}

#[cfg(not(windows))]
fn note_egg(_: &StableSim<'_>, _: usize, _: usize, _: usize) {}

#[cfg(not(windows))]
fn note_end(_: &StableSim<'_>, _: usize, _: bool) {}

/// Like `counted`, but every line of the match on screen: only the presims capped.
fn tally(sim: &StableSim<'_>, kind: &'static str) -> Option<usize> {
    noted(kind, on_screen(sim))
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
    pub egg_t: usize,
    pub egg_cd: usize,
    /// 蛋的护甲、魔抗降低多少（0.1.8 起本包自己挂蛋的形态 `egg_on` 时用，数据的 `egg_on` 是同样的数）。
    pub egg_def: i32,
    pub w_t: usize,
    pub w_w: u64,
    pub w_h: u64,
    pub ice_t: usize,
}

impl Default for Params {
    fn default() -> Self {
        Params { egg_t: 360, egg_cd: 14400, egg_def: 20, w_t: 300, w_w: 8000, w_h: 50000, ice_t: 180 }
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
            "egg_t" => p.egg_t = v as usize,
            "egg_cd" => p.egg_cd = v as usize,
            "egg_def" => p.egg_def = v as i32,
            "w_t" => p.w_t = v as usize,
            "w_w" => p.w_w = v,
            "w_h" => p.w_h = v,
            "ice_t" => p.ice_t = v as usize,
            _ => {}
        }
    }
    p
}

// ===================== 计算（单元测试用） =====================

/// 一面墙：中心、立起的 tick、她在哪一侧。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wall {
    pub x: u64,
    pub y: u64,
    pub from: usize,
    /// 立墙时她在墙的左边（x 小的一侧）：墙上的单位推到这一侧。
    pub left: bool,
}

/// 单位中心在墙里（竖着的长方形，四边各加单位半径）。
pub fn inside(w: &Wall, p: &Params, x: u64, y: u64, r: u64) -> bool {
    x.abs_diff(w.x) < p.w_w / 2 + r && y.abs_diff(w.y) < p.w_h / 2 + r
}

/// 墙里的单位推到她那一侧（只改 x：墙是竖的）。
pub fn push_out(w: &Wall, p: &Params, r: u64) -> u64 {
    let edge = p.w_w / 2 + r + 1;
    if w.left { w.x.saturating_sub(edge) } else { w.x + edge }
}

/// 这一 tick 单位该在哪。上一 tick 在墙外、这一 tick 进了墙：走路的贴着墙滑（`slide`），滑进别的墙就回到上一 tick 的位置；
/// 一 tick 走了 `DASH_STEP` 以上（冲刺）就回到上一 tick 的位置。游戏的寻路不知道墙，会一直往里走：0.1.4 走路的也放回上一 tick
/// 的位置，斜着走过来的也一直卡到墙倒（同奥恩附加包的柱子，2026-11-02 复查 11-01 的日志）。上一 tick 也在墙里（立墙时站在墙上）
/// 就推到她那一侧。
pub fn hold(walls: &[Wall], p: &Params, last: Option<(u64, u64)>, now: (u64, u64), r: u64) -> Option<(u64, u64)> {
    let w = walls.iter().find(|w| inside(w, p, now.0, now.1, r))?;
    match last {
        Some(l) if !inside(w, p, l.0, l.1, r) => {
            let step = (now.0 as f64 - l.0 as f64).hypot(now.1 as f64 - l.1 as f64);
            if step >= sk(DASH_STEP) {
                return Some(l);
            }
            let s = slide(w, p, l, now, r);
            Some(if walls.iter().any(|v| inside(v, p, s.0, s.1, r)) { l } else { s })
        }
        _ => Some((push_out(w, p, r), now.1)),
    }
}

/// 这些 buff 里无视地形的那个（`ignore_wall`）的名字：英雄联盟里英雄造的墙也是地形，斯卡纳的以绪塔尔冲击、凯隐的掠影步这类
/// 无视地形的位移穿得过去（2026-11-12，用户：「我们的蝎子能穿墙吗」「不能的话就改 联盟的可以穿墙」）。
pub fn ghost_of(buffs: impl IntoIterator<Item = BuffV1>) -> Option<String> {
    buffs.into_iter().find(|b| b.ignore_wall).map(|b| b.name().to_string())
}

/// 走进墙 `w` 的一步（`l` -> `now`）贴着墙滑到哪：这一步顺着墙面的那一份照走，进墙的那一份只走到墙面，不会停在墙里。
/// 从长边进来（上一 tick 在墙的左右）x 停在那一边的墙面、y 照走（顺着墙的方向）；从两头进来（上一 tick 在墙头外、左右在墙的
/// 宽度里）y 停在那一头、x 照走；从墙角进来取离 `now` 近的那个。正对着墙走的就停在墙面上。
pub fn slide(w: &Wall, p: &Params, l: (u64, u64), now: (u64, u64), r: u64) -> (u64, u64) {
    let (hx, hy) = (p.w_w / 2 + r, p.w_h / 2 + r);
    let side = (if l.0 < w.x { w.x.saturating_sub(hx + 1) } else { w.x + hx + 1 }, now.1);
    let end = (now.0, if l.1 < w.y { w.y.saturating_sub(hy + 1) } else { w.y + hy + 1 });
    match (l.0.abs_diff(w.x) >= hx, l.1.abs_diff(w.y) >= hy) {
        (true, false) => side,
        (false, true) => end,
        _ if now.0.abs_diff(side.0) <= now.1.abs_diff(end.1) => side,
        _ => end,
    }
}

/// 立墙那一 tick 的墙心：她的投射物按位置（200 以内算一处）数个数，比上一 tick 多出来的那些位置里（离她 `NEAR_ME`
/// 以外），多出来最多的；一样多取离她远的。0.1.0 只认「上一 tick 那里一个都没有」的位置，可墙立在 Q 的炸点上，
/// 炸点上一 tick 就有 Q 挂的延时（2 tick 后立墙的那个），墙的两个区域就被当成旧的：游戏日志里六成的墙没立起来
/// （`WALL?` 约 950 次，`WALL` 约 550 次）。0.1.3：`prev` 是 `w_cd` 出现前一 tick 的，`now` 可以是之后 `WALL_LOOK` tick 里的
/// 任何一 tick（0.1.2 只在 `w_cd` 出现那一 tick 找，还有约三分之一没找到：区域可能晚一 tick 才列出来）；多出来的位置里
/// 只认至少两个叠在一处的（墙的 `w_out` 和 `w_mark` 一起出现；普攻、冰锥只有一个，墙还没列出来时不会被当成墙），
/// 先取那里投射物最多的，再取多出来最多的，再取离她远的。
pub fn wall_centre(prev: &[(u64, u64)], now: &[(u64, u64)], me: (u64, u64)) -> Option<(u64, u64)> {
    let near = |a: (u64, u64), b: (u64, u64)| a.0.abs_diff(b.0) < 200 && a.1.abs_diff(b.1) < 200;
    let from_me = |q: (u64, u64)| q.0.abs_diff(me.0).max(q.1.abs_diff(me.1));
    let mut best: Option<((u64, u64), (usize, usize, u64))> = None;
    for &q in now.iter().filter(|&&q| from_me(q) > sk(NEAR_ME)) {
        let more = now.iter().filter(|&&o| near(o, q)).count();
        let before = prev.iter().filter(|&&o| near(o, q)).count();
        if more <= before || more < 2 {
            continue;
        }
        let key = (more, more - before, from_me(q));
        if best.is_none_or(|(_, b)| key > b) {
            best = Some((q, key));
        }
    }
    best.map(|(q, _)| q)
}

/// 名字是不是本包的「不死」（别的「不死」在身上时不触发蛋）。
pub fn ours(name: &str) -> bool {
    name == sn("p_guard")
}

pub fn other_undying(names_undying: &[(String, bool)]) -> bool {
    names_undying.iter().any(|(name, undying)| *undying && !ours(name))
}

/// 蛋的控制里她身上缺了哪几种（`on`：她身上还剩 tick 的控制的种类码）：被净化掉、或者一开始就没挂上，补挂剩下的时间。
pub fn egg_cc_missing(on: &[u32]) -> Vec<CcKindV1> {
    EGG_CC.iter().copied().filter(|k| !on.contains(&k.code())).collect()
}

/// 蛋这一 tick 该在哪（`last`：上一 tick 的位置，`rooted`：身上有定身）：定身挂不上（免控）时走路的放回上一 tick 的位置，
/// 被击退、拉扯这种一 tick 走了 `DASH_STEP` 以上的照走（英雄联盟的蛋也会被位移）。
pub fn egg_hold(last: (u64, u64), now: (u64, u64), rooted: bool) -> Option<(u64, u64)> {
    let step = (now.0 as f64 - last.0 as f64).hypot(now.1 as f64 - last.1 as f64);
    (!rooted && step > 0.0 && step < sk(DASH_STEP)).then_some(last)
}

/// 蛋的形态 `egg_on`（0.1.8 起本包自己挂，`left` tick）：显示钩子（`view.rs`）看到它就把她站着、挨打的画面换成蛋，护甲、魔抗
/// 降低 `egg_def`（数据的 `egg_on` 一样：数据的守望看到 `egg_go` 时 `refresh` 换掉它，不会叠两份）。用户 11-11 的动图：
/// 致命伤被接住、血回满、禁普攻和技能都有了，可数据的守望没接上（它在这条命第一次普攻或 R 时才开始），没有缩进蛋的动作、
/// 没有 `egg_on`，她一直是鸟的样子、满血走开。
pub fn egg_form(p: &Params, left: usize) -> BuffV1 {
    let mut b = BuffV1::timed(FORM, left);
    b.defence = -p.egg_def;
    b.magic_resistance = -p.egg_def;
    b
}

// ===================== 被动 =====================

fn buffs(sim: &StableSim<'_>, id: usize) -> Vec<BuffV1> {
    sim.get_entity(id).map_or_else(Vec::new, |e| (0..e.buff_count()).filter_map(|i| e.buff_at(i)).collect())
}

fn has(sim: &StableSim<'_>, id: usize, name: &str) -> bool {
    buffs(sim, id).iter().any(|b| b.name() == name)
}

/// What the copy's watch shows and plays when she curls up (`egg_go`) and when she hatches (`egg_hatch`): (the view
/// effect, the sounds). The watch starts with a life's first attack or ability and raises `init`; in a life without it
/// (and in the copies old career saves keep, whose Q and E do not start it) the add-on plays them itself (0.1.9).
pub const EGG_SHOW: (&str, [&str; 1]) = ("p_egg_in", ["p_egg"]);
pub const HATCH_SHOW: (&str, [&str; 2]) = ("p_hatch", ["p_hatch", "vo_p"]);

/// Plays `show` on her unless the copy's watch runs in this life (it plays the same by itself).
fn show(sim: &mut StableSim<'_>, me: usize, show: (&str, &[&str])) -> bool {
    if has(sim, me, &sn("init")) {
        return false;
    }
    let at = InputTargetV1::target(me);
    sim.play_view_effect(&sn(show.0), me, &at, 0, 0, 0);
    for s in show.1 {
        sim.play_sfx(&sn(s), me, &at);
    }
    true
}

#[derive(Clone, Default)]
struct DeadWalls {
    p: Params,
    me: usize,
    walls: Vec<Wall>,
    last_pos: HashMap<usize, (u64, u64)>,
    held: Vec<(Wall, HashMap<usize, (usize, bool)>)>,
}

const DEAD_CAP: usize = 64;
static NEXT_DEAD: AtomicU64 = AtomicU64::new(1);
static DEAD: LazyLock<Mutex<HashMap<u64, DeadWalls>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn note_wall(held: &mut Vec<(Wall, HashMap<usize, (usize, bool)>)>, w: Wall, id: usize, champion: bool) -> bool {
    let i = match held.iter().position(|(v, _)| *v == w) {
        Some(i) => i,
        None => {
            held.push((w, HashMap::new()));
            held.len() - 1
        }
    };
    let (ticks, _) = held[i].1.entry(id).or_insert((0, champion));
    *ticks += 1;
    *ticks == 1
}

fn settle_wall(sim: &StableSim<'_>, me: usize, held: &mut Vec<(Wall, HashMap<usize, (usize, bool)>)>, w: Wall) {
    let Some(i) = held.iter().position(|(v, _)| *v == w) else { return };
    let (_, units) = held.swap_remove(i);
    let ticks: usize = units.values().map(|&(t, _)| t).sum();
    let longest = units.values().map(|&(t, _)| t).max().unwrap_or(0);
    let champions = units.values().filter(|&&(_, c)| c).count();
    if let Some(k) = tally(sim, "held") {
        wlog(format!("{} HELD by the wall at ({}, {}): {} units ({champions} champions), {ticks} ticks in all, the longest {longest} #{k}",
                     head(sim, me), w.x, w.y, units.len()));
    }
}

fn block_walls(
    sim: &mut StableSim<'_>,
    me: usize,
    p: &Params,
    now: usize,
    walls: &mut Vec<Wall>,
    last_pos: &mut HashMap<usize, (u64, u64)>,
    held: &mut Vec<(Wall, HashMap<usize, (usize, bool)>)>,
) {
    let w_t = p.w_t;
    let fallen: Vec<Wall> = walls.iter().filter(|w| now >= w.from + w_t).copied().collect();
    walls.retain(|w| now < w.from + w_t);
    for w in fallen {
        settle_wall(sim, me, held, w);
    }
    if walls.is_empty() {
        last_pos.clear();
        return;
    }
    let mut moves = Vec::new();
    let mut seen = HashMap::new();
    for i in 0..sim.entity_count() {
        let Some(e) = sim.entity_at(i) else { continue };
        if !e.is_alive() {
            continue;
        }
        let champion = match e.kind() {
            Some(EntityKindV1::Champion) => true,
            Some(EntityKindV1::Minion | EntityKindV1::Jungle | EntityKindV1::Summon) => false,
            _ => continue,
        };
        let id = e.id();
        let now_pos = e.pos();
        let r = match e.radius() as u64 { 0 => BODY, r => r };
        let last = last_pos.get(&id).copied();
        if let Some(buff) = ghost_of((0..e.buff_count()).filter_map(|i| e.buff_at(i))) {
            let was_out = last.is_none_or(|l| walls.iter().all(|w| !inside(w, p, l.0, l.1, r)));
            let into = walls.iter().copied().find(|w| inside(w, p, now_pos.0, now_pos.1, r));
            if let Some(w) = into.filter(|_| was_out) {
                if let Some(k) = tally(sim, "through") {
                    wlog(format!("{} THROUGH #{k}: {} ignores terrain ({buff}) - walks through the wall at ({}, {})",
                                 head(sim, me), who(sim, id), w.x, w.y));
                }
            }
            seen.insert(id, now_pos);
            continue;
        }
        let at = match hold(walls, p, last, now_pos, r) {
            Some(q) => {
                let wall = walls.iter().copied().find(|w| inside(w, p, now_pos.0, now_pos.1, r));
                let was_out = last.is_some_and(|l| walls.iter().all(|w| !inside(w, p, l.0, l.1, r)));
                moves.push((id, q, was_out, wall, champion));
                q
            }
            None => now_pos,
        };
        seen.insert(id, at);
    }
    for (id, (x, y), was_out, wall, champion) in moves {
        sim.entity_set_pos(id, x, y);
        if !wall.is_some_and(|w| note_wall(held, w, id, champion)) {
            continue;
        }
        if let Some(k) = tally(sim, if was_out { "hold" } else { "push" }) {
            wlog(format!("{} {} #{k}: {} kept out of the wall at ({x}, {y})", head(sim, me),
                         if was_out { "HOLD" } else { "PUSH" }, who(sim, id)));
        }
    }
    *last_pos = seen;
}

struct PulseFx;

impl StableEffectType for PulseFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        let id = input.x;
        let Some(mut d) = DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) else { return };
        let now = sim.tick();
        block_walls(sim, d.me, &d.p, now, &mut d.walls, &mut d.last_pos, &mut d.held);
        if !d.walls.is_empty() {
            let mut map = DEAD.lock().unwrap_or_else(|e| e.into_inner());
            if map.len() >= DEAD_CAP {
                if let Some(&old) = map.keys().min() {
                    map.remove(&old);
                }
            }
            map.insert(id, d);
            drop(map);
            let _ = sim.queue_effect(&format!("{ID}:pulse"), AttackTypeV1::Skill, caster, &InputTargetV1::pos(id, 0), 1);
        }
    }
}

#[derive(Clone, Default)]
struct Rebirth {
    p: Params,
    me: usize,
    /// 蛋下一次能用的 tick（跨命保留）。
    egg_ready_at: usize,
    /// 蛋开始的 tick（不在蛋里时 None）。
    egg: Option<usize>,
    /// 蛋立在哪、上一 tick 在哪（只有被击退才会动）。
    egg_at: (u64, u64),
    egg_last: (u64, u64),
    next_guard: usize,
    /// 这条命里见过她 1 血以上（0.6.4 开局第 0 tick 读到的血量是 0，那不是致命伤）。
    alive_seen: bool,
    /// 上一 tick 她身上有没有 `w_cd`、她的投射物在哪。
    had_w_cd: bool,
    prev_proj: Vec<(u64, u64)>,
    /// `w_cd` 刚出现、墙心还没找到：出现的 tick 和那之前一 tick 她的投射物。
    rising: Option<(usize, Vec<(u64, u64)>)>,
    walls: Vec<Wall>,
    /// 墙立着时每个单位上一 tick 的位置。
    last_pos: HashMap<usize, (u64, u64)>,
    /// 每面墙挡过谁：单位编号 -> (挡了几 tick, 是不是英雄)；墙倒了记一行 `HELD`。
    held: Vec<(Wall, HashMap<usize, (usize, bool)>)>,
    /// 阵亡后交给 `PulseFx` 继续维持的冰墙编号。
    dead_id: Option<u64>,
}

impl Rebirth {
    fn guard(&mut self, sim: &mut StableSim<'_>, me: usize, now: usize) {
        if now < self.next_guard {
            return;
        }
        let mut g = BuffV1::timed(&sn("p_guard"), GUARD_T);
        g.undying = true;
        sim.entity_remove_buff(me, &sn("p_guard"));
        sim.add_buff(me, &g);
        self.next_guard = now + GUARD_EVERY;
    }

    fn curl(&mut self, sim: &mut StableSim<'_>, me: usize, now: usize) {
        let (max, at) = sim.get_entity(me).map_or((0, (0, 0)), |e| (e.hp().1, e.pos()));
        self.egg = Some(now);
        self.egg_at = at;
        self.egg_last = at;
        self.egg_ready_at = now + self.p.egg_cd;
        sim.entity_remove_buff(me, &sn("p_guard"));
        sim.entity_set_hp(me, max);
        sim.add_buff(me, &BuffV1::timed(&sn("egg_go"), FLAG_T));
        // the egg's form and its armour / MR drop from here, not only from the data's watch (0.1.8)
        sim.entity_remove_buff(me, FORM);
        sim.add_buff(me, &egg_form(&self.p, self.p.egg_t));
        for k in EGG_CC {
            sim.apply_cc(me, &CcV1::of_kind(k, self.p.egg_t as u64));
        }
        // the screen's sim: the display hook draws the egg from here by the screen clock (0.1.9)
        note_egg(sim, me, now, now + self.p.egg_t);
        let own = show(sim, me, (EGG_SHOW.0, &EGG_SHOW.1));
        if let Some(k) = tally(sim, "egg") {
            wlog(format!("{} EGG #{k}: lethal damage caught at 1 hp, the egg holds {max} hp for {} ticks, rooted at ({}, {}), \
                          armour / MR -{}", head(sim, me), self.p.egg_t, at.0, at.1, self.p.egg_def));
            wlog(format!("{}   its sound and picture by {}", head(sim, me),
                         if own { "the add-on (the copy's watch is not running in this life)" } else { "the copy's watch" }));
        }
    }

    /// 蛋里的每一 tick：蛋的控制被净化掉了就补挂剩下的时间；定身挂不上（免控）时走路的放回原处。
    fn hold_egg(&mut self, sim: &mut StableSim<'_>, me: usize, left: usize) {
        let Some(e) = sim.get_entity(me) else { return };
        let now_at = e.pos();
        let on: Vec<u32> = (0..e.cc_count()).filter_map(|i| e.cc_at(i)).filter(|c| c.tick > 0).map(|c| c.kind).collect();
        let formed = e.any_buff(|b| b.name() == FORM);
        let missing = egg_cc_missing(&on);
        // the form gone before the hatch (removed by someone, or the data's own one ran out): back on for what is left
        if !formed {
            sim.add_buff(me, &egg_form(&self.p, left));
            if let Some(n) = tally(sim, "egg form") {
                wlog(format!("{} EGG FORM #{n}: {FORM} gone with {left} ticks of the egg left - put back", head(sim, me)));
            }
        }
        for &k in &missing {
            sim.apply_cc(me, &CcV1::of_kind(k, left as u64));
        }
        if !missing.is_empty() {
            if let Some(n) = tally(sim, "egg cc") {
                wlog(format!("{} EGG CC #{n}: {missing:?} gone with {left} ticks of the egg left (cleansed?) - put back",
                             head(sim, me)));
            }
        }
        // after putting it back: a root the engine refused (cc immune) is not there
        let rooted = sim.get_entity(me).is_some_and(|e| {
            (0..e.cc_count()).filter_map(|i| e.cc_at(i)).any(|c| c.tick > 0 && c.kind == CcKindV1::Bind.code())
        });
        match egg_hold(self.egg_last, now_at, rooted) {
            Some(back) => {
                sim.entity_set_pos(me, back.0, back.1);
                if let Some(n) = tally(sim, "egg walk") {
                    wlog(format!("{} EGG WALK #{n}: no root on the egg (cc immune?) - kept at ({}, {})", head(sim, me),
                                 back.0, back.1));
                }
            }
            None => self.egg_last = now_at,
        }
    }

    fn hatch(&mut self, sim: &mut StableSim<'_>, me: usize) {
        self.egg = None;
        // the data's watch plays the hatch on `egg_hatch` (and clears its own flags); the form ends here either way
        sim.entity_remove_buff(me, FORM);
        sim.add_buff(me, &BuffV1::timed(&sn("egg_hatch"), FLAG_T));
        note_end(sim, me, true);
        show(sim, me, (HATCH_SHOW.0, &HATCH_SHOW.1));
        if let Some(k) = tally(sim, "hatch") {
            let (hp, max, at) = sim.get_entity(me).map_or((0, 0, (0, 0)), |e| (e.hp().0, e.hp().1, e.pos()));
            let moved = (at.0 as f64 - self.egg_at.0 as f64).hypot(at.1 as f64 - self.egg_at.1 as f64);
            wlog(format!("{} HATCH #{k}: reborn with the egg's {hp} / {max} hp ({}%), {moved:.0} from where the egg rose",
                         head(sim, me), hp * 100 / max.max(1)));
        }
    }

    /// 新立的墙：`w_cd` 刚出现的这一 tick，她新放出的区域的位置。
    fn watch_walls(&mut self, sim: &mut StableSim<'_>, me: usize, now: usize) {
        let mine: Vec<(u64, u64)> = (0..sim.projectile_count())
            .filter_map(|i| sim.projectile_at(i))
            .filter(|q| q.caster_id == me && !q.is_end)
            .map(|q| (q.x, q.y))
            .collect();
        let w_cd = has(sim, me, &sn("w_cd"));
        if w_cd && !self.had_w_cd {
            self.rising = Some((now, self.prev_proj.clone()));
        }
        if let Some((from, base)) = self.rising.take() {
            let me_pos = sim.get_entity(me).map_or((0, 0), |e| e.pos());
            match wall_centre(&base, &mine, me_pos) {
                Some((x, y)) => {
                    self.walls.push(Wall { x, y, from, left: me_pos.0 < x });
                    if let Some(k) = counted("wall") {
                        wlog(format!("{} WALL #{k}: at ({x}, {y}), {} ticks (found {} tick(s) after w_cd)",
                                     head(sim, me), self.p.w_t, now - from));
                    }
                }
                None if now >= from + WALL_LOOK => {
                    if let Some(k) = counted("wall_lost") {
                        wlog(format!("{} WALL? #{k}: w_cd rose at t={from} but no new zone of hers in {WALL_LOOK} ticks                                       ({} of her projectiles before, {} now)", head(sim, me), base.len(), mine.len()));
                    }
                }
                None => self.rising = Some((from, base)),
            }
        }
        self.had_w_cd = w_cd;
        self.prev_proj = mine;
    }

    #[cfg(test)]
    fn note(&mut self, w: Wall, id: usize, champion: bool) -> bool {
        note_wall(&mut self.held, w, id, champion)
    }

    /// 墙立着时：每个单位进墙就挡在外面（`hold`）。
    fn block(&mut self, sim: &mut StableSim<'_>, now: usize) {
        block_walls(sim, self.me, &self.p, now, &mut self.walls, &mut self.last_pos, &mut self.held);
    }
}

impl StablePassive for Rebirth {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        self.me = me;
        self.egg = None;
        self.next_guard = 0;
        self.alive_seen = false;
        self.had_w_cd = false;
        self.prev_proj.clear();
        self.rising = None;
        self.last_pos.clear();
        if let Some(id) = self.dead_id.take() {
            if let Some(d) = DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) {
                self.walls = d.walls;
                self.last_pos = d.last_pos;
                self.held = d.held;
            }
        }
        let team = sim.get_entity(me).map_or(0, |e| e.team());
        #[cfg(windows)]
        if let Some((m, s)) = screen_of(sim) {
            view::note_view(m, s);
        }
        if let Some(k) = counted("spawn") {
            wlog(format!("{} SPAWN #{k}: the add-on's Anivia (player {player}, team {team}), {:?}, egg ready at t={}",
                         head(sim, me), self.p, self.egg_ready_at));
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, me: usize) {
        let now = sim.tick();
        let alive = sim.get_entity(me).is_some_and(|e| e.is_alive());
        if alive {
            self.watch_walls(sim, me, now);
        }
        self.block(sim, now);
        if !alive {
            return;
        }
        let (hp, _) = sim.get_entity(me).map_or((0, 0), |e| e.hp());
        if let Some(t0) = self.egg {
            if now >= t0 + self.p.egg_t {
                self.hatch(sim, me);
            } else {
                self.hold_egg(sim, me, t0 + self.p.egg_t - now);
            }
            return;
        }
        if hp > 1 {
            self.alive_seen = true;
        }
        if now < self.egg_ready_at {
            return;
        }
        self.guard(sim, me, now);
        if hp <= 1 && self.alive_seen {
            let list: Vec<(String, bool)> = buffs(sim, me).iter().map(|b| (b.name().to_string(), b.undying)).collect();
            if !other_undying(&list) {
                self.curl(sim, me, now);
            }
        }
    }

    /// E 的一下打在带冰冻的英雄身上：翻倍。
    fn on_attack(&mut self, sim: &mut StableSim<'_>, _: usize, me: usize, target: usize, damage: &mut usize) {
        if *damage == 0 || !has(sim, me, &sn("e_now")) || !has(sim, target, &sn("iced")) {
            return;
        }
        *damage *= 2;
        if let Some(k) = counted("iced") {
            wlog(format!("{} ICED #{k}: Frostbite doubled on {} ({})", head(sim, me), who(sim, target), *damage));
        }
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, _: usize) {
        if self.egg.take().is_some() {
            note_end(sim, self.me, false);
            if let Some(k) = counted("broken") {
                wlog(format!("{} BROKEN #{k}: the egg was broken - she is dead", head(sim, self.me)));
            }
        }
        if let Some(old) = self.dead_id.take() {
            DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&old);
        }
        if !self.walls.is_empty() {
            let id = NEXT_DEAD.fetch_add(1, Ordering::Relaxed);
            let d = DeadWalls {
                p: self.p,
                me: self.me,
                walls: std::mem::take(&mut self.walls),
                last_pos: std::mem::take(&mut self.last_pos),
                held: std::mem::take(&mut self.held),
            };
            let mut map = DEAD.lock().unwrap_or_else(|e| e.into_inner());
            if map.len() >= DEAD_CAP {
                if let Some(&old) = map.keys().min() {
                    map.remove(&old);
                }
            }
            map.insert(id, d);
            drop(map);
            self.dead_id = Some(id);
            let _ = sim.queue_effect(&format!("{ID}:pulse"), AttackTypeV1::Skill, self.me, &InputTargetV1::pos(id, 0), 1);
        }
    }
}

// ===================== 注册 =====================

pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (Anivia: Rebirth's egg, a real Crystallize wall, Frostbite doubled on Iced) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_effect(format!("{ID}:pulse"), PulseFx);
    module.add_native_passive(format!("{ID}:rebirth"), Rebirth::default());
    #[cfg(windows)]
    {
        let known = view::set_game(v.major, v.minor, v.patch);
        wlog(format!("FORM the egg's stun / airborne display timers and the animation clock: {}",
                     if known { "cleared / restarted by the hook (fields read from game 0.7.2's, 0.7.3's, 0.7.4's, 0.8.0's and 0.8.1's code)" }
                     else { "left alone on this game version (checked on 0.7.2, 0.7.3, 0.7.4, 0.8.0 and 0.8.1 only): a stunned egg shows the bird's hit pose" }));
        view::install_once();
    }
    host.log(LogLevel::Info, "league_anivia loaded (Rebirth's egg, a real wall, Frostbite on Iced).");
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

    #[test]
    fn params_from_the_kit() {
        let q = parse_params(r#"{"egg_cd":14400,"egg_def":20,"egg_t":360,"ice_t":180,"w_h":50000,"w_t":300,"w_w":8000}"#);
        assert_eq!(q, Params::default());
        // the copy's own params, as make_override.py writes them
        let copy = include_str!("../override/league_anivia.data_champion");
        let at = copy.find("\"params\"").expect("passive params in the copy");
        let body = &copy[at..];
        let params = &body[body.find('{').unwrap()..=body.find('}').unwrap()];
        assert_eq!(parse_params(params), Params::default(), "the copy's passive params: {params}");
    }

    #[test]
    fn the_add_on_plays_what_the_copys_watch_plays() {
        // the names the add-on plays itself in a life without the watch are the copy's own (its view effects, its sounds),
        // and the watch's flag is the one all four of the copy's actions raise
        let copy: String = include_str!("../override/league_anivia.data_champion").split_whitespace().collect();
        for view in [EGG_SHOW.0, HATCH_SHOW.0] {
            assert!(copy.contains(&format!("\"type\":\"CasterViewEffect\",\"name\":\"{}\"", sn(view))), "{view}");
        }
        for sfx in EGG_SHOW.1.iter().chain(&HATCH_SHOW.1) {
            assert!(copy.contains(&format!("\"type\":\"Sfx\",\"name\":\"{}\"", sn(sfx))), "{sfx}");
        }
        let init = format!("\"type\":\"SwitchByBuff\",\"buff_name\":\"{}\"", sn("init"));
        assert_eq!(copy.matches(&init).count(), 4, "attack, Q, E and R each start the watch once a life");
    }

    #[test]
    fn the_add_on_puts_the_egg_on_itself() {
        // the display hook draws the egg from this buff, and the armour / MR drop is the data's egg_def
        let b = egg_form(&p(), 360);
        assert_eq!(b.name(), FORM);
        assert_eq!((b.defence, b.magic_resistance), (-20, -20));
        assert_eq!(BuffDurationV1::from_code(b.duration_kind), Some(BuffDurationV1::Time));
    }

    #[test]
    fn units_stay_out_of_the_wall() {
        // a unit of radius 6000 is in this wall within x 490000..510000, y 369000..431000
        let w = [Wall { x: 500000, y: 400000, from: 0, left: true }];
        let out = |q: (u64, u64)| !inside(&w[0], &p(), q.0, q.1, 6000);
        // dashing in from the left (3000 in a tick): back to where it was; from the right the same
        assert_eq!(hold(&w, &p(), Some((488000, 400000)), (491000, 400000), 6000), Some((488000, 400000)));
        assert_eq!(hold(&w, &p(), Some((512000, 410000)), (509000, 410000), 6000), Some((512000, 410000)));
        // walking straight at it: up to its face, no further
        assert_eq!(hold(&w, &p(), Some((489500, 400000)), (490500, 400000), 6000), Some((489999, 400000)));
        // walking in at a slant: at its face, on along it by the step's own part along it
        assert_eq!(hold(&w, &p(), Some((489500, 400000)), (490200, 400700), 6000), Some((489999, 400700)));
        assert_eq!(hold(&w, &p(), Some((510500, 400000)), (509800, 399300), 6000), Some((510001, 399300)));
        // into one of its ends (walking along it): stops at the end, on sideways
        assert_eq!(hold(&w, &p(), Some((500000, 431500)), (500500, 430500), 6000), Some((500500, 431001)));
        // at a corner: out of it either way, never farther than the step
        let q = hold(&w, &p(), Some((489500, 431500)), (490300, 430700), 6000).unwrap();
        assert!(out(q) && (q.0 as f64 - 489500.0).hypot(q.1 as f64 - 431500.0) <= 1132.0, "{q:?}");
        // walking on at a slant: it slides along the wall and gets past its end, never through it
        let mut at = (489000, 380000);
        for _ in 0..120 {
            let next = (at.0 + 700, at.1 + 700);
            at = hold(&w, &p(), Some(at), next, 6000).unwrap_or(next);
            assert!(out(at), "{at:?}");
        }
        assert!(at.0 > 510000, "still behind the wall at {at:?}");
        // past the wall's end: free
        assert_eq!(hold(&w, &p(), Some((495000, 440000)), (500000, 440000), 6000), None);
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
    fn a_wall_notes_each_unit_once() {
        let w = Wall { x: 500000, y: 400000, from: 0, left: true };
        let later = Wall { from: 900, ..w };
        let mut r = Rebirth::default();
        assert!(r.note(w, 7, true));
        assert!(!r.note(w, 7, true));
        assert!(r.note(w, 8, false));
        assert!(r.note(later, 7, true), "another wall: a new line");
        assert_eq!(r.held.len(), 2);
        assert_eq!(r.held[0].1.get(&7), Some(&(2, true)));
    }

    #[test]
    fn presim_lines_are_capped_for_the_launch_and_the_match_on_screen_is_not() {
        let logged: Vec<usize> = (0..LOG_EVERY * 3).filter_map(|_| noted("test presim", false)).collect();
        assert_eq!(logged.len(), LOG_FIRST + 3);
        assert_eq!(logged[LOG_FIRST..], [LOG_EVERY, LOG_EVERY * 2, LOG_EVERY * 3]);
        assert!((0..LOG_EVERY * 2).all(|_| noted("test shown", true).is_some()));
    }

    #[test]
    fn on_the_wall_when_it_rises_pushed_to_her_side() {
        // she stands left of the wall: both out to the left, wherever they stood on it
        let w = [Wall { x: 500000, y: 400000, from: 0, left: true }];
        assert_eq!(hold(&w, &p(), None, (498000, 400000), 6000), Some((500000 - 10001, 400000)));
        assert_eq!(hold(&w, &p(), None, (503000, 400000), 6000), Some((500000 - 10001, 400000)));
        // she stands right of it: out to the right
        let w = [Wall { x: 500000, y: 400000, from: 0, left: false }];
        assert_eq!(hold(&w, &p(), None, (498000, 400000), 6000), Some((500000 + 10001, 400000)));
    }

    #[test]
    fn the_wall_is_the_new_zone_away_from_her() {
        let me = (300000, 400000);
        let prev = [(350000, 400000), (300500, 400000)];
        // a fresh bolt at her feet, the wall's two zones at the blast point, the old Q ball moved on
        let now = [(301000, 400000), (420000, 395000), (420000, 395000), (351600, 400000)];
        assert_eq!(wall_centre(&prev, &now, me), Some((420000, 395000)));
        assert_eq!(wall_centre(&prev, &[(301000, 400000)], me), None);
    }

    #[test]
    fn the_wall_on_the_blast_point_the_delay_stood_on() {
        // the tick before: Q's 2-tick delay stands on the blast point; now it is gone and the wall's two zones are there
        let me = (300000, 400000);
        let prev = [(420000, 395000)];
        let now = [(420000, 395000), (420000, 395000)];
        assert_eq!(wall_centre(&prev, &now, me), Some((420000, 395000)));
        // the delay still listed this tick too: one more than before is enough
        let now = [(420000, 395000), (420000, 395000), (420000, 395000)];
        assert_eq!(wall_centre(&prev, &now, me), Some((420000, 395000)));
        // a stunned melee champion right next to her: the wall 15000 away still counts, a new bolt at her feet loses
        let prev = [(315000, 400000)];
        let now = [(301000, 400000), (315000, 400000), (315000, 400000)];
        assert_eq!(wall_centre(&prev, &now, me), Some((315000, 400000)));
        // nothing new: no wall
        assert_eq!(wall_centre(&prev, &[(315000, 400000)], me), None);
    }

    #[test]
    fn a_tick_later_the_wall_beats_a_new_bolt() {
        // the snapshot before w_cd rose; a tick later the wall's two zones and a bolt already flying away from her
        let me = (300000, 400000);
        let prev = [(420000, 395000)];
        let now = [(470000, 400000), (420000, 395000), (420000, 395000)];
        assert_eq!(wall_centre(&prev, &now, me), Some((420000, 395000)));
        // the zones not listed yet, only the bolt new: no wall yet (look again next tick)
        assert_eq!(wall_centre(&prev, &[(470000, 400000)], me), None);
    }

    #[test]
    fn only_someone_elses_undying_holds_the_egg_back() {
        assert!(!other_undying(&[("league_anivia_p_guard".to_string(), true)]));
        assert!(other_undying(&[("league_zilean_r_rune".to_string(), true)]));
    }

    #[test]
    fn the_egg_cannot_move_attack_or_cast() {
        // League: unable to act. 0.1.6 had only the attack and the skills blocked: the AI walked the egg away
        assert!(EGG_CC.contains(&CcKindV1::Bind), "rooted");
        assert!(EGG_CC.contains(&CcKindV1::BlockAttack) && EGG_CC.contains(&CcKindV1::BlockSkill));
        let all: Vec<u32> = EGG_CC.iter().map(|k| k.code()).collect();
        assert!(egg_cc_missing(&all).is_empty());
        // a cleanse took the root: only the root is put back
        let no_root: Vec<u32> = all.iter().copied().filter(|&c| c != CcKindV1::Bind.code()).collect();
        assert_eq!(egg_cc_missing(&no_root), vec![CcKindV1::Bind]);
        // someone else's stun on her does not count as the egg's root
        assert_eq!(egg_cc_missing(&[CcKindV1::Stun.code()]).len(), 3);
    }

    #[test]
    fn an_unrooted_egg_stays_put_but_can_be_knocked_away() {
        let at = (500_000, 400_000);
        // rooted: whatever moved it (a knock-back) stands
        assert_eq!(egg_hold(at, (500_900, 400_000), true), None);
        // no root (cc immune): a walking step goes back
        assert_eq!(egg_hold(at, (500_900, 400_300), false), Some(at));
        // a knock-back (a big step in one tick) is not undone
        assert_eq!(egg_hold(at, (505_000, 400_000), false), None);
        // standing still: nothing to do
        assert_eq!(egg_hold(at, at, false), None);
    }
}
