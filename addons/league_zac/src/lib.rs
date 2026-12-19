//! 扎克扩展包（用户选：「粘液回血 + 扩展包复活」）：主包数据做不到的细胞分裂复活。
//!
//! `mod.override_info` 把主包的扎克换成 `override/` 里的副本（tools/kit/build_zac.py 的 native=1）：数据和主包一样，只是
//! 被动挂本包的 `league_zac:split`，普攻第一次挂上一个每 2 tick 看一次的监视（一命一次），按本包给的标记播化开、一滩、重新聚起。
//!
//! - **细胞分裂**：每 `split_cd` tick 一次（阵亡不重置），受到致命伤害时不倒下（本包一直挂着「不死」`league_zac_p_guard`，
//!   生命停在 1 就触发），化成一滩 `split_t` tick：生命设成最大生命的 `split_hp`%（英雄联盟：四块小黏液，存活的越多复活时
//!   生命越多），定身、禁普攻、禁技能，本包自己挂上 `league_zac_split_form`（`split_t` tick，纯标记）；主包数据看到
//!   `league_zac_split_go` 播化开、挂一滩的标记 `league_zac_split_on` 和双抗降低 `league_zac_split_def`、每 30 tick
//!   续一次一滩的动作（两个一滩标记有一个在就续）。这一滩被打掉就是他阵亡（击杀算打掉它的人）；撑过 `split_t` tick 就挂 `league_zac_split_end`，数据播
//!   重新聚起，他带着这一滩剩下的生命继续打。别人给的「不死」在身上时不触发。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_zac.log`，每次启动游戏重写。

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use mod_api_stable::*;

#[cfg(windows)]
pub mod view;

/// 一滩的标记（都不带属性）：主包数据的 `split_on`、本包自己挂的 `split_form`。显示钩子见到任一个就把 idle / hit 换成一滩。
/// 用户 2026-10-24「扎克变细胞的时候 还能变回英雄原来的样子？」：以前 `split_on` 同时带着双抗降低，游戏里化开没几 tick 它就
/// 不在他身上了（显示世界只见到 `split_hold`），一滩的续播停了、显示钩子也认不出，他就站回扎克的样子。
pub const FORMS: [&str; 2] = ["league_zac_split_on", "league_zac_split_form"];

const ID: &str = "league_zac";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_zac") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 「不死」挂多久、多久续一次。
pub const GUARD_T: usize = 30;
pub const GUARD_EVERY: usize = 10;
/// 主包数据读标记的余量：数据的监视每 2 tick 看一次。
pub const FLAG_T: usize = 6;

fn sn(x: &str) -> String {
    format!("league_zac_{x}")
}

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_ZAC_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_zac.log");
        }
    }
    PathBuf::from("league_zac.log")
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

// ===================== 参数 =====================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    pub split_t: usize,
    pub split_cd: usize,
    pub split_hp: usize,
    /// R Let's Bounce!: the knock back (speed x ticks), a landing's damage (flat + % AP) and the later landings' share (%).
    pub r_kb: usize,
    pub r_kb_t: usize,
    pub r_dmg: usize,
    pub r_ap: usize,
    pub r_k: usize,
}

impl Default for Params {
    fn default() -> Self {
        Params { split_t: 360, split_cd: 18000, split_hp: 40, r_kb: 400, r_kb_t: 60, r_dmg: 90, r_ap: 50, r_k: 50 }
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
            "split_t" => p.split_t = v,
            "split_cd" => p.split_cd = v,
            "split_hp" => p.split_hp = v,
            "r_kb" => p.r_kb = v,
            "r_kb_t" => p.r_kb_t = v,
            "r_dmg" => p.r_dmg = v,
            "r_ap" => p.r_ap = v,
            "r_k" => p.r_k = v,
            _ => {}
        }
    }
    p
}

// ===================== 计算（单元测试用） =====================

/// 一滩的生命：最大生命的 `split_hp`%，至少 1。
pub fn puddle_hp(max: usize, p: &Params) -> usize {
    (max * p.split_hp / 100).max(1)
}

/// 名字是不是本包的「不死」（别的「不死」在身上时不触发）。
pub fn ours(name: &str) -> bool {
    name == sn("p_guard")
}

