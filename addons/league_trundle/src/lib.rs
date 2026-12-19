//! 特朗德尔附加包：数据做不到、和英雄联盟不一样的地方，这里照英雄联盟做。
//!
//! `mod.override_info` 把主包的特朗德尔换成 `override/` 里的副本（tools/kit/build_trundle.py --native），`passive` 换成本包的
//! `league_trundle:troll`：
//!
//! - **国王的贡品照英雄联盟回血**：主包只能在他自己打死的单位上回一口（击杀检测），回固定的数。本包每拍记下他身边 `p_r` 内的敌方
//!   单位，谁倒下了（不管是谁打死的）就回它最大生命 `p_pct`% 的血，站在冰面上时翻倍。
//! - **冰封领域跟着他走**（0.2.0，用户 2026-11-20：「你W看隔壁OPPI怎么做的 我们做的明显不对」）：副本的 `league_trundle_w_on`
//!   自己带攻速、移速、回血，他走到哪带到哪（和主包、隔壁 OPPI 一样；画面 0.2.1 起照英雄联盟：它上面是红色加速烟，冰面在
//!   冻地那一下、留在冻住的地方，只是画面）。本包只在它挂着时把他每拍多回的血放大
//!   `w_amp`%（英雄联盟：受到的所有治疗加成），贡品回血翻倍。以前（0.1.x）冰面钉在冻住的地方、站进去才有加成，他一走开地上
//!   还留着一块冰，看着像放了两个 W。
//! - **寒冰之柱是地形**：主包的冰柱只减速（副本连定身也不要）。副本给冰柱旁的英雄挂 3 拍 `league_trundle_e_at`；本包看到它，就在
//!   那个英雄身后（背对特朗德尔的一侧，紧贴着它）立一根半径 `e_wall` 的冰柱、在那里播冰柱的画面，立 `e_t` 拍。冰柱立着时每拍看
//!   每个单位（两边的英雄、小兵、野怪、召唤物，特朗德尔自己也算：英雄联盟里冰柱谁都挡），中心进了柱子（`e_wall` + 单位半径）就
//!   退回上一拍的位置，只留下顺着柱边走的那一半（绕着走不会被粘住）；柱子立起时压在谁身上就推到柱外（league_ornn 的岩柱、
//!   league_taliyah 的墙一样的做法）。
//! - **利齿撕咬偷固定的攻击力**：主包按百分比改双方攻击力。副本给被咬的单位挂 3 拍 `league_trundle_q_mark`；本包按它当时的攻击力，
//!   给特朗德尔加 `q_flat`%（`league_trundle_q_take`），它减一半（`league_trundle_q_lose`），各 `q_t` 拍。
//! - **强权至上照英雄联盟偷**：主包按百分比改双方护甲魔抗、伤害是真实伤害、回固定的血。副本给目标挂 `league_trundle_r_drain`；本包
//!   读它当时的护甲和魔抗，偷 `r_steal`%（`league_trundle_r_lose` / `league_trundle_r_take`，`r_t + r_keep` 拍），并且立刻造成它最大
//!   生命 `r_pct0`% 的魔法伤害、之后每 `r_p` 拍 `r_pct`%（`r_t` 拍内），每一下打掉多少血就给特朗德尔回多少（冰面上再放大）。
//!
//! 强权至上的回血（0.1.1，2026-11-03 晚的日志：43 次 `SUBJUGATE` 全是 `drained 0 (+0)`）：`deal_damage_typed` 只把伤害排进
//! 效果队列，这一拍结束才扣血，0.1.0 打出去马上读生命，差值永远是 0、一口血也没回。现在每一下记下（目标、打之前的生命、伤害），
//! 下一拍读它掉了多少（`drained`：不超过这一下的伤害；它被打死了、实体没了就算它剩的全部），给他回这么多（league_lillia 0.1.2
//! 的做法）；`SUBJUGATE` 那一行也等第一下落下再写。
//!
//! 数字从英雄数据的 `passive.params` 来（`make_override.py` 从参数表 P 写进去），本包不另记一份。不用全局变量，服务端预模拟和
//! 你看的那场各算各的。日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_trundle.log`，每次启动游戏重写。

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use mod_api_stable::*;

