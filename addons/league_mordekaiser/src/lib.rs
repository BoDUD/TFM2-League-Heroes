//! 莫德凯撒附加包（用户选了「要附加包 league_mordekaiser」）：主包数据做不到的两件事。
//!
//! `mod.override_info` 把主包的莫德凯撒换成 `override/` 里的副本（tools/kit/build_mordekaiser.py 的 native=1）：数据和
//! 主包一样，只是
//! - 被动挂本包的 `league_mordekaiser:revenant`（参数在英雄数据的 `passive.params` 里）；黑暗起兮仍在数据里；
//! - R 出手那一 tick 调本包的 `league_mordekaiser:realm`，不再用数据里的固定数值诅咒 / 嘲讽 / 拴绳 / 击杀判定；
//! - W 调本包的 `league_mordekaiser:indestructible`，不再给固定数值的护盾。
//!
//! - **轮回绝境**（用户：「R做不了独特空间吗？」，选了「放逐两人 + 附加包算单挑」，「嘲讽不做」）：射程 `R_RANGE` 里挑攻击
//!   + 法强最高的敌方英雄（英雄联盟里玩家都把大招给对面的核心）；按他此刻的面板真偷 `R_STEAL`%：攻击、法强、护甲、魔抗、
//!   最大生命（他身上 `league_mordekaiser_r_curse` 减，莫德身上 `league_mordekaiser_r_steal` 加，`R_T` tick）。两人都被放逐
//!   `R_T` tick（`entity_banish`：谁也选不中、看不见，原地留一个 `league_mordekaiser_r_realm` 漩涡），在「领域」里单挑：
//!   被动每 tick 看，谁的攻击间隔到了谁出手（`deal_damage` 走引擎自己的伤害流程：护甲魔抗、击杀、统计）。莫德：攻击 +
//!   `A_AP`% 法强，外加满层黑暗起兮的光环（每 `P_PER` tick `P_DMG` + `P_AP`% 法强 + `P_HP`% 最大生命）；对方：攻击 +
//!   `FOE_AP`% 法强（代替他的技能）。对方死在领域里：莫德回复 `kill` + `kill_ap`% 法强，偷来的属性再留 `keep` tick（英雄联盟：
//!   留到对方复活），莫德提前出来；莫德先死：对方提前出来。
//! - **不坏之身**：英雄联盟的护盾来自打出的伤害（`w_dealt`%，打小兵野怪只算 `MINION`%）和受到的伤害（`w_taken`%），最多
//!   最大生命的 `w_cap`%，脱战 `DECAY_AFTER` tick 后慢慢掉。被动在每次命中 / 受伤时攒，W 放出时整份变成护盾（至少最大生命
//!   的 `W_BASE`%，持续 `w_t`），`w_heal_at` tick 后按护盾还剩多少回复 `w_heal`%。
//!
//!
//! 0.1.1（2026-10-19，日志：每次「R WON」后 `R OUT: league_mordekaiser STILL BANISHED`，今天 95 次 + 上一次 43 次，对手
//! 提前出来却是 0 tick）：游戏 0.6.4 解不开他自己身上那份带漩涡的 `R_T` tick 放逐——赢了以后他还隐身、选不中，直到 7 秒
//! 满。现在他的放逐不带画面、一次只给 `R_STEP` tick，单挑还在就每 `R_RENEW` tick 续上（最后一段截到领域结束）；漩涡
//! `league_mordekaiser_r_realm` 单独播在他出手的地方。提前结束时他最多再放逐 `R_STEP` tick。对方的放逐照旧一次给满
//! （他先死时对方 0 tick 就出来了）。
//!
//! 数字：参数从英雄数据来；R / W 的效果在被动之外运行，用到的数字写在这里（`R_*`、`W_*`），`tests::the_numbers_match_the_kit`
//! 读主包的参数表核对。
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_mordekaiser.log`，每次启动游戏重写。

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

// 写死的技能距离在大地图版跟着乘 1.3
use game_places::skill_scale::sk;
use mod_api_stable::*;

pub mod duel;

const ID: &str = "league_mordekaiser";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_mordekaiser") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 主包莫德凯撒的名字（buff、画面都以它开头）。
fn mk(x: &str) -> String {
    format!("league_mordekaiser_{x}")
}

/// 主包在这一刻播的画面和声音（名字一样：`league_mordekaiser_<x>`），播在他身上。
fn show(sim: &mut StableSim<'_>, x: &str, me: usize) {
    let on = InputTargetV1::target(me);
    sim.play_view_effect(&mk(x), me, &on, 0, 0, 0);
    sim.play_sfx(&mk(x), me, &on);
}

// ===================== 数值（主包 build_mordekaiser.P） =====================

/// 大招：射程（r_range）、持续（r_t）、偷多少 %（r_steal）、嘲讽（r_taunt）。
pub const R_RANGE: f64 = 48_000.0;
pub const R_T: usize = 420;
/// One turn of the realm's vortex (`r_realm_loop`, 8 frames of 100 ms at 60 ticks a second). It is played again each
/// turn while the realm lasts (user 2026-10-23: 「出来后死亡领域还在显示？」 - the 7.2 s `r_realm` stayed after an early end).
pub const VORTEX_T: usize = 48;
/// 他自己的放逐一段多长、多久续一次（0.6.4 解不开一份长放逐，见文件开头 0.1.1）。
pub const R_STEP: usize = 24;
pub const R_RENEW: usize = 12;
pub const R_STEAL: usize = 10;
/// 领域里：莫德的普攻带 A_AP% 法强（a_ap），满层光环每 P_PER tick P_DMG + P_AP% 法强 + P_HP% 最大生命（p_per, p_dmg, p_ap,
/// p_hp）；对方每次出手带 FOE_AP% 法强（代替技能）；读不到攻击间隔时用 SWING。
pub const A_AP: usize = 40;
pub const P_PER: usize = 30;
pub const P_DMG: usize = 4;
pub const P_AP: usize = 15;
pub const P_HP: usize = 1;
pub const FOE_AP: usize = 40;
pub const SWING: usize = 60;
/// 两个身体的半径（射程算到身体边上）。
pub const BODY: f64 = 12_000.0;
/// W：护盾持续（w_t）、多久后按剩余护盾回血（w_heal_at）。
pub const W_T: usize = 180;
pub const W_HEAL_AT: usize = 150;
/// W 的护盾至少是最大生命的这么多 %（英雄联盟 5%）。
pub const W_BASE: usize = 5;
/// 打小兵、野怪只算这么多 %（英雄联盟 25%）。
pub const MINION: usize = 25;
/// 脱战多久后攒的护盾开始掉，每 tick 掉最大生命的 1/DECAY_DIV（约每秒 1%）。
pub const DECAY_AFTER: usize = 60;
pub const DECAY_DIV: f64 = 6_000.0;

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_MORDEKAISER_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_mordekaiser.log");
        }
    }
    PathBuf::from("league_mordekaiser.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn wlog(msg: impl AsRef<str>) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // the file stays open: opening and closing it for every line took 0.6 ms a line in game (the user: 「LOL mod让游戏掉帧
    // 很严重 加载很卡」, PR #242)
    let mut file = LOG_FILE.lock().unwrap_or_else(|e| e.into_inner());
    if file.is_none() {
        *file = OpenOptions::new().create(true).append(true).open(&*LOG_PATH).ok();
    }
    if let Some(f) = file.as_mut() {
        let _ = f.write_all(format!("{}
", msg.as_ref()).as_bytes());
    }
}

/// Lets go of the log file: each load starts a fresh one (renamed to .prev.log first).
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

fn who(sim: &StableSim<'_>, id: usize) -> String {
    sim.get_entity(id).and_then(|e| e.name()).map_or_else(|| format!("#{id}"), |n| format!("{n}#{id}"))
}

// ===================== 计算（单元测试用） =====================

pub fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// 偷走的数值：攻击、法强、护甲、魔抗、最大生命。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Steal {
    pub attack: i32,
    pub magic_power: i32,
    pub defence: i32,
    pub magic_resistance: i32,
    pub hp: i32,
}

/// `pct`% 的面板（向下取整，至少 0）。
pub fn steal_of(s: &StatV1, max_hp: usize, pct: usize) -> Steal {
    let f = |v: usize| (v * pct / 100) as i32;
    Steal { attack: f(s.attack), magic_power: f(s.magic_power), defence: f(s.defence),
            magic_resistance: f(s.magic_resistance), hp: f(max_hp) }
}

fn steal_buff(name: &str, ticks: usize, s: Steal, sign: i32) -> BuffV1 {
    let mut b = BuffV1::timed(name, ticks);
    b.attack = sign * s.attack;
    b.magic_power = sign * s.magic_power;
    b.defence = sign * s.defence;
    b.magic_resistance = sign * s.magic_resistance;
    b.hp = sign * s.hp;
    b
}

/// 大招挑谁：(id, 位置, 攻击 + 法强)；射程以内分最高的，同分取近的。None = 射程里没有。
pub fn pick_carry(me: (f64, f64), champs: &[(usize, (f64, f64), usize)], reach: f64) -> Option<usize> {
    let mut best: Option<(usize, usize, f64)> = None;
    for &(id, at, power) in champs {
        let d = dist(me, at);
        if d > reach {
            continue;
        }
        if best.is_none_or(|b| power > b.1 || (power == b.1 && d < b.2)) {
            best = Some((id, power, d));
        }
    }
    best.map(|b| b.0)
}

/// 攒护盾：打出 `dealt`（小兵野怪按 MINION%）、受到 `taken`，上限最大生命的 cap%。
pub fn gain(pot: f64, dealt: usize, minion: bool, taken: usize, p: &Params, max_hp: usize) -> f64 {
    let d = dealt as f64 * if minion { MINION as f64 / 100.0 } else { 1.0 } * p.w_dealt as f64 / 100.0;
    let t = taken as f64 * p.w_taken as f64 / 100.0;
    (pot + d + t).min(max_hp as f64 * p.w_cap as f64 / 100.0)
}

/// W 放出时的护盾：攒的，至少 W_BASE%，至多 cap%。
pub fn shield_of(pot: f64, max_hp: usize, cap: usize) -> usize {
    let lo = max_hp * W_BASE / 100;
    let hi = max_hp * cap / 100;
    (pot.round() as usize).clamp(lo, hi.max(lo))
}

// ===================== 参数 =====================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    pub kill: usize,
    pub kill_ap: usize,
    pub keep: usize,
    pub w_dealt: usize,
    pub w_taken: usize,
    pub w_cap: usize,
    pub w_heal: usize,
}

impl Default for Params {
    fn default() -> Self {
        Params { kill: 150, kill_ap: 50, keep: 900, w_dealt: 45, w_taken: 15, w_cap: 30, w_heal: 40 }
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
            "kill" => p.kill = v,
            "kill_ap" => p.kill_ap = v,
            "keep" => p.keep = v,
            "w_dealt" => p.w_dealt = v,
            "w_taken" => p.w_taken = v,
            "w_cap" => p.w_cap = v,
            "w_heal" => p.w_heal = v,
            _ => {}
        }
    }
    p
}

// ===================== 领域里看得见的单挑（0.2.0） =====================
//
// 用户 2026-12-09：「看得见的单挑：规则不变，别人照样碰不到他们。在漩涡那里把两人的样子画出来互相出手，动作和伤害跟着后台
// 的结算走，伤害改成接近他们真实技能的数值」。两人照旧都被放逐；漩涡左边播对手自己图集里的动作（附加包副本的
// league_mordekaiser_rp_<id>_<动作>，联盟包的英雄才有），右边播他自己翻过来的一份（rs_<动作>）。每一边上一段动作播完才接
// 下一段：冷却好的技能先放（duel.rs 里有伤害的），再是到点的普攻（播动作这段时间攒下的几下一起打），都没有就待机。

/// 傀儡站在漩涡中心左右各这么远（对手在左边朝右，他在右边朝左）：两人隔 36 个游戏像素，近战互砍够得着，身子不叠在一起
/// （0.2.0 的 7000 两人几乎叠成一个）。漩涡 0.2.1 起 112 宽（tools/art/morde_realm_ring.py），两人都站在圈里。
/// 不乘大地图的 1.3（sk）：傀儡是人的大小，普攻距离大地图也不放大，漩涡在大地图版里也不放大。
pub const GAP: u64 = 18_000;
/// 两边的技能第一次放的时候错开（tick）：冷却好的也不在第一 tick 一起放。
pub const FIRST: [usize; 3] = [30, 60, 90];
/// 没有傀儡（别的包、原版英雄）的那一边，动作按这么长算：待机、普攻、技能。
pub const NO_PUPPET: [u32; 3] = [60, 24, 30];

/// 一边：上一段动作播到哪一 tick、下一下普攻是哪一 tick、三个技能各自哪一 tick 冷却好。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side {
    pub free: usize,
    pub swing: usize,
    pub ready: [usize; 3],
}

/// 一段动作：待机、普攻（这一段打几下普攻的伤害）、第几个技能。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Idle,
    Attack(usize),
    Skill(usize),
}

/// 这一 tick 这一边该播哪段：上一段没播完就 None；有伤害（`hits`）又冷却好的技能先放；普攻到点了就打，从 `swing` 起每
/// `interval` 一下，攒了几下一起算；都没有就待机。
pub fn next_act(side: &Side, t: usize, interval: usize, hits: [bool; 3]) -> Option<Act> {
    if t < side.free {
        return None;
    }
    if let Some(i) = (0..3).find(|&i| hits[i] && t >= side.ready[i]) {
        return Some(Act::Skill(i));
    }
    if t >= side.swing {
        return Some(Act::Attack(1 + (t - side.swing) / interval.max(1)));
    }
    Some(Act::Idle)
}

/// 一个技能放一次打出去的 (物理, 魔法, 真实)：`ad` / `ap` 施法者的攻击力和法强，`my_max` / `its_max` 两人的最大生命。
pub fn slot_hit(sl: &duel::Slot, ad: usize, ap: usize, my_max: usize, its_max: usize) -> (usize, usize, usize) {
    let part = |p: &duel::Part, stat: usize| {
        p.base as usize + p.ratio as usize * stat / 100 + p.hp as usize * my_max / 100 + p.target_hp as usize * its_max / 100
    };
    (part(&sl.phys, ad), part(&sl.magic, ap), part(&sl.fixed, ad))
}

/// 单挑表里的这个英雄。
pub fn duelist(id: &str) -> Option<&'static duel::Duelist> {
    duel::DUELISTS.binary_search_by(|d| d.0.cmp(id)).ok().map(|i| &duel::DUELISTS[i])
}

/// 一个技能有没有伤害（没有伤害的不在单挑里放：盖伦 Q 那种强化普攻、德莱厄斯 E 的拉人）。
pub fn hits(sl: &duel::Slot) -> bool {
    [sl.phys, sl.magic, sl.fixed].iter().any(|p| p.base + p.ratio + p.hp + p.target_hp > 0)
}

/// 傀儡的特效名：他自己那份是 `rs_<动作>`（翻过来朝左），对手是 `rp_<id 去掉 league_>_<动作>`（附加包副本里登记的，
/// tools/kit/build_mordekaiser.py）。
pub fn puppet_look(him: bool, id: &str, act: Act) -> String {
    let name = match act {
        Act::Idle => "idle",
        Act::Attack(_) => "attack",
        Act::Skill(_) => "skill",
    };
    if him {
        mk(&format!("rs_{name}"))
    } else {
        mk(&format!("rp_{}_{name}", id.trim_start_matches("league_")))
    }
}

/// 领域里一边这一 tick 的动作（0.2.0）：轮到了就在漩涡旁边播傀儡、结算这段的伤害，记下这一边下一段的时间。`him`：他这
/// 一边（不然是对手）；`morde`：他（傀儡的特效登记在他的数据里，都由他来播）；`st` / `my_max`：出手这一方的面板和最大
/// 生命，`its_max`：挨打那一方的最大生命；`interval`：出手这一方的普攻间隔。
#[allow(clippy::too_many_arguments)]
fn duel_turn(sim: &mut StableSim<'_>, r: &mut Realm, him: bool, morde: usize, st: &StatV1, my_max: usize,
             its_max: usize, interval: usize) {
    let t = sim.tick();
    let (from, to) = if him { (morde, r.target) } else { (r.target, morde) };
    let row = if him { duelist(ID) } else { r.foe.and_then(duelist) };
    let mut side = if him { r.mine } else { r.theirs };
    // 他不放大招（他就在大招里）；对手三个技能都放；不在表里的只普攻
    let hit = row.map_or([false; 3], |d| [hits(&d.2[0]), hits(&d.2[1]), !him && hits(&d.2[2])]);
    let Some(act) = next_act(&side, t, interval, hit) else { return };
    let ticks = row.and_then(|d| d.1).unwrap_or(NO_PUPPET);
    let len = match act {
        Act::Idle => ticks[0],
        Act::Attack(_) => ticks[1],
        Act::Skill(_) => ticks[2],
    };
    // 他在右边朝左，对手在左边朝右（他自己的图集；联盟包的英雄才有傀儡，别的只结算）
    if him || row.is_some_and(|d| d.1.is_some()) {
        let x = if him { r.at.0 + GAP } else { r.at.0.saturating_sub(GAP) };
        let look = puppet_look(him, row.map_or("", |d| d.0), act);
        sim.play_view_effect(&look, morde, &InputTargetV1::pos(x, r.at.1), 0, 0, 0);
    }
    side.free = t + (len as usize).max(1);
    let alive = |sim: &StableSim<'_>| sim.get_entity(to).is_some_and(|e| e.is_alive());
    match act {
        Act::Idle => {}
        Act::Attack(n) => {
            // 他：攻击 + A_AP% 法强（黑暗起兮的普攻）；对手在表里只算攻击（技能另外放），不在表里照旧 + FOE_AP% 法强
            // 代替技能。播一段动作这些时间里攒下的几下一起打
            let ap = if him {
                st.magic_power * A_AP / 100
            } else if row.is_some() {
                0
            } else {
                st.magic_power * FOE_AP / 100
            };
            for _ in 0..n {
                if alive(sim) {
                    sim.deal_damage(from, to, st.attack, ap, AttackTypeV1::BaseAttack);
                }
            }
            side.swing += n * interval.max(1);
            if him {
                r.swings.0 += n;
            } else {
                r.swings.1 += n;
            }
        }
        Act::Skill(i) => {
            if let Some(d) = row {
                let (phys, magic, fixed) = slot_hit(&d.2[i], st.attack, st.magic_power, my_max, its_max);
                if phys + magic > 0 && alive(sim) {
                    sim.deal_damage(from, to, phys, magic, AttackTypeV1::Skill);
                }
                if fixed > 0 && alive(sim) {
                    sim.deal_damage_typed(from, to, fixed, DamageTypeV1::Fixed, AttackTypeV1::Skill);
                }
                side.ready[i] = t + d.2[i].cd as usize;
            }
            if him {
                r.casts.0 += 1;
            } else {
                r.casts.1 += 1;
            }
        }
    }
    if him {
        r.mine = side;
    } else {
        r.theirs = side;
    }
}

// ===================== 每个莫德凯撒的状态 =====================

#[derive(Clone, Copy, Debug)]
struct Realm {
    target: usize,
    until: usize,
    /// the tick his own banish is renewed next (R_STEP ticks at a time)
    renew: usize,
    steal: Steal,
    /// 两边（他、被拖进来的）的动作和普攻、技能的时间（0.2.0：看得见的单挑），他光环的下一跳
    mine: Side,
    theirs: Side,
    aura: usize,
    /// 对手在单挑表里的 id（duel.rs；不在表里的 None：普攻加 40% 法强代替技能，没有傀儡）
    foe: Option<&'static str>,
    /// 普攻打了几下、技能放了几次（他, 对手）
    swings: (usize, usize),
    casts: (usize, usize),
    /// the vortex: where it stands and the tick its next turn starts (VORTEX_T a turn, only while the realm lasts)
    at: (u64, u64),
    vortex: usize,
}

/// 日志里这场单挑打了多少：普攻几下、技能几次（他 vs 对手）。
fn tally(r: &Realm) -> String {
    format!("{} swings + {} casts vs {} + {}", r.swings.0, r.casts.0, r.swings.1, r.casts.1)
}

#[derive(Clone, Copy, Debug)]
struct Guard {
    given: usize,
    before: usize,
    at: usize,
}

#[derive(Clone, Copy, Debug, Default)]
struct State {
    pot: f64,
    fight: usize,
    realm: Option<Realm>,
    guard: Option<Guard>,
}

/// (这份模拟的编号, 实体)：R 和 W 是效果，被动是另一个对象，状态放在这里共用。
type Key = (u64, usize);

static STATES: LazyLock<Mutex<HashMap<Key, State>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// 每份模拟的莫德一个编号，出生时由被动挂在他身上（buff `league_mordekaiser_sim:<编号>`，没有数值、没有画面），R / W 按
/// 施法者身上的它找到同一份状态。之前按模拟的来历（种类、比赛、局）记：游戏 0.6.4 会同时跑同一局的两份预模拟，来历一样、
/// 实体编号也一样，两份的 W 护盾攒在了一起（2026-10-14 第 592 场：同一 tick 两份预模拟 466 / 499，画面那份 473），整局从
/// 第 4 分钟起分了岔——画面上的比赛和预模拟算出的不是同一场（用户：「刚才还是没变身？」：佛耶戈的附身只发生在岔出去的那份里）。
static NEXT_SIM: AtomicU64 = AtomicU64::new(1);
const SIM_TAG: &str = "league_mordekaiser_sim:";

/// The number the passive hung on `id` when he spawned in this sim (0: none).
pub fn sim_tag(names: impl Iterator<Item = String>) -> u64 {
    names.into_iter().find_map(|n| n.strip_prefix(SIM_TAG).and_then(|v| v.parse().ok())).unwrap_or(0)
}

/// The mark on a number borrowed by a caster without his tag (0.1.6): never one of a tagged Mordekaiser's own rows (drawn
/// numbers never reach it).
pub const BORROWED: u64 = 1 << 63;

/// The number a caster without his tag goes by: the first of `tags` (the numbers on this sim's units in their order, 0 for
/// one without) marked [`BORROWED`]; 0 when none has one. The units' order is the same in every run of a match and a
/// number belongs to one sim, so the row stays that sim's.
pub fn borrowed(tags: impl IntoIterator<Item = u64>) -> u64 {
    tags.into_iter().find(|&n| n != 0).map_or(0, |n| n | BORROWED)
}

fn tag_on(e: &StableEntity<'_, '_>) -> u64 {
    sim_tag((0..e.buff_count()).filter_map(|i| e.buff_at(i)).map(|b| b.name().to_string()))
}

/// The row of `id`: (the number hung on him, him). A caster without it (Viego casting the realm or the shield, an earlier
/// life's queued effect - a respawn is a new entity) borrows the first tagged unit's ([`borrowed`], 0.1.6; before, 0 -
/// one slot (0, id) shared by every sim running).
fn key(sim: &StableSim<'_>, id: usize) -> Key {
    let tag = match sim.get_entity(id).map_or(0, |e| tag_on(&e)) {
        0 => borrowed((0..sim.entity_count()).filter_map(|i| sim.entity_at(i)).map(|e| tag_on(&e))),
        n => n,
    };
    (tag, id)
}

/// His new life (a respawn is a new entity) in sim `no`: the rows his earlier lives left go - this sim's only. 0.1.5
/// cleared the whole state table past 4096 rows: every sim running beside it lost its potential (the W shield's size)
/// and its realm at another tick than its twin.
pub fn forget_lives<V>(rows: &mut HashMap<Key, V>, no: u64, me: usize) {
    rows.retain(|k, _| k.0 != no || k.1 == me);
}

fn with_state<T>(sim: &StableSim<'_>, id: usize, f: impl FnOnce(&mut State) -> T) -> T {
    let key = key(sim, id);
    f(STATES.lock().unwrap_or_else(|e| e.into_inner()).entry(key).or_default())
}

fn alive_at(sim: &StableSim<'_>, id: usize) -> Option<(f64, f64)> {
    let e = sim.get_entity(id)?;
    if !e.is_alive() {
        return None;
    }
    let (x, y) = e.pos();
    Some((x as f64, y as f64))
}

// ===================== 被动 =====================

#[derive(Clone, Default)]
struct Revenant {
    p: Params,
    guards: usize,
    /// The one let out of the realm early (him after a win, the target after his death) and the tick: logged once he
    /// is targetable again, or still banished 30 ticks on (game 0.6.4 holds a banish apart from the other CC).
    out: Option<(usize, usize)>,
    /// This sim's number (`SIM_TAG`), drawn at his first spawn.
    sim_no: u64,
    /// Current entity id (remembered for `on_dead`, which does not receive `me`).
    me: Option<usize>,
}

/// Lets `id` out of the realm now. Clearing his CC was enough in 0.6.3 (he cast W 4 ticks after a win); 0.6.4 keeps
/// a banish apart from the other CC, so a 1-tick banish goes on top as well - if a new banish replaces the time left,
/// it ends next tick; if it does not, nothing changes. `out` logs which it was.
fn let_out(sim: &mut StableSim<'_>, id: usize) {
    sim.entity_clear_cc(id);
    sim.entity_banish(id, id, 1, "", "");
}

impl Revenant {
    /// The log line for the early exit: when the one let out is targetable again (or still not, 30 ticks on).
    fn watch_out(&mut self, sim: &StableSim<'_>, me: usize) {
        let Some((id, since)) = self.out else { return };
        let t = sim.tick();
        // gone counts as free (0.1.x: a target gone by his respawn read "STILL BANISHED")
        let free = sim.get_entity(id).is_none_or(|e| !e.is_alive() || e.is_targetable());
        if free || t >= since + 30 {
            self.out = None;
            wlog(format!("{} R OUT: {} {} {} ticks after the realm ended early", head(sim, me), who(sim, id),
                         if free { "targetable again" } else { "STILL BANISHED" }, t - since));
        }
    }

    fn decay(&self, sim: &StableSim<'_>, me: usize) {
        let max = sim.get_entity(me).map_or(0, |e| e.hp().1);
        let t = sim.tick();
        with_state(sim, me, |s| {
            if t > s.fight + DECAY_AFTER && s.pot > 0.0 {
                s.pot = (s.pot - max as f64 / DECAY_DIV).max(0.0);
            }
        });
    }

    fn guard(&mut self, sim: &mut StableSim<'_>, me: usize) {
        let t = sim.tick();
        let Some(g) = with_state(sim, me, |s| s.guard) else { return };
        if t < g.at + W_HEAL_AT {
            return;
        }
        with_state(sim, me, |s| s.guard = None);
        let Some(e) = sim.get_entity(me) else { return };
        if !e.is_alive() {
            return;
        }
        let left = e.shield().saturating_sub(g.before).min(g.given);
        let amount = left * self.p.w_heal / 100;
        if amount > 0 {
            sim.heal(me, me, amount);
            // 主包这一刻播的画面和声音（副本里绑着，0.6.3 原生被动播不出来；0.6.4 起被动里播的看得见）
            show(sim, "w_heal", me);
        }
        self.guards += 1;
        if self.guards <= 40 || self.guards % 25 == 0 {
            wlog(format!("{} W HEAL #{}: {left} of {} shield left -> +{amount}", head(sim, me), self.guards, g.given));
        }
    }

    fn realm(&mut self, sim: &mut StableSim<'_>, me: usize) {
        let t = sim.tick();
        let Some(r) = with_state(sim, me, |s| s.realm) else { return };
        let mine = sim.get_entity(me).filter(|e| e.is_alive()).map(|e| (e.stat(), e.hp().1, e.attack_interval()));
        let theirs = sim.get_entity(r.target).filter(|e| e.is_alive()).map(|e| (e.stat(), e.attack_interval()));
        match (mine, theirs) {
            (None, _) => {
                // he died first: the cursed one comes back now
                with_state(sim, me, |s| s.realm = None);
                let_out(sim, r.target);
                self.out = Some((r.target, t));
                wlog(format!("{} R LOST: he died in the realm ({}); {} back", head(sim, me), tally(&r),
                             who(sim, r.target)));
            }
            (Some((ms, _, _)), None) => {
                // the cursed one died in the realm: the heal, the stats kept longer, out now
                with_state(sim, me, |s| s.realm = None);
                let amount = self.p.kill + self.p.kill_ap * ms.magic_power / 100;
                sim.heal(me, me, amount);
                show(sim, "r_win", me);
                sim.entity_remove_buff(me, &mk("r_keep"));
                sim.add_buff(me, &steal_buff(&mk("r_keep"), self.p.keep, r.steal, 1));
                let_out(sim, me);
                self.out = Some((me, t));
                wlog(format!("{} R WON: {} died in the realm ({}) -> +{amount} hp, {:?} kept {} more ticks",
                             head(sim, me), who(sim, r.target), tally(&r), r.steal, self.p.keep));
            }
            (Some(_), Some(_)) if t >= r.until => {
                with_state(sim, me, |s| s.realm = None);
                wlog(format!("{} R END: both out ({})", head(sim, me), tally(&r)));
            }
            (Some(_), Some(_)) if cut_short(t, r.until, targetable(sim, r.target)) => {
                // the cursed one is targetable again before the realm's end: game 0.6.5 fixed a seal staying on a unit
                // with Tenacity after its crowd control (Taoist's ult) - a banish cut short by Tenacity the same way
                // lets him out early, and the duel ends with it: Mordekaiser out too, the stolen stats back
                with_state(sim, me, |s| s.realm = None);
                sim.entity_remove_buff(me, &mk("r_steal"));
                sim.entity_remove_buff(r.target, &mk("r_curse"));
                let_out(sim, me);
                self.out = Some((me, t));
                wlog(format!("{} R CUT: {} targetable again {} ticks into the realm (Tenacity?) - both out ({})",
                             head(sim, me), who(sim, r.target), t + R_T - r.until, tally(&r)));
            }
            (Some((ms, max, mi)), Some((ts, ti))) => {
                let mut r = r;
                // his own step cut short by his Tenacity (0.6.5, as above): renewed at once
                if t >= r.renew || targetable(sim, me) {
                    // his banish in short steps, so that an early end lets him out (0.6.4 holds a long one)
                    let ok = sim.entity_banish(me, me, realm_step(t, r.until), "", "");
                    if !ok {
                        wlog(format!("{} R: renewing his banish was refused at t={t}", head(sim, me)));
                    }
                    r.renew = t + R_RENEW;
                }
                if t >= r.vortex {
                    sim.play_view_effect(&mk("r_realm_loop"), me, &InputTargetV1::pos(r.at.0, r.at.1), 0, 0, 0);
                    r.vortex = t + VORTEX_T;
                }
                // 看得见的单挑（0.2.0）：两边各自轮到就在漩涡旁边播傀儡、结算（duel_turn）；光环照旧每 P_PER 跳一下
                let its_max = sim.get_entity(r.target).map_or(0, |e| e.hp().1);
                duel_turn(sim, &mut r, true, me, &ms, max, its_max, if mi > 0 { mi } else { SWING });
                if t >= r.aura && sim.get_entity(r.target).is_some_and(|e| e.is_alive()) {
                    sim.deal_damage(me, r.target, 0, P_DMG + ms.magic_power * P_AP / 100 + max * P_HP / 100,
                                    AttackTypeV1::Skill);
                    r.aura = t + P_PER;
                }
                duel_turn(sim, &mut r, false, me, &ts, its_max, max, if ti > 0 { ti } else { SWING });
                with_state(sim, me, |s| s.realm = Some(r));
            }
        }
    }
}

impl StablePassive for Revenant {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        self.me = Some(me);
        let p = self.p;
        if self.sim_no == 0 {
            self.sim_no = NEXT_SIM.fetch_add(1, Ordering::Relaxed);
        }
        let tag = format!("{SIM_TAG}{}", self.sim_no);
        sim.entity_remove_buff(me, &tag);
        sim.add_buff(me, &BuffV1::named(&tag));
        with_state(sim, me, |s| *s = State { pot: 0.0, fight: 0, realm: None, guard: None });
        // the early-exit watch only means something right after the realm; dead, he never ran it (it read his respawn)
        self.out = None;
        PARAMS.lock().unwrap_or_else(|e| e.into_inner()).insert(key(sim, me), p);
        // his earlier lives' rows in this sim go, nobody else's (0.1.6: the whole state table was cleared past 4096 rows)
        forget_lives(&mut STATES.lock().unwrap_or_else(|e| e.into_inner()), self.sim_no, me);
        forget_lives(&mut PARAMS.lock().unwrap_or_else(|e| e.into_inner()), self.sim_no, me);
        let team = sim.get_entity(me).map_or(0, |e| e.team());
        wlog(format!("{} SPAWN: the add-on's Mordekaiser (player {player}, team {team}), {p:?}", head(sim, me)));
    }

    fn on_attack(&mut self, sim: &mut StableSim<'_>, _: usize, me: usize, target: usize, damage: &mut usize) {
        let max = sim.get_entity(me).map_or(0, |e| e.hp().1);
        let minion = sim.get_entity(target).is_some_and(|e| !e.is_champion());
        let (t, p, d) = (sim.tick(), self.p, *damage);
        with_state(sim, me, |s| {
            s.pot = gain(s.pot, d, minion, 0, &p, max);
            s.fight = t;
        });
    }

    fn on_damaged(&mut self, sim: &mut StableSim<'_>, _: usize, me: usize, _: usize, damage: usize) {
        let max = sim.get_entity(me).map_or(0, |e| e.hp().1);
        let (t, p) = (sim.tick(), self.p);
        with_state(sim, me, |s| {
            s.pot = gain(s.pot, 0, false, damage, &p, max);
            s.fight = t;
        });
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, me: usize) {
        self.me = Some(me);
        self.decay(sim, me);
        self.guard(sim, me);
        self.realm(sim, me);
        self.watch_out(sim, me);
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, _: usize) {
        // Dead champion's on_update does not run: release any surviving Death Realm opponent immediately so they are
        // not trapped banished & cursed for the full remaining 7s!
        let Some(me) = self.me else { return };
        let Some(r) = with_state(sim, me, |s| s.realm.take()) else { return };
        sim.entity_remove_buff(r.target, &mk("r_curse"));
        let_out(sim, r.target);
        wlog(format!(
            "{} R LOST (on_dead): he died in the realm ({}); {} back immediately",
            head(sim, me),
            tally(&r),
            who(sim, r.target)
        ));
    }
}

/// 被动的参数，效果（R / W）也要用：按 (局, 实体) 记下。
static PARAMS: LazyLock<Mutex<HashMap<Key, Params>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn params_of(sim: &StableSim<'_>, id: usize) -> Params {
    PARAMS.lock().unwrap_or_else(|e| e.into_inner()).get(&key(sim, id)).copied().unwrap_or_default()
}

// ===================== R 轮回绝境 =====================

fn realm(sim: &mut StableSim<'_>, caster: usize, input: InputTargetV1) {
    let Some(me) = alive_at(sim, caster) else { return };
    let team = sim.get_entity(caster).map_or(0, |e| e.team());
    // a champion immune to crowd control (Master Yi's Alpha Strike, Maokai's root) is pulled in only when nobody else is
    // in reach: the banish does not hold him and the realm ends 3 ticks in (32 of them on 2026-10-30)
    let (mut champs, mut immune) = (Vec::new(), Vec::new());
    for i in 0..sim.entity_count() {
        let Some(u) = sim.entity_at(i) else { continue };
        if u.team() == team || !u.is_alive() || !u.is_champion() || !u.is_targetable() || !sim.is_visible(team, u.id()) {
            continue;
        }
        let (x, y) = u.pos();
        let s = u.stat();
        let c = (u.id(), (x as f64, y as f64), s.attack + s.magic_power);
        if u.any_buff(|b| b.cc_immune) {
            immune.push(c);
        } else {
            champs.push(c);
        }
    }
    let asked = (input.kind == InputTargetKindV1::Target.code()).then_some(input.target_id);
    let Some(target) = pick_carry(me, &champs, sk(R_RANGE) + BODY).or_else(|| pick_carry(me, &immune, sk(R_RANGE) + BODY)).or(asked)
    else {
        wlog(format!("{} R: no enemy champion in reach", head(sim, caster)));
        return;
    };
    let Some(e) = sim.get_entity(target) else { return };
    let steal = steal_of(&e.stat(), e.hp().1, R_STEAL);
    sim.entity_remove_buff(target, &mk("r_curse"));
    sim.add_buff(target, &steal_buff(&mk("r_curse"), R_T, steal, -1));
    sim.entity_remove_buff(caster, &mk("r_steal"));
    sim.add_buff(caster, &steal_buff(&mk("r_steal"), R_T, steal, 1));
    let t = sim.tick();
    // his own banish in R_STEP steps (renewed by the passive) and no picture on it; the vortex on its own, where he stood,
    // one turn at a time while the realm lasts
    let at = sim.get_entity(caster).map_or((0, 0), |e| e.pos());
    sim.play_view_effect(&mk("r_realm_loop"), caster, &InputTargetV1::pos(at.0, at.1), 0, 0, 0);
    // 看得见的单挑（0.2.0）：两边的技能从各自真实的剩余冷却起算，再错开 FIRST；对手在单挑表里（duel.rs）才有技能和傀儡
    let left = |id: usize, slot: SkillSlotV1| sim.get_entity(id).and_then(|e| e.cooldown(slot)).map_or(0, |c| c.remaining);
    let side = |id: usize| Side {
        free: t + 1,
        swing: t + 1,
        ready: [t + FIRST[0] + left(id, SkillSlotV1::Skill), t + FIRST[1] + left(id, SkillSlotV1::Skill2),
                t + FIRST[2] + left(id, SkillSlotV1::Ult)],
    };
    let (mine, theirs) = (side(caster), side(target));
    let foe = sim.get_entity(target).and_then(|e| e.name()).and_then(|n| duelist(&n)).map(|d| d.0);
    let into_me = sim.entity_banish(caster, caster, realm_step(t, t + R_T), "", "");
    let into_it = sim.entity_banish(caster, target, R_T, "", "");
    with_state(sim, caster, |s| {
        s.realm = Some(Realm { target, until: t + R_T, renew: t + R_RENEW, steal, mine, theirs, aura: t + 1, foe,
                               swings: (0, 0), casts: (0, 0), at, vortex: t + VORTEX_T });
    });
    let swapped = asked.is_some_and(|a| a != target);
    let duel = match foe.and_then(duelist) {
        Some(d) if d.1.is_some() => "its puppet and skills",
        Some(_) => "its skills, no puppet",
        None => "attacks only, no puppet",
    };
    wlog(format!("{} R REALM with {}{}: steals {:?}, both banished {R_T} ticks{}, the duel: {duel}", head(sim, caster),
                 who(sim, target), if swapped { format!(" (the AI asked for {})", who(sim, asked.unwrap())) } else {
                     String::new() }, steal, if into_me && into_it { "" } else { " (entity_banish refused)" }));
}

/// Alive and targetable: out of a banish (a realm's two are not, until it ends).
fn targetable(sim: &StableSim<'_>, id: usize) -> bool {
    sim.get_entity(id).is_some_and(|e| e.is_alive() && e.is_targetable())
}

/// Ticks into the realm before a targetable cursed one counts as out of it (the banish lands with the cast).
pub const OUT_GRACE: usize = 2;

/// The realm ending `until` is cut short at tick `t`: past `OUT_GRACE` ticks into it, the cursed one targetable again.
pub fn cut_short(t: usize, until: usize, out: bool) -> bool {
    out && t > until.saturating_sub(R_T) + OUT_GRACE && t < until
}

/// His next banish step at tick `t`: R_STEP ticks, cut at the realm's end.
pub fn realm_step(t: usize, until: usize) -> usize {
    until.saturating_sub(t).clamp(1, R_STEP)
}

struct RealmEffect;

impl StableEffectType for RealmEffect {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        realm(sim, caster, input);
    }
}

// ===================== W 不坏之身 =====================

fn indestructible(sim: &mut StableSim<'_>, caster: usize) {
    let Some(e) = sim.get_entity(caster) else { return };
    if !e.is_alive() {
        return;
    }
    let (max, before) = (e.hp().1, e.shield());
    let p = params_of(sim, caster);
    let pot = with_state(sim, caster, |s| std::mem::take(&mut s.pot));
    let given = shield_of(pot, max, p.w_cap);
    let ok = sim.entity_add_shield(caster, given, W_T);
    let t = sim.tick();
    with_state(sim, caster, |s| s.guard = Some(Guard { given, before, at: t }));
    wlog(format!("{} W SHIELD {given} (stored {pot:.0}, max hp {max}){}", head(sim, caster),
                 if ok { "" } else { " (entity_add_shield refused)" }));
}

struct Indestructible;

impl StableEffectType for Indestructible {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, _: InputTargetV1) {
        indestructible(sim, caster);
    }
}

// ===================== 注册 =====================

/// Everything this add-on registers, into `module`: its own DLL's (`init`) or league_addons' (all add-ons in one).
pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (Mordekaiser: Realm of Death banishes the carry and him into a duel, Indestructible from the damage) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_passive(format!("{ID}:revenant"), Revenant::default());
    module.add_native_effect(format!("{ID}:realm"), RealmEffect);
    module.add_native_effect(format!("{ID}:indestructible"), Indestructible);
    host.log(LogLevel::Info, "league_mordekaiser loaded (Realm of Death, Indestructible).");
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

    #[test]
    fn a_realm_ends_when_the_cursed_one_is_out_early() {
        let start = 1000;
        let until = start + R_T;
        assert!(!cut_short(start + 1, until, true)); // the banish has just landed
        assert!(cut_short(start + 60, until, true)); // Tenacity let him out
        assert!(!cut_short(start + 60, until, false)); // still in the realm
        assert!(!cut_short(until, until, true)); // the realm's own end (R END)
    }

    fn stat(attack: usize, ap: usize, def: usize, mr: usize) -> StatV1 {
        StatV1 { attack, magic_power: ap, hp: 0, defence: def, magic_resistance: mr, move_speed: 0, hp_regen: 0,
                 stack: 0, crit_chance: 0 }
    }

    #[test]
    fn his_banish_comes_in_steps_cut_at_the_realms_end() {
        assert_eq!(realm_step(100, 100 + R_T), R_STEP);
        assert_eq!(realm_step(500, 510), 10);
        assert_eq!(realm_step(520, 520), 1);
        assert!(R_RENEW < R_STEP); // renewed before a step runs out: no tick seen in between
    }

    #[test]
    fn ten_percent_of_the_carry() {
        let s = steal_of(&stat(250, 40, 60, 45), 2400, 10);
        assert_eq!(s, Steal { attack: 25, magic_power: 4, defence: 6, magic_resistance: 4, hp: 240 });
    }

    #[test]
    fn the_carry_is_picked_in_reach() {
        let me = (0.0, 0.0);
        let champs = [(1, (20_000.0, 0.0), 150), (2, (50_000.0, 0.0), 320), (3, (90_000.0, 0.0), 900)];
        assert_eq!(pick_carry(me, &champs, R_RANGE + BODY), Some(2));
        assert_eq!(pick_carry(me, &champs[..1], R_RANGE + BODY), Some(1));
        assert_eq!(pick_carry(me, &champs[2..], R_RANGE + BODY), None);
        // a tie: the nearer
        let tie = [(4, (30_000.0, 0.0), 300), (5, (10_000.0, 0.0), 300)];
        assert_eq!(pick_carry(me, &tie, R_RANGE + BODY), Some(5));
    }

    #[test]
    fn the_shield_grows_from_the_fight_and_stops_at_the_cap() {
        let p = Params::default();
        let mut pot = gain(0.0, 200, false, 0, &p, 3000);
        assert!((pot - 90.0).abs() < 1e-6);
        pot = gain(pot, 200, true, 0, &p, 3000);
        assert!((pot - 112.5).abs() < 1e-6);
        pot = gain(pot, 0, false, 300, &p, 3000);
        assert!((pot - 157.5).abs() < 1e-6);
        assert!((gain(0.0, 100_000, false, 0, &p, 3000) - 900.0).abs() < 1e-6);
        assert_eq!(shield_of(0.0, 3000, 30), 150);
        assert_eq!(shield_of(400.0, 3000, 30), 400);
        assert_eq!(shield_of(5000.0, 3000, 30), 900);
    }

    #[test]
    fn params_parse() {
        let p = parse_params(r#"{"keep":900,"kill":150,"kill_ap":50,"w_cap":30,"w_dealt":45,"w_heal":40,"w_taken":15}"#);
        assert_eq!(p, Params::default());
    }

    #[test]
    fn a_side_plays_one_piece_at_a_time_skills_first_then_the_swings_it_saved() {
        let side = Side { free: 100, swing: 90, ready: [120, 200, 300] };
        // 上一段还没播完
        assert_eq!(next_act(&side, 99, 60, [true; 3]), None);
        // 播完了：普攻 90 起每 60 一下，到 100 攒了 1 下
        assert_eq!(next_act(&side, 100, 60, [true; 3]), Some(Act::Attack(1)));
        // 到 155 攒了 2 下（90、150；技能没伤害、不放）
        assert_eq!(next_act(&side, 155, 60, [false; 3]), Some(Act::Attack(2)));
        // 技能冷却好了先放；没伤害的技能不放
        assert_eq!(next_act(&side, 130, 60, [true; 3]), Some(Act::Skill(0)));
        assert_eq!(next_act(&side, 130, 60, [false, true, true]), Some(Act::Attack(1)));
        assert_eq!(next_act(&Side { swing: 400, ..side }, 210, 60, [false, true, true]), Some(Act::Skill(1)));
        // 都没到：待机
        assert_eq!(next_act(&Side { swing: 400, ..side }, 110, 60, [true; 3]), Some(Act::Idle));
    }

    #[test]
    fn a_skill_hits_with_its_parts() {
        let sl = duel::Slot {
            cd: 300,
            phys: duel::Part { base: 100, ratio: 50, hp: 0, target_hp: 10 },
            magic: duel::Part { base: 40, ratio: 80, hp: 5, target_hp: 0 },
            fixed: duel::Part { base: 0, ratio: 0, hp: 0, target_hp: 0 },
        };
        // 物理 100 + 50% x 200 + 10% x 3000；魔法 40 + 80% x 150 + 5% x 2000
        assert_eq!(slot_hit(&sl, 200, 150, 2000, 3000), (100 + 100 + 300, 40 + 120 + 100, 0));
        assert!(hits(&sl));
        let none = duel::Slot { cd: 300, phys: sl.fixed, magic: sl.fixed, fixed: sl.fixed };
        assert!(!hits(&none));
    }

    #[test]
    fn the_duel_table_is_sorted_and_has_him() {
        assert!(duel::DUELISTS.windows(2).all(|w| w[0].0 < w[1].0), "duel.rs must stay sorted (binary search)");
        let me = duelist(ID).expect("his own row");
        assert!(me.1.is_some(), "his own puppet's lengths");
        assert!(hits(&me.2[0]) && hits(&me.2[1]), "his Q and E hit");
        assert!(duel::DUELISTS.len() > 200 && duel::DUELISTS.iter().filter(|d| d.1.is_some()).count() > 150);
        assert_eq!(puppet_look(false, "league_jinx", Act::Attack(1)), "league_mordekaiser_rp_jinx_attack");
        assert_eq!(puppet_look(true, ID, Act::Idle), "league_mordekaiser_rs_idle");
    }

    /// 每个有傀儡的英雄在附加包副本里都有三条视图（make_override.py 从 build_mordekaiser.py 写出来），播他自己的图集、不跟着
    /// 单位；他自己那份播翻过来的特效图。
    #[test]
    fn every_puppet_has_its_three_views_in_the_copy() {
        let copy = include_str!("../override/league_mordekaiser.data_champion");
        let compact: String = copy.split_whitespace().collect();
        for d in duel::DUELISTS.iter().filter(|d| d.1.is_some()) {
            for act in [Act::Idle, Act::Attack(1), Act::Skill(0)] {
                let name = puppet_look(false, d.0, act);
                let at = compact.find(&format!("\"name\":\"{name}\"")).unwrap_or_else(|| panic!("{name} not in the copy"));
                let view = &compact[compact[..at].rfind('{').unwrap()..at + compact[at..].find('}').unwrap()];
                assert!(view.contains(&format!("\"anim\":\"asset/league/champions/{}\"", d.0)), "{view}");
                assert!(view.contains("\"is_follow\":false"), "{view}");
            }
        }
        for act in [Act::Idle, Act::Attack(1), Act::Skill(0)] {
            let name = puppet_look(true, ID, act);
            assert!(compact.contains(&format!("\"name\":\"{name}\",\"anim\":\"asset/league/effects/league_mordekaiser_realm_self\"")),
                    "{name}");
        }
    }

    /// 他自己那份（翻过来的特效图）每段动作和他图集里一样长：附加包按表里的 tick 接下一段，长了短了都会叠影或断开。
    #[test]
    fn his_own_puppet_lasts_as_long_as_the_table_says() {
        let fanim = include_str!("../../../league/effects/league_mordekaiser_realm_self#anim.fanim");
        let anims: Vec<&str> = ["\"idle\"", "\"attack\"", "\"skill\""].to_vec();
        let ticks = duelist(ID).and_then(|d| d.1).expect("his puppet");
        for (k, tag) in anims.iter().enumerate() {
            let start = fanim.find(&format!("{tag}:")).or_else(|| fanim.find(&format!("{tag} :"))).unwrap_or_else(|| panic!("{tag}"));
            let end = fanim[start..].find(']').map(|e| start + e).unwrap();
            let secs: f64 = fanim[start..end]
                .match_indices("\"duration\"")
                .map(|(i, _)| {
                    let s = fanim[start + i + 10..].trim_start().trim_start_matches(':').trim_start();
                    s[..s.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap()].parse::<f64>().unwrap()
                })
                .sum();
            assert_eq!((secs * 60.0).round() as u32, ticks[k], "{tag}: {secs} s");
        }
    }

    /// 两人都站在领域的圈里：圈（r_realm_loop 的 1x 帧）每边比傀儡离中心的距离多出半个身子（20 游戏像素）以上，两人也不叠在
    /// 一起（用户 2026-12-09：「特效的圈太小了吧？你不得调整一下吗」）。
    #[test]
    fn both_puppets_stand_inside_the_ring() {
        let fanim = include_str!("../../../league/effects/league_mordekaiser_big#anim.fanim");
        let at = fanim.find("\"r_realm_loop\"").expect("r_realm_loop");
        let w = &fanim[at + fanim[at..].find("\"w\"").unwrap() + 3..];
        let w = w.trim_start().trim_start_matches(':').trim_start();
        let w: f64 = w[..w.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap()].parse().unwrap();
        let gap = GAP as f64 / 1000.0; // 一个游戏像素 1000
        assert!(w / 2.0 >= gap + 20.0, "圈 {w} 宽，傀儡离中心 {gap}：站到圈外了");
        assert!(gap >= 15.0, "两人只隔 {} 个游戏像素：叠在一起", 2.0 * gap);
    }

    #[test]
    fn the_numbers_match_the_kit() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/kit/build_mordekaiser.py");
        let src = std::fs::read_to_string(path).expect("build_mordekaiser.py");
        for (key, v) in [("r_range", R_RANGE as usize), ("r_t", R_T), ("r_steal", R_STEAL), ("w_t", W_T),
                         ("w_heal_at", W_HEAL_AT), ("a_ap", A_AP), ("p_per", P_PER), ("p_dmg", P_DMG), ("p_ap", P_AP),
                         ("p_hp", P_HP)] {
            assert!(src.contains(&format!("\"{key}\": {v}")), "{key} is not {v} in build_mordekaiser.P");
        }
    }

    #[test]
    fn the_names_fit() {
        for x in ["r_curse", "r_steal", "r_keep"] {
            assert!(mk(x).len() <= BUFF_NAME_CAP);
        }
        assert!(format!("{SIM_TAG}{}", u64::MAX).len() <= BUFF_NAME_CAP);
    }

    #[test]
    fn each_sim_finds_its_own_number() {
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>().into_iter();
        assert_eq!(sim_tag(names(&["league_mordekaiser_r_steal", "league_mordekaiser_sim:42"])), 42);
        assert_eq!(sim_tag(names(&["league_mordekaiser_r_keep"])), 0);
        assert_eq!(sim_tag(names(&["league_mordekaiser_sim:x"])), 0);
    }

    #[test]
    fn a_new_life_forgets_only_its_own_rows_and_an_untagged_caster_borrows() {
        // 11-06's audit: past 4096 rows the state table was cleared whole - the twins and the match on screen lost the
        // shield's potential at different ticks; a caster without the tag shared one slot (0, id) with every sim
        let mut states: HashMap<Key, State> = HashMap::new();
        for no in 1..=5_000u64 {
            states.insert((no, 20), State { pot: 40.0, ..State::default() });
        }
        states.insert((7, 600), State::default());   // his life now in sim 7
        forget_lives(&mut states, 7, 600);
        assert_eq!(states.len(), 5_000);
        assert!(!states.contains_key(&(7, 20)) && states.contains_key(&(7, 600)));
        assert_eq!(states[&(8, 20)].pot, 40.0, "the other sims keep their potential");
        assert_eq!((borrowed([0, 7]), borrowed([0, 8])), (7 | BORROWED, 8 | BORROWED));
        assert_eq!(borrowed([0, 0]), 0);
    }
}