pub fn other_undying(names_undying: &[(String, bool)]) -> bool {
    names_undying.iter().any(|(name, undying)| *undying && !ours(name))
}

// ===================== R 动感弹球：每个敌人只在第一次被砸中时击退 =====================

/// 副本里每次落地给砸到的敌人挂的记号（3 tick）：第一跳的、之后几跳的。
pub const R_FIRST: &str = "league_zac_r_m1";
pub const R_LATER: &str = "league_zac_r_m2";
/// 这么久没有新的记号，这次大招就算结束（四跳共 148 tick，下一次大招在 60 秒冷却之后）。
pub const R_CAST_GAP: usize = 200;

/// 这一 tick 身上有记号的敌人 `marked`（编号，是不是之后几跳的记号）里，哪些是这次大招第一次被砸中、而且是被之后几跳
/// 砸中的（数据只给第一跳做了击退和全额伤害）；`hit` 是这次大招已经砸过的人，会被更新。
pub fn newcomers(hit: &mut Vec<usize>, marked: &[(usize, bool)]) -> Vec<usize> {
    let mut out = Vec::new();
    for &(id, later) in marked {
        if !hit.contains(&id) {
            hit.push(id);
            if later {
                out.push(id);
            }
        }
    }
    out
}

/// 之后几跳只打了 `r_k`%：第一次被砸中的人补上剩下的（魔法伤害，减免前）。
pub fn rest_of_the_blow(p: &Params, ap: usize) -> usize {
    (p.r_dmg + p.r_ap * ap / 100) * (100usize.saturating_sub(p.r_k)) / 100
}

// ===================== 被动 =====================

fn buffs(sim: &StableSim<'_>, id: usize) -> Vec<BuffV1> {
    sim.get_entity(id).map_or_else(Vec::new, |e| (0..e.buff_count()).filter_map(|i| e.buff_at(i)).collect())
}

#[derive(Clone, Default)]
struct Split {
    p: Params,
    me: usize,
    /// 下一次能分裂的 tick（跨命保留）。
    ready_at: usize,
    /// 化成一滩的 tick（不在一滩里时 None）。
    split: Option<usize>,
    next_guard: usize,
    /// 这条命里见过他 1 血以上（0.6.4 开局第 0 tick 读到的血量是 0，那不是致命伤）。
    alive_seen: bool,
    /// 这次大招已经砸过的敌人，和最后一次看到落地记号的 tick。
    r_hit: Vec<usize>,
    r_seen: usize,
}

impl Split {
    /// R's landings: an enemy a later landing hits for the first time this cast is knocked back and takes the rest of
    /// the full damage, as League's first hit on every enemy (the data does it for the first landing only).
    fn bounce(&mut self, sim: &mut StableSim<'_>, me: usize, now: usize) {
        let team = sim.get_entity(me).map_or(usize::MAX, |e| e.team());
        let marked: Vec<(usize, bool)> = (0..sim.entity_count())
            .filter_map(|i| sim.entity_at(i))
            .filter(|u| u.team() != team && u.is_alive())
            .filter_map(|u| {
                let mut found = None;
                for b in (0..u.buff_count()).filter_map(|i| u.buff_at(i)) {
                    match b.name() {
                        R_FIRST => found = found.or(Some(false)),
                        R_LATER => found = Some(true),
                        _ => {}
                    }
                }
                found.map(|later| (u.id(), later))
            })
            .collect();
        if marked.is_empty() {
            return;
        }
        if now > self.r_seen + R_CAST_GAP {
            self.r_hit.clear();
        }
        self.r_seen = now;
        let ap = sim.get_entity(me).map_or(0, |e| e.stat().magic_power.max(0) as usize);
        let rest = rest_of_the_blow(&self.p, ap);
        for id in newcomers(&mut self.r_hit, &marked) {
            sim.entity_knockback(me, id, self.p.r_kb, self.p.r_kb_t);
            if rest > 0 {
                sim.deal_damage_typed(me, id, rest, DamageTypeV1::Ap, AttackTypeV1::Skill);
            }
            if let Some(k) = counted("bounce") {
                wlog(format!("{} BOUNCE #{k}: #{id} first hit by a later landing - knocked back {} x {} ticks, +{rest} magic",
                             head(sim, me), self.p.r_kb, self.p.r_kb_t));
            }
        }
    }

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