const ID: &str = "league_trundle";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_trundle") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
/// 冰封领域：冻地后挂在他身上（数据的 W，带攻速、移速、回血，画面是红色加速烟）。
const W_ON: &str = "league_trundle_w_on";
/// On the champions at a pillar the tick it rises (3 ticks).
const E_AT: &str = "league_trundle_e_at";
/// On a unit Chomp bit (3 ticks).
const Q_MARK: &str = "league_trundle_q_mark";
/// Chomp's steal: his attack up, the unit's down.
const Q_TAKE: &str = "league_trundle_q_take";
const Q_LOSE: &str = "league_trundle_q_lose";
/// On Subjugate's champion while the steal lasts (the data's ult).
const R_DRAIN: &str = "league_trundle_r_drain";
/// Subjugate's steal: his defence and magic resistance up, the champion's down.
const R_TAKE: &str = "league_trundle_r_take";
const R_LOSE: &str = "league_trundle_r_lose";
/// A unit's body radius when the engine gives none (league_ornn's BODY).
const BODY: f64 = 6000.0;
/// A pillar stands this far behind its champion beyond its own radius: the champion's body and a little, so the pillar
/// rises at its back and cuts off its way out (not on it).
const PILLAR_GAP: u64 = 7000;
/// The picture this add-on plays where the data cannot: the pillar (its rise, the standing frame held, its fall: the
/// kit's e_t).
const E_PILLAR: &str = "league_trundle_e_pillar";
/// Pillar slow buff applied from the real pillar centre in the add-on (matches main pack view_buffs).
const E_SLOW: &str = "league_trundle_e_slow";

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_TRUNDLE_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_trundle.log");
        }
    }
    PathBuf::from("league_trundle.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

fn wlog(msg: impl AsRef<str>) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // the file stays open (league_olaf_rage's lesson: opening it for every line stalled the simulation thread)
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

fn name_of(sim: &StableSim<'_>, id: usize) -> String {
    sim.get_entity(id).and_then(|e| e.name()).unwrap_or_else(|| format!("#{id}"))
}

/// Logs the first 40 of a kind, then every 100th.
fn often(n: usize) -> bool {
    n <= 40 || n % 100 == 0
}

// ===================== 参数 =====================

/// 主包参数表 P 里本包用到的数字（`passive.params`，build_trundle.NATIVE_KEYS）。
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// 附近的敌方单位倒下时回它最大生命的这么多百分比。
    pub p_pct: usize,
    /// 「附近」：离他多远以内（距离单位）。
    pub p_r: u64,
    /// 冰面上的攻速、移速（百分比）和回血。
    pub w_as: usize,
    pub w_ms: usize,
    pub w_regen: usize,
    /// 冰面的半径。
    pub w_r: u64,
    /// 冰面上治疗放大的百分比。
    pub w_amp: usize,
    /// 冰柱立多少拍、减速范围和减速百分比。
    pub e_t: usize,
    pub e_r: u64,
    pub e_slow: usize,
    /// 冰柱的半径（走不进去的那一圈）。
    pub e_wall: u64,
    /// 利齿撕咬偷来的攻击力留多少拍。
    pub q_t: usize,
    /// 利齿撕咬：他加被咬者攻击力的这么多百分比（被咬者减一半）。
    pub q_flat: usize,
    /// 强权至上：偷走目标护甲、魔抗的这么多百分比。
    pub r_steal: usize,
    /// 强权至上：立刻打掉最大生命的百分比，之后每 r_p 拍的百分比。
    pub r_pct0: usize,
    pub r_pct: usize,
    pub r_p: usize,
    /// 强权至上持续吸取多少拍，偷来的护甲魔抗再多留多少拍。
    pub r_t: usize,
    pub r_keep: usize,
}

impl Default for Params {
    fn default() -> Self {
        Self { p_pct: 5, p_r: 50000, w_as: 50, w_ms: 15, w_regen: 6, w_r: 40000, w_amp: 25, e_t: 240, e_r: 16000, e_slow: 25, e_wall: 9000, q_t: 240, q_flat: 20, r_steal: 40, r_pct0: 10, r_pct: 3, r_p: 60, r_t: 240, r_keep: 240 }
    }
}

/// `{"p_pct":5,...}` -> 参数；缺的键用默认值，认不得的键忽略。
pub fn parse_params(json: &str) -> Params {
    let mut p = Params::default();
    let body = json.trim().trim_start_matches('{').trim_end_matches('}');
    for pair in body.split(',') {
        let Some((k, v)) = pair.split_once(':') else { continue };
        let k = k.trim().trim_matches('"');
        let Ok(v) = v.trim().parse::<u64>() else { continue };
        let u = v as usize;
        match k {
            "p_pct" => p.p_pct = u,
            "p_r" => p.p_r = v,
            "w_as" => p.w_as = u,
            "w_ms" => p.w_ms = u,
            "w_regen" => p.w_regen = u,
            "w_r" => p.w_r = v,
            "w_amp" => p.w_amp = u,
            "e_t" => p.e_t = u,
            "e_r" => p.e_r = v,
            "e_slow" => p.e_slow = u,
            "e_wall" => p.e_wall = v,
            "q_t" => p.q_t = u,
            "q_flat" => p.q_flat = u,
            "r_steal" => p.r_steal = u,
            "r_pct0" => p.r_pct0 = u,
            "r_pct" => p.r_pct = u,
            "r_p" => p.r_p = u,
            "r_t" => p.r_t = u,
            "r_keep" => p.r_keep = u,
            _ => {}
        }
    }
    p
}

// ===================== 计算 =====================

/// `pct`% of `of`, at least 1 when `of` is not 0.
pub fn share(of: usize, pct: usize) -> usize {
    if of == 0 { 0 } else { (of * pct / 100).max(1) }
}

/// A heal on the domain: `w_amp`% bigger.
pub fn amped(heal: usize, on_domain: bool, amp: usize) -> usize {
    if on_domain { heal + heal * amp / 100 } else { heal }
}

/// What a drain took, read on the update after it was dealt (the damage lands at the end of the tick it was queued in):
/// the champion's health then (`hp0`) minus its health now, at most the drain's own `amount` (other hits that landed in
/// the same tick are not his); a champion that died or is gone (`now` None) lost all it had.
pub fn drained(hp0: usize, now: Option<usize>, amount: usize) -> usize {
    hp0.saturating_sub(now.unwrap_or(0)).min(amount)
}

