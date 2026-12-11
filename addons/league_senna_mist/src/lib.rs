//! 赛娜附加包：被动「赦除」收集的黑雾（灵魂）死了也不掉，和英雄联盟一样（用户：「灵魂层数 这个可以做扩展包吧」）。
//!
//! 主包保持纯数据：每一层黑雾是赛娜身上一个永久的 `league_senna_mist`（攻击 +p_atk、攻击距离 +p_rng，每第二层再带 1% 暴击），
//! 叠层用一个永久的开关 `league_senna_m_odd`（有它 = 已收集的层数是单数，下一层带暴击）。引擎在她死亡时清掉身上全部 buff，
//! 数据也没有「复活时」这个时机，所以主包里黑雾每条命从零叠起。`mod.override_info` 把主包的赛娜换成 `override/` 里的副本：
//! 技能一字不改，只加了本包的被动 `league_senna_mist:keep`，它每 tick 看一次：
//!
//! - **活着**：把身上每一层 `league_senna_mist` 原样记下来（记在被动里，被动在玩家身上，死了不丢）；
//! - **少了**（死亡或复活时引擎清掉）：缺的层原样补回（同样的数值，暴击层还是暴击层），再按补回后的层数单双补上或去掉
//!   `league_senna_m_odd`，下一层照样轮到该带暴击的那一种。死着的时候也补，倒下时数值不掉。
//!
//! 黑雾只会变多（主包从不去掉一层），所以「身上比记下的少」只会是死亡清掉的。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_senna_mist.log`，每次启动游戏重写，上一次的留在 .prev.log。

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use mod_api_stable::*;

const ID: &str = "league_senna_mist";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_senna_mist") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
/// 主包的一层黑雾。
pub const MIST: &str = "league_senna_mist";
/// 主包的单双开关：有它 = 层数是单数。
pub const ODD: &str = "league_senna_m_odd";

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_SENNA_MIST_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_senna_mist.log");
        }
    }
    PathBuf::from("league_senna_mist.log")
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

// ===================== 计算 =====================

/// `kept` 里有、`have` 里没有的那些层（按完整的数值配对：暴击层只抵暴击层）。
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

/// 有这么多层时，单双开关该不该在。
pub fn odd_wanted(layers: usize) -> bool {
    layers % 2 == 1
}

/// buff 是不是叫 `name`（比字节，不做 UTF-8 检查）。
fn named(b: &BuffV1, name: &str) -> bool {
    &b.name_buf[..b.name_len.min(BUFF_NAME_CAP)] == name.as_bytes()
}

fn buffs_named(sim: &StableSim<'_>, id: usize, name: &str) -> Vec<BuffV1> {
    let mut out = Vec::new();
    if let Some(e) = sim.get_entity(id) {
        e.each_buff(|b| {
            if named(b, name) {
                out.push(*b);
            }
        });
    }
    out
}

/// 她身上的黑雾和记着的一层不差：个数、先后、每层的数值都一样。平时每 tick 都是这样，那就没有丢的也没有新的，
/// 不用把几十上百层抄出来再一层层配对（提速第 7 轮；2026-12-11 的过日采样里这个被动占全部 CPU 的 1%，一大半是每 tick
/// 抄这一份时要内存、搬内存）。
fn same_as_kept(e: &StableEntity<'_, '_>, kept: &[BuffV1]) -> bool {
    let mut layers = 0;
    let differs = e.find_buff(|b| {
        if !named(b, MIST) {
            return None;
        }
        let same = kept.get(layers).is_some_and(|k| k == b);
        layers += 1;
        (!same).then_some(())
    });
    differs.is_none() && layers == kept.len()
}

// ===================== 被动 =====================

#[derive(Clone, Default)]
struct Keep {
    /// 这一局她收集到的每一层黑雾（活着时在身上看到的）。
    kept: Vec<BuffV1>,
    /// 上一 tick 她活着：死了 / 复活的那一刻记一行日志。
    was_alive: bool,
}