    fn lock_puddle(&self, sim: &mut StableSim<'_>, me: usize, ticks: u64) {
        if ticks == 0 {
            return;
        }
        // 大招的 r_on 带 cc_immune，必须先摘掉否则定身/禁攻/禁技能会被免疫挡住
        sim.entity_remove_buff(me, &sn("r_on"));
        let present: Vec<u32> = sim
            .get_entity(me)
            .map(|e| (0..e.cc_count()).filter_map(|i| e.cc_at(i)).map(|c| c.kind).collect())
            .unwrap_or_default();
        for kind in [CcKindV1::Bind, CcKindV1::BlockSkill, CcKindV1::BlockAttack] {
            if !present.contains(&kind.code()) {
                sim.apply_cc(me, &CcV1::of_kind(kind, ticks));
            }
        }
    }

    fn melt(&mut self, sim: &mut StableSim<'_>, me: usize, now: usize) {
        let max = sim.get_entity(me).map_or(0, |e| e.hp().1);
        let hp = puddle_hp(max, &self.p);
        self.split = Some(now);
        self.ready_at = now + self.p.split_cd;
        sim.entity_remove_buff(me, &sn("p_guard"));
        for r_flag in ["r_on", "r_first", "r_fin", "h1", "h2", "h3"] {
            sim.entity_remove_buff(me, &sn(r_flag));
        }
        sim.entity_set_hp(me, hp);
        sim.add_buff(me, &BuffV1::timed(&sn("split_go"), FLAG_T));
        sim.entity_remove_buff(me, FORMS[1]);
        sim.add_buff(me, &BuffV1::timed(FORMS[1], self.p.split_t + FLAG_T));
        self.lock_puddle(sim, me, self.p.split_t as u64);
        if let Some(k) = counted("split") {
            wlog(format!("{} SPLIT #{k}: lethal damage caught at 1 hp, the puddle holds {hp} / {max} hp for {} ticks",
                         head(sim, me), self.p.split_t));
        }
    }

    fn reform(&mut self, sim: &mut StableSim<'_>, me: usize) {
        self.split = None;
        sim.entity_remove_buff(me, FORMS[1]);
        sim.add_buff(me, &BuffV1::timed(&sn("split_end"), FLAG_T));
        if let Some(k) = counted("reform") {
            let (hp, max) = sim.get_entity(me).map_or((0, 0), |e| e.hp());
            wlog(format!("{} REFORM #{k}: whole again with the puddle's {hp} / {max} hp", head(sim, me)));
        }
    }
}

impl StablePassive for Split {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        self.me = me;
        self.split = None;
        self.next_guard = 0;
        self.alive_seen = false;
        let team = sim.get_entity(me).map_or(0, |e| e.team());
        if let Some(k) = counted("spawn") {
            wlog(format!("{} SPAWN #{k}: the add-on's Zac (player {player}, team {team}), {:?}, split ready at t={}",
                         head(sim, me), self.p, self.ready_at));
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, me: usize) {
        let now = sim.tick();
        if !sim.get_entity(me).is_some_and(|e| e.is_alive()) {
            return;
        }
        let (hp, _) = sim.get_entity(me).map_or((0, 0), |e| e.hp());
        if let Some(t0) = self.split {
            let left = (t0 + self.p.split_t).saturating_sub(now);
            if left == 0 {
                self.reform(sim, me);
            } else {
                // 防止队友净化或免控解掉细胞分裂的定身/禁攻/禁技能
                self.lock_puddle(sim, me, left as u64);
            }
            return;
        }
        self.bounce(sim, me, now);
        if hp > 1 {
            self.alive_seen = true;
        }
        if now < self.ready_at {
            return;
        }
        self.guard(sim, me, now);
        if hp <= 1 && self.alive_seen {
            let list: Vec<(String, bool)> = buffs(sim, me).iter().map(|b| (b.name().to_string(), b.undying)).collect();
            if !other_undying(&list) {
                self.melt(sim, me, now);
            }
        }
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, _: usize) {
        if self.split.take().is_some() {
            if let Some(k) = counted("destroyed") {
                wlog(format!("{} DESTROYED #{k}: the puddle was destroyed - he is dead", head(sim, self.me)));
            }
        }
    }
}