/// King's Tribute for a unit of `max_hp`: p_pct% of it, twice on the domain (the main pack's combo), amplified there.
pub fn tribute(p: &Params, max_hp: usize, on_domain: bool) -> usize {
    let h = share(max_hp, p.p_pct) * if on_domain { 2 } else { 1 };
    amped(h, on_domain, p.w_amp)
}

/// Chomp's steal from a unit's attack: (what he gains, what it loses).
pub fn chomp(p: &Params, attack: usize) -> (i32, i32) {
    let gain = share(attack, p.q_flat) as i32;
    (gain, (gain / 2).max(if gain > 0 { 1 } else { 0 }))
}

fn dist2(a: (u64, u64), b: (u64, u64)) -> u64 {
    let dx = a.0.abs_diff(b.0);
    let dy = a.1.abs_diff(b.1);
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
}

/// Where a pillar rises: behind the champion as seen from Trundle, its edge `gap` past the champion's centre.
pub fn pillar_spot(me: (u64, u64), champ: (u64, u64), radius: u64, gap: u64) -> (u64, u64) {
    let (dx, dy) = (champ.0 as f64 - me.0 as f64, champ.1 as f64 - me.1 as f64);
    let d = (dx * dx + dy * dy).sqrt();
    let (ux, uy) = if d < 1.0 { (1.0, 0.0) } else { (dx / d, dy / d) };
    let off = (radius + gap) as f64;
    ((champ.0 as f64 + ux * off).max(0.0) as u64, (champ.1 as f64 + uy * off).max(0.0) as u64)
}

type Pt = (f64, f64);

fn fdist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// The pillars as terrain (league_ornn's and league_taliyah's way): where a unit of body radius `r` may be this tick.
/// None = not in a pillar (`reach` = the pillar's radius + r round each centre). A unit that walked in since last tick
/// goes back to where it stood but keeps the part of its step along the pillar's edge (it slides round, never sticks);
/// one a pillar rose on (it was inside last tick too, or has no last place) is put straight out from that pillar's centre.
pub fn hold(pillars: &[Pt], radius: f64, last: Option<Pt>, now: Pt, r: f64) -> Option<Pt> {
    let reach = radius + r;
    let inside = |q: Pt| pillars.iter().any(|&p| fdist(p, q) < reach);
    let &p = pillars.iter().find(|&&p| fdist(p, now) < reach)?;
    if let Some(l) = last.filter(|&l| !inside(l)) {
        let (mx, my) = (now.0 - l.0, now.1 - l.1);
        let d = fdist(p, l).max(1.0);
        let (ux, uy) = ((l.0 - p.0) / d, (l.1 - p.1) / d);   // out from the pillar at the last place
        let along = mx * ux + my * uy;
        let (tx, ty) = (mx - along * ux, my - along * uy);  // the step along the edge
        let slide = (l.0 + tx + along.max(0.0) * ux, l.1 + ty + along.max(0.0) * uy);
        return Some(if inside(slide) { l } else { slide });
    }
    let d = fdist(p, now);
    let (ux, uy) = if d < 1.0 { (1.0, 0.0) } else { ((now.0 - p.0) / d, (now.1 - p.1) / d) };
    Some((p.0 + ux * (reach + 1.0), p.1 + uy * (reach + 1.0)))
}

/// 这些 buff 里无视地形的那个（`ignore_wall`）的名字：英雄联盟里英雄造的墙也是地形，斯卡纳的以绪塔尔冲击、凯隐的掠影步这类
/// 无视地形的位移穿得过去（2026-11-12，用户：「我们的蝎子能穿墙吗」「不能的话就改 联盟的可以穿墙」）。
pub fn ghost_of(buffs: impl IntoIterator<Item = BuffV1>) -> Option<String> {
    buffs.into_iter().find(|b| b.ignore_wall).map(|b| b.name().to_string())
}

fn has(e: &StableEntity<'_, '_>, name: &str) -> bool {
    e.any_buff(|b| b.name() == name)
}

/// What a buff on him or a unit holds (a stat change on top of the base).
fn stat_buff(name: &str, ticks: usize, f: impl FnOnce(&mut BuffV1)) -> BuffV1 {
    let mut b = BuffV1::timed(name, ticks);
    f(&mut b);
    b
}

// ===================== 被动 =====================

/// One Subjugate: whom, when it started, the next drain tick.
#[derive(Clone, Debug)]
struct Drain {
    id: usize,
    start: usize,
    next: usize,
}

/// External healing observed between ticks, excluding max-HP jumps (level-up/items) and our own already-amplified heals.
pub fn external_heal_rise(
    prev_hp: usize,
    prev_max: usize,
    hp: usize,
    max_hp: usize,
    own_heals: usize,
) -> usize {
    if prev_hp == 0 || hp <= prev_hp {
        return 0;
    }
    let max_gain = max_hp.saturating_sub(prev_max);
    (hp - prev_hp).saturating_sub(max_gain).saturating_sub(own_heals)
}