impl StablePassive for Keep {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _player: usize, me: usize) {
        let Some(e) = sim.get_entity(me) else { return };
        let alive = e.is_alive();
        if alive != self.was_alive {
            wlog(format!("{} {} with {} Mist kept", head(sim, me), if alive { "ALIVE" } else { "DEAD" }, self.kept.len()));
            self.was_alive = alive;
        }
        if same_as_kept(&e, &self.kept) {
            return;
        }
        let have = buffs_named(sim, me, MIST);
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
        let odd = odd_wanted(self.kept.len());
        let has_odd = !buffs_named(sim, me, ODD).is_empty();
        if odd && !has_odd {
            sim.add_buff(me, &BuffV1::named(ODD));
        } else if !odd && has_odd {
            sim.entity_remove_buff(me, ODD);
        }
        wlog(format!(
            "{} KEEP {} Mist put back ({}), {} in all, odd {odd}",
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
        "=== {ID} v{VERSION} (Senna: her Mist kept through death) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_passive(format!("{ID}:keep"), Keep::default());
    host.log(LogLevel::Info, "league_senna_mist v1 loaded (Senna: Mist kept through death).");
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

    fn mist(crit: i32) -> BuffV1 {
        let mut b = BuffV1::named(MIST);
        b.attack = 1;
        b.crit_chance = crit;
        b
    }

    #[test]
    fn nothing_missing_while_she_keeps_them() {
        let kept = vec![mist(0), mist(1), mist(0)];
        assert!(missing(&kept, &[mist(0), mist(0), mist(1)]).is_empty());
        assert!(missing(&kept, &[mist(0), mist(1), mist(0), mist(1)]).is_empty());
    }

    #[test]
    fn a_death_puts_every_layer_back_as_it_was() {
        let kept = vec![mist(0), mist(1), mist(0), mist(1), mist(0)];
        let back = missing(&kept, &[]);
        assert_eq!(back.len(), 5);
        assert_eq!(back.iter().filter(|b| b.crit_chance == 1).count(), 2);
        assert_eq!(back[0].name(), MIST);
        // only the crit layer the body lacks comes back
        assert_eq!(missing(&kept, &[mist(0), mist(0), mist(0), mist(1)]), vec![mist(1)]);
    }

    /// 假的游戏：只有 1 号单位和她身上的 buff。
    fn on_body<R>(buffs: &[BuffV1], f: impl FnOnce(&StableSim<'_>) -> R) -> R {
        use std::ffi::c_void;
        unsafe extern "C" fn valid(_: *const c_void, h: EntityHandleV1) -> bool {
            h.id() == Some(1)
        }
        unsafe fn body<'a>(s: *const c_void) -> &'a [BuffV1] {
            let buffs: &&[BuffV1] = &*(s as *const &[BuffV1]);
            buffs
        }
        unsafe extern "C" fn count(s: *const c_void, _: EntityHandleV1) -> usize {
            body(s).len()
        }
        unsafe extern "C" fn buff(s: *const c_void, _: EntityHandleV1, i: usize, out: *mut BuffV1) -> bool {
            let Some(b) = body(s).get(i) else { return false };
            *out = *b;
            true
        }
        let mut vt: SimVtableV1 = unsafe { std::mem::zeroed() };
        vt.size = std::mem::size_of::<SimVtableV1>();
        vt.entity_is_valid = Some(valid);
        vt.entity_buff_count = Some(count);
        vt.entity_buff_at = Some(buff);
        let mut ctx = SimCtxV1 {
            size: std::mem::size_of::<SimCtxV1>(),
            sim: &vt,
            frame: std::ptr::null(),
            state: &buffs as *const &[BuffV1] as *mut c_void,
        };
        let sim = unsafe { StableSim::from_raw(&mut ctx) }.expect("a simulation context");
        f(&sim)
    }

    /// 提速第 7 轮：身上的黑雾和记着的一层不差时被动直接走。走的时候原来那套（抄出来、配对）也是什么都不做。
    #[test]
    fn the_layers_as_kept_need_no_pairing() {
        let other = BuffV1::named("league_senna_m_odd");
        let kept = vec![mist(0), mist(1), mist(0)];
        let bodies: Vec<(Vec<BuffV1>, bool)> = vec![
            (vec![mist(0), mist(1), mist(0)], true),
            // 别的 buff 夹在中间不算
            (vec![other, mist(0), other, mist(1), mist(0), other], true),
            // 先后不一样：不走捷径（配对的结果还是一层不丢）
            (vec![mist(0), mist(0), mist(1)], false),
            (vec![mist(0), mist(1)], false),
            (vec![mist(0), mist(1), mist(0), mist(0)], false),
            (vec![mist(0), mist(1), mist(1)], false),
            (vec![], false),
            (vec![other], false),
        ];
        for (body, same) in &bodies {
            on_body(body, |sim| {
                let e = sim.get_entity(1).expect("her");
                assert_eq!(same_as_kept(&e, &kept), *same, "{} buffs on her", body.len());
                let have = buffs_named(sim, 1, MIST);
                assert_eq!(have.len(), body.iter().filter(|b| b.name() == MIST).count());
                if *same {
                    assert!(missing(&kept, &have).is_empty() && have.len() == kept.len(), "the old way does nothing either");
                }
            });
        }
        on_body(&[other], |sim| assert!(same_as_kept(&sim.get_entity(1).expect("her"), &[]), "no Mist yet, none on her"));
    }

    #[test]
    fn the_switch_follows_the_count() {
        assert!(!odd_wanted(0));
        assert!(odd_wanted(1));
        assert!(!odd_wanted(2));
        assert!(odd_wanted(41));
    }
}