// ===================== 注册 =====================

pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (Zac: Cell Division's revive; Let's Bounce! knocks each enemy back once) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_passive(format!("{ID}:split"), Split::default());
    #[cfg(windows)]
    view::install_once();
    host.log(LogLevel::Info, "league_zac loaded (Cell Division's revive).");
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
    fn params_from_the_kit() {
        let q = parse_params(r#"{"split_cd":18000,"split_hp":40,"split_t":360}"#);
        assert_eq!(q, Params::default());
        let q = parse_params(r#"{"r_ap":40,"r_dmg":80,"r_k":60,"r_kb":500,"r_kb_t":48}"#);
        assert_eq!((q.r_kb, q.r_kb_t, q.r_dmg, q.r_ap, q.r_k), (500, 48, 80, 40, 60));
        let q = parse_params(r#"{"split_t":300}"#);
        assert_eq!(q.split_t, 300);
        assert_eq!(q.split_cd, 18000);
    }

    #[test]
    fn each_enemy_is_knocked_back_on_its_first_hit_only() {
        // League: "ones beyond the first deal 50% damage to them and do not apply the knock back"
        let mut hit = Vec::new();
        // the first landing (the data knocks back and deals the full blow): nobody left for the passive
        assert_eq!(newcomers(&mut hit, &[(7, false), (8, false)]), Vec::<usize>::new());
        // the same marks a tick later, then the second landing on #7 again and on #9 for the first time
        assert_eq!(newcomers(&mut hit, &[(7, false), (8, false)]), Vec::<usize>::new());
        assert_eq!(newcomers(&mut hit, &[(7, true), (9, true)]), vec![9]);
        assert_eq!(newcomers(&mut hit, &[(7, true), (9, true)]), Vec::<usize>::new(), "the mark's second tick");
        // the third landing: #9 again (no second knock back), #8 again
        assert_eq!(newcomers(&mut hit, &[(9, true), (8, true)]), Vec::<usize>::new());
        assert_eq!(hit, vec![7, 8, 9]);
        let p = Params::default();
        assert_eq!(rest_of_the_blow(&p, 100), 70, "the other half of 90 + 50% AP");
        assert_eq!(rest_of_the_blow(&Params { r_k: 100, ..p }, 100), 0);
        assert!(R_FIRST.len() <= BUFF_NAME_CAP && R_LATER.len() <= BUFF_NAME_CAP);
    }

    #[test]
    fn the_bounces_numbers_are_the_kits() {
        let text = include_str!("../override/league_zac.data_champion");
        let at = text.find("\"passive_ref\": \"league_zac:split\"").expect("the passive in the override");
        let body = &text[at..];
        let json = &body[body.find('{').unwrap()..=body.find('}').unwrap()];
        assert_eq!(parse_params(json), Params::default(), "{json}");
        assert!(text.contains(R_FIRST) && text.contains(R_LATER), "the landings' marks in the override");
    }

    #[test]
    fn the_puddle_holds_its_share_of_his_health() {
        let p = Params::default();
        assert_eq!(puddle_hp(2400, &p), 960);
        assert_eq!(puddle_hp(1, &p), 1);
        assert_eq!(puddle_hp(0, &p), 1);
    }

    #[test]
    fn the_forms_are_the_datas_and_this_add_ons() {
        assert_eq!(FORMS[0], sn("split_on"));
        assert_eq!(FORMS[1], sn("split_form"));
        let kit = include_str!("../../../tools/kit/build_zac.py");
        assert!(kit.contains("refresh(\"split_on\", t_)"), "split_on stays a plain flag");
        assert!(kit.contains("sw(\"split_form\", loop, NONE)"), "the loop runs on the add-on's flag too");
    }

    #[test]
    fn only_someone_elses_undying_holds_the_split_back() {
        assert!(!other_undying(&[("league_zac_p_guard".to_string(), true)]));
        assert!(other_undying(&[("league_zilean_r_rune".to_string(), true)]));
        assert!(!other_undying(&[("league_zilean_r_rune".to_string(), false)]));
    }
}