/// One drain dealt on the last update, healed on this one (0.1.1): the champion, its health+shield before the drain,
/// the expected post-MR damage cap; for the first drain of a Subjugate also what it stole.
#[derive(Clone, Debug)]
struct Queued {
    id: usize,
    guard0: usize,
    cap: usize,
    stole: Option<(i32, i32)>,
}

/// Standing ice pillars + last known positions of units around them (shared with dead-caster Pulse).
#[derive(Clone, Default)]
struct PillarField {
    pillars: Vec<((u64, u64), usize)>,
    last_pos: Vec<(usize, Pt)>,
    n_push: usize,
    n_through: usize,
}

impl PillarField {
    fn step(&mut self, sim: &mut StableSim<'_>, me: usize, team: usize, p: &Params, tick: usize) {
        self.pillars.retain(|&(_, until)| tick < until);
        if self.pillars.is_empty() {
            self.last_pos.clear();
            return;
        }
        let centres: Vec<Pt> = self.pillars.iter().map(|&(c, _)| (c.0 as f64, c.1 as f64)).collect();
        let radius = p.e_wall as f64;
        let slow_r = p.e_r as f64;
        let do_slow = tick % 5 == 0 && p.e_slow > 0;
        let mut moves = Vec::new();
        let mut slowed = Vec::new();
        let mut seen = Vec::new();
        for i in 0..sim.entity_count() {
            let Some(u) = sim.entity_at(i) else { continue };
            if !u.is_alive() {
                continue;
            }
            match u.kind() {
                Some(EntityKindV1::Champion | EntityKindV1::Minion | EntityKindV1::Jungle | EntityKindV1::Epic
                     | EntityKindV1::Summon) => {}
                _ => continue,
            }
            let id = u.id();
            let now = (u.pos().0 as f64, u.pos().1 as f64);
            let r = match u.radius() as f64 { r if r > 0.0 => r, _ => BODY };
            if do_slow && u.team() != team && u.is_targetable()
                && centres.iter().any(|&c| fdist(c, now) <= slow_r + r)
            {
                slowed.push(id);
            }
            if u.kind() == Some(EntityKindV1::Epic) {
                continue;
            }
            let last = self.last_pos.iter().find(|&&(k, _)| k == id).map(|&(_, q)| q);
            if let Some(buff) = ghost_of((0..u.buff_count()).filter_map(|i| u.buff_at(i))) {
                let into = centres.iter().any(|&c| fdist(c, now) < radius + r);
                if into && last.is_none_or(|l| centres.iter().all(|&c| fdist(c, l) >= radius + r)) {
                    self.n_through += 1;
                    if self.n_through <= 40 || self.n_through % 500 == 0 {
                        wlog(format!("{} THROUGH {} ignores terrain ({buff}) - walks through a pillar at ({:.0}, {:.0}) ({} in all)",
                                     head(sim, me), name_of(sim, id), now.0, now.1, self.n_through));
                    }
                }
                seen.push((id, now));
                continue;
            }
            let at = match hold(&centres, radius, last, now, r) {
                Some(q) => {
                    moves.push((id, q, last.is_some_and(|l| centres.iter().all(|&c| fdist(c, l) >= radius + r))));
                    q
                }
                None => now,
            };
            seen.push((id, at));
        }
        for (id, (x, y), walked_in) in moves {
            sim.entity_set_pos(id, x.max(0.0).round() as u64, y.max(0.0).round() as u64);
            self.n_push += 1;
            if self.n_push <= 40 || self.n_push % 500 == 0 {
                wlog(format!("{} {} {} kept out of a pillar at ({x:.0}, {y:.0}) ({} in all)", head(sim, me),
                             if walked_in { "HOLD" } else { "PUSH" }, name_of(sim, id), self.n_push));
            }
        }
        for id in slowed {
            let mut b = BuffV1::timed(E_SLOW, 8);
            b.move_speed_mult = -(p.e_slow as i32);
            sim.entity_remove_buff(id, E_SLOW);
            sim.add_buff(id, &b);
        }
        self.last_pos = seen;
    }
}

struct DeadPillars {
    field: PillarField,
    p: Params,
    team: usize,
}

static DEAD: LazyLock<Mutex<HashMap<(u64, usize), DeadPillars>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT_SIM: AtomicU64 = AtomicU64::new(1);

fn queue_pulse(sim: &mut StableSim<'_>, me: usize, sim_no: u64) -> bool {
    sim.queue_effect(&format!("{ID}:pulse"), AttackTypeV1::Skill, me, &InputTargetV1::pos(sim_no, 0), 1)
}

/// Keeps standing pillars blocking and slowing even after Trundle dies (dead passives do not tick in TFM2).
struct Pulse;

impl StableEffectType for Pulse {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, caster: usize, input: InputTargetV1) {
        let key = (input.x, caster);
        if sim.get_entity(caster).is_some_and(|e| e.is_alive()) {
            return;
        }
        let Some(mut d) = DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&key) else { return };
        d.field.step(sim, caster, d.team, &d.p, sim.tick());
        if !d.field.pillars.is_empty() {
            DEAD.lock().unwrap_or_else(|e| e.into_inner()).insert(key, d);
            queue_pulse(sim, caster, key.0);
        }
    }
}

/// 冰封领域刚挂上（这一拍有、上一拍没有）：一次 W 只算一次。
pub fn domain_started(was_on: bool, on: bool) -> bool {
    on && !was_on
}

/// 每个特朗德尔一份：参数、冰面、冰柱、吸取，和日志计数。
#[derive(Clone, Default)]
struct Troll {
    p: Params,
    sim: u64,
    me: usize,
    team: usize,
    /// 上一拍他身上有没有冰封领域（日志只在刚挂上时写一行）。
    domain_on: bool,
    /// His health & max health at the end of last tick (the domain's heal amplifier reads external rises only).
    last_hp: usize,
    last_max_hp: usize,
    /// Already-amplified self heals queued via `sim.heal` on the prior tick (excluded from next tick's amplifier).
    own_heals: usize,
    /// Enemy units near him last tick: (id, max health).
    near: Vec<(usize, usize)>,
    /// Standing pillars + last positions.
    field: PillarField,
    drains: Vec<Drain>,
    /// The drains dealt on the last update: they land at the end of that tick, he heals what they took on this one.
    queued: Vec<Queued>,
    n_tribute: usize,
    n_domain: usize,
    n_pillar: usize,
    n_chomp: usize,
    n_drain: usize,
}

impl Troll {
    /// 冰面跟着他走：身上挂着 w_on 就算在冰面上。
    fn on_domain(&self, sim: &StableSim<'_>, me: usize) -> bool {
        sim.get_entity(me).is_some_and(|e| e.any_buff(|b| b.name() == W_ON))
    }

    /// A heal on him (amplified on the domain), recorded in `own_heals` so the amplifier never re-amplifies it next tick.
    fn heal_me(&mut self, sim: &mut StableSim<'_>, me: usize, amount: usize, on_domain: bool) -> usize {
        let h = amped(amount, on_domain, self.p.w_amp);
        if h > 0 {
            sim.heal(me, me, h);
            self.own_heals = self.own_heals.saturating_add(h);
        }
        h
    }

    /// 冰封领域：攻速、移速、回血在数据的 w_on 上，这里只记日志、回答他在不在冰面上（回血放大、贡品翻倍用）。
    fn domain(&mut self, sim: &mut StableSim<'_>, me: usize) -> bool {
        let on = self.on_domain(sim, me);
        if domain_started(self.domain_on, on) {
            self.n_domain += 1;
            if often(self.n_domain) {
                let left = sim.get_entity(me).and_then(|e| {
                    (0..e.buff_count()).filter_map(|i| e.buff_at(i)).find(|b| b.name() == W_ON).map(|b| b.duration_tick)
                });
                wlog(format!("{} DOMAIN on him for {} ticks ({} in all), the ice moving with him", head(sim, me),
                             left.unwrap_or(0), self.n_domain));
            }
        }
        self.domain_on = on;
        on
    }

    /// The enemy units around him: King's Tribute for those that fell since last tick, Chomp's steal on the bitten.
    fn around(&mut self, sim: &mut StableSim<'_>, me: usize, inside: bool) {
        let Some(e) = sim.get_entity(me) else { return };
        let (team, at, attack) = (e.team(), e.pos(), e.stat().attack);
        for (id, max_hp) in std::mem::take(&mut self.near) {
            if sim.get_entity(id).is_some_and(|u| u.is_alive()) {
                continue;
            }
            let h = tribute(&self.p, max_hp, inside);
            if h > 0 {
                sim.heal(me, me, h);
                self.own_heals = self.own_heals.saturating_add(h);
            }
            self.n_tribute += 1;
            if often(self.n_tribute) {
                wlog(format!("{} TRIBUTE {} fell near him: +{h}{} ({} in all)", head(sim, me), name_of(sim, id),
                             if inside { " (on the domain)" } else { "" }, self.n_tribute));
            }
        }
        let r2 = self.p.p_r.saturating_mul(self.p.p_r);
        let mut bitten = Vec::new();
        for i in 0..sim.entity_count() {
            let Some(u) = sim.entity_at(i) else { continue };
            if u.team() == team || !u.is_alive() {
                continue;
            }
            match u.kind() {
                Some(EntityKindV1::Champion | EntityKindV1::Minion | EntityKindV1::Jungle | EntityKindV1::Epic
                     | EntityKindV1::Summon) => {}
                _ => continue,
            }
            if dist2(at, u.pos()) <= r2 {
                self.near.push((u.id(), u.hp().1));
            }
            if has(&u, Q_MARK) {
                bitten.push((u.id(), u.stat().attack));
            }
        }
        for (id, its_attack) in bitten {
            sim.entity_remove_buff(id, Q_MARK);
            let (gain, loss) = chomp(&self.p, its_attack);
            sim.entity_remove_buff(me, Q_TAKE);
            sim.add_buff(me, &stat_buff(Q_TAKE, self.p.q_t, |b| b.attack = gain));
            sim.entity_remove_buff(id, Q_LOSE);
            sim.add_buff(id, &stat_buff(Q_LOSE, self.p.q_t, |b| b.attack = -loss));
            self.n_chomp += 1;
            if often(self.n_chomp) {
                wlog(format!("{} CHOMP {} (attack {its_attack}): him +{gain} (attack {attack}), it -{loss} ({} in all)",
                             head(sim, me), name_of(sim, id), self.n_chomp));
            }
        }
    }

    /// Pillar of Ice: a pillar behind each champion marked at one; blocks and slows from the pillar's real centre.
    fn pillars(&mut self, sim: &mut StableSim<'_>, me: usize, tick: usize) {
        let Some(e) = sim.get_entity(me) else { return };
        let (team, at) = (e.team(), e.pos());
        self.team = team;
        let marked: Vec<(usize, (u64, u64))> = (0..sim.champion_count())
            .map(|i| sim.champion_id_at(i))
            .filter_map(|id| sim.get_entity(id).filter(|c| c.team() != team && has(c, E_AT)).map(|c| (id, c.pos())))
            .collect();
        let mut risen = false;
        for (id, pos) in marked {
            sim.entity_remove_buff(id, E_AT);
            if risen {
                continue;   // one pillar a cast: the first champion marked sets it
            }
            risen = true;
            let spot = pillar_spot(at, pos, self.p.e_wall, PILLAR_GAP);
            self.field.pillars.push((spot, tick + self.p.e_t));
            sim.play_view_effect(E_PILLAR, me, &InputTargetV1::pos(spot.0, spot.1), 0, 0, 0);
            self.n_pillar += 1;
            if often(self.n_pillar) {
                wlog(format!("{} PILLAR behind {} at ({}, {}) for {} ticks ({} in all)", head(sim, me), name_of(sim, id),
                             spot.0, spot.1, self.p.e_t, self.n_pillar));
            }
        }
        self.field.step(sim, me, team, &self.p, tick);
    }

    /// One drain of Subjugate: pct% of the champion's maximum health as magic damage (skipped if untargetable).
    fn drain(&mut self, sim: &mut StableSim<'_>, me: usize, id: usize, pct: usize, stole: Option<(i32, i32)>) {
        let Some(c) = sim.get_entity(id).filter(|c| c.is_alive() && c.is_targetable()) else { return };
        let (hp0, max) = c.hp();
        let shield0 = c.shield();
        let mr = c.stat().magic_resistance;
        let amount = share(max, pct);
        let cap = (amount * 100 / (100 + mr)).max(1);
        sim.deal_damage_typed(me, id, amount, DamageTypeV1::Ap, AttackTypeV1::Skill);
        self.queued.push(Queued { id, guard0: hp0 + shield0, cap, stole });
    }

    /// The drains dealt on the last update have landed: he heals what each took (including shields, capped at post-MR drain).
    fn settle(&mut self, sim: &mut StableSim<'_>, me: usize, inside: bool) {
        for q in std::mem::take(&mut self.queued) {
            let now = sim.get_entity(q.id).filter(|c| c.is_alive()).map(|c| c.hp().0 + c.shield());
            let lost = drained(q.guard0, now, q.cap);
            let healed = self.heal_me(sim, me, lost, inside);
            if let Some((d, m)) = q.stole {
                self.n_drain += 1;
                if often(self.n_drain) {
                    wlog(format!("{} SUBJUGATE {}: stole {d} defence / {m} magic resistance, drained {lost} of {} (+{healed}) \
                                  ({} in all)", head(sim, me), name_of(sim, q.id), q.cap, self.n_drain));
                }
            }
        }
    }

    /// Subjugate: a new `r_drain` steals the champion's own defence and magic resistance and drains it at once, then
    /// every r_p ticks for r_t.
    fn subjugate(&mut self, sim: &mut StableSim<'_>, me: usize, tick: usize) {
        let Some(e) = sim.get_entity(me) else { return };
        let team = e.team();
        let fresh: Vec<(usize, StatV1)> = (0..sim.champion_count())
            .map(|i| sim.champion_id_at(i))
            .filter(|id| !self.drains.iter().any(|d| d.id == *id))
            .filter_map(|id| sim.get_entity(id).filter(|c| c.team() != team && c.is_alive() && has(c, R_DRAIN))
                .map(|c| (id, c.stat())))
            .collect();
        for (id, st) in fresh {
            let (d, m) = (share(st.defence, self.p.r_steal) as i32, share(st.magic_resistance, self.p.r_steal) as i32);
            let keep = self.p.r_t + self.p.r_keep;
            sim.entity_remove_buff(id, R_LOSE);
            sim.add_buff(id, &stat_buff(R_LOSE, keep, |b| {
                b.defence = -d;
                b.magic_resistance = -m;
            }));
            sim.entity_remove_buff(me, R_TAKE);
            sim.add_buff(me, &stat_buff(R_TAKE, keep, |b| {
                b.defence = d;
                b.magic_resistance = m;
            }));
            // the SUBJUGATE line is written when this first drain lands (settle, next update)
            self.drain(sim, me, id, self.p.r_pct0, Some((d, m)));
            self.drains.push(Drain { id, start: tick, next: tick + self.p.r_p });
        }
        let mut done = Vec::new();
        for k in 0..self.drains.len() {
            let Drain { id, start, next } = self.drains[k].clone();
            let alive = sim.get_entity(id).is_some_and(|c| c.is_alive() && has(&c, R_DRAIN));
            if !alive || tick > start + self.p.r_t {
                done.push(k);
                continue;
            }
            if alive && tick >= next && next <= start + self.p.r_t {
                self.drain(sim, me, id, self.p.r_pct, None);
                self.drains[k].next = next + self.p.r_p;
            }
        }
        for k in done.into_iter().rev() {
            self.drains.remove(k);
        }
    }
}

impl StablePassive for Troll {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        if self.sim == 0 {
            self.sim = NEXT_SIM.fetch_add(1, Ordering::Relaxed);
        }
        self.me = me;
        let (team, (hp, max_hp)) = sim.get_entity(me).map_or((0, (0, 0)), |e| (e.team(), e.hp()));
        self.team = team;
        self.domain_on = false;
        self.near.clear();
        self.drains.clear();
        self.queued.clear();
        self.own_heals = 0;
        self.last_hp = hp;
        self.last_max_hp = max_hp;
        wlog(format!("{} SPAWN: the add-on's Trundle (player {player}, team {team}), {:?}", head(sim, me), self.p));
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, me: usize) {
        let tick = sim.tick();
        if let Some(d) = DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&(self.sim, me)) {
            self.field = d.field;
        }
        self.pillars(sim, me, tick);
        if !sim.get_entity(me).is_some_and(|e| e.is_alive()) {
            self.domain_on = false;
            self.near.clear();
            self.queued.clear(); // he fell before his last drain landed: no heal for it
            self.own_heals = 0;
            self.last_hp = 0;
            self.last_max_hp = 0;
            return;
        }
        let inside = self.domain(sim, me);
        // the domain's amplifier: amplify ONLY external healing (never level-up max HP jumps or our own already-amped heals)
        let (mut hp, max_hp) = sim.get_entity(me).map_or((0, 0), |e| e.hp());
        let rise = external_heal_rise(self.last_hp, self.last_max_hp, hp, max_hp, self.own_heals);
        self.own_heals = 0;
        if inside && rise > 0 {
            let extra = rise * self.p.w_amp / 100;
            if extra > 0 {
                let new_hp = (hp + extra).min(max_hp);
                if new_hp > hp && sim.entity_set_hp(me, new_hp) {
                    hp = new_hp;
                }
            }
        }
        self.settle(sim, me, inside);
        self.around(sim, me, inside);
        self.subjugate(sim, me, tick);
        let (cur_hp, cur_max) = sim.get_entity(me).map_or((hp, max_hp), |e| e.hp());
        self.last_hp = cur_hp.max(hp);
        self.last_max_hp = cur_max;
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, _: usize) {
        self.domain_on = false;
        self.near.clear();
        self.queued.clear();
        self.own_heals = 0;
        self.last_hp = 0;
        self.last_max_hp = 0;
        if self.field.pillars.is_empty() {
            return;
        }
        let key = (self.sim, self.me);
        let dead = DeadPillars { field: std::mem::take(&mut self.field), p: self.p.clone(), team: self.team };
        {
            let mut map = DEAD.lock().unwrap_or_else(|e| e.into_inner());
            if map.len() > 256 {
                map.retain(|&(s, _), _| s + 64 >= self.sim);
            }
            map.insert(key, dead);
        }
        if !queue_pulse(sim, self.me, self.sim) {
            if let Some(d) = DEAD.lock().unwrap_or_else(|e| e.into_inner()).remove(&key) {
                self.field = d.field;
            }
        }
    }
}

// ===================== 注册 =====================

/// Everything this add-on registers, into `module`: its own DLL's (`init`) or league_addons' (all add-ons in one).
pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (King's Tribute, a fixed domain, terrain pillars, League's Chomp and Subjugate) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_passive(format!("{ID}:troll"), Troll::default());
    module.add_native_effect(format!("{ID}:pulse"), Pulse);
    host.log(LogLevel::Info, "league_trundle loaded (King's Tribute, a fixed domain, terrain pillars, League's Chomp and Subjugate).");
}

#[cfg_attr(league_bundle, allow(dead_code))]
fn init(host: &StableHost) -> StableMod {
    let mut module = StableMod::new(ID);
    register(host, &mut module);
    module
}

// league_addons compiles this file as one of its modules and registers it with the others
#[cfg(not(league_bundle))]
declare_stable_mod!(init, requires = 10);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_w_counts_once_while_it_lasts() {
        // 一次 W：挂上的那一拍算一次，挂着的时候不再算，掉了再挂才是下一次
        let ticks = [false, true, true, true, false, false, true, true];
        let mut was = false;
        let starts: Vec<usize> = ticks.iter().enumerate().filter_map(|(i, &on)| {
            let s = domain_started(was, on);
            was = on;
            s.then_some(i)
        }).collect();
        assert_eq!(starts, [1, 6]);
    }

    #[test]
    fn params_come_from_the_champion_data() {
        let p = parse_params(r#"{"e_wall":12000,"p_pct":7,"r_steal":30,"x":1}"#);
        assert_eq!((p.e_wall, p.p_pct, p.r_steal), (12000, 7, 30));
        assert_eq!(p.w_r, Params::default().w_r);
        assert_eq!(parse_params("{}"), Params::default());
    }

    #[test]
    fn the_tribute_is_a_share_of_the_fallen_and_doubles_on_the_domain() {
        let p = Params::default();
        assert_eq!(tribute(&p, 2000, false), 100);
        assert_eq!(tribute(&p, 2000, true), 250);   // x2, then +25%
        assert_eq!(tribute(&p, 10, false), 1);
        assert_eq!(tribute(&p, 0, false), 0);
    }

    #[test]
    fn chomp_takes_a_share_and_the_bitten_loses_half() {
        let p = Params::default();
        assert_eq!(chomp(&p, 100), (20, 10));
        assert_eq!(chomp(&p, 3), (1, 1));
        assert_eq!(chomp(&p, 0), (0, 0));
    }

    #[test]
    fn a_pillar_rises_behind_its_champion() {
        // Trundle at x 0, the champion at x 20000: the pillar's centre further right, its edge PILLAR_GAP past the champion
        assert_eq!(pillar_spot((0, 50000), (20000, 50000), 9000, 7000), (36000, 50000));
        assert_eq!(pillar_spot((20000, 50000), (20000, 50000), 9000, 7000), (36000, 50000));   // on the spot: to the right
        // the champion itself is not in it (its body: BODY): it is walled off, not pushed
        let c = (36000.0, 50000.0);
        assert_eq!(hold(&[c], 9000.0, Some((20000.0, 50000.0)), (20000.0, 50000.0), BODY), None);
    }

    #[test]
    fn a_unit_cannot_walk_through_a_pillar() {
        let p = [(50000.0, 50000.0)];
        let (radius, r) = (9000.0, 6000.0);
        // walking straight at it from the left: every step it is sent back where it stood, tick after tick
        let mut at = (30000.0, 50000.0);
        for _ in 0..200 {
            let step = (at.0 + 1000.0, at.1);
            at = hold(&p, radius, Some(at), step, r).unwrap_or(step);
            assert!(fdist(at, p[0]) >= radius + r - 1e-6, "walked into the pillar: {at:?}");
        }
        assert!(at.0 < 50000.0, "got past it: {at:?}");
        // a step that also runs along the edge keeps that part: it slides round instead of sticking
        let l = (35000.0, 50000.0);
        let q = hold(&p, radius, Some(l), (36000.0, 49000.0), r).unwrap();
        assert!(q.1 < 50000.0 && fdist(q, p[0]) >= radius + r - 1e-6, "{q:?}");
        // far away: free
        assert_eq!(hold(&p, radius, Some((0.0, 0.0)), (1000.0, 0.0), r), None);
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
    fn a_pillar_rising_on_a_unit_puts_it_outside() {
        let p = [(50000.0, 50000.0)];
        let q = hold(&p, 9000.0, None, (52000.0, 50000.0), 6000.0).unwrap();
        assert!((q.0 - 65001.0).abs() < 1e-6 && q.1 == 50000.0, "{q:?}");
        let q = hold(&p, 9000.0, Some((51000.0, 50000.0)), (52000.0, 50000.0), 6000.0).unwrap();   // inside last tick too
        assert!((q.0 - 65001.0).abs() < 1e-6, "{q:?}");
    }

    #[test]
    fn the_domain_amplifies_heals() {
        assert_eq!(amped(100, true, 25), 125);
        assert_eq!(amped(100, false, 25), 100);
        // Level-up max-HP increase (+110) must NOT be treated as a heal
        assert_eq!(external_heal_rise(1000, 1200, 1110, 1310, 0), 0);
        // Own already-amplified heal (+125) must NOT be re-amplified on the next tick
        assert_eq!(external_heal_rise(1000, 1200, 1125, 1200, 125), 0);
        // Genuine external heal (+200) on top of own heal (+125) amplifies ONLY the external 200
        assert_eq!(external_heal_rise(800, 1200, 1125, 1200, 125), 200);
    }

    #[test]
    fn a_drain_heals_what_it_took_once_it_landed() {
        // the 11-03 night logs: 43 of 43 SUBJUGATE lines `drained 0 (+0)` - the damage is only queued and lands at the end
        // of the tick, so the health read right after the call is the health before it
        let p = Params::default();
        let (hp0, max, mr_cut) = (1500usize, 2000usize, 30usize);
        let amount = share(max, p.r_pct0);
        assert_eq!(amount, 200);
        assert_eq!(drained(hp0, Some(hp0), amount), 0, "0.1.0's read in the same tick");
        // the host lands it (after magic resistance) before the next update reads it
        let landed = hp0 - amount * (100 - mr_cut) / 100;
        assert_eq!(drained(hp0, Some(landed), amount), 140);
        assert_eq!(amped(drained(hp0, Some(landed), amount), true, p.w_amp), 175);
        // another hit landed on it in the same tick: only the drain's own amount is his
        assert_eq!(drained(hp0, Some(landed - 500), amount), amount);
        // it died of it (its entity gone or dead by the next update): all it had, at most the amount
        assert_eq!(drained(90, None, amount), 90);
        assert_eq!(drained(900, None, amount), amount);
        // healed in between: nothing taken
        assert_eq!(drained(hp0, Some(hp0 + 50), amount), 0);
    }

    #[test]
    fn names_are_the_data_s() {
        for n in [W_ON, E_AT, Q_MARK, Q_TAKE, Q_LOSE, R_DRAIN, R_TAKE, R_LOSE] {
            assert!(n.starts_with("league_trundle_"), "{n}");
        }
    }
}
