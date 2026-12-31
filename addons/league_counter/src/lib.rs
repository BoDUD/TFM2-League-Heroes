//! 英雄联盟主动反击连招系统（第三层：Layer 3 Reactive Counter-Combos）。
//!
//! 继第一层 `league_dash_cut`（硬控落地打断冲刺）与第二层各附加包代码冲刺自检之后，本包建立
//! 第三层「主动识别敌方突进/贴脸/起手并在职业级反应窗口内打出反制连招」的统一入口与日志：
//! - 核心威胁雷达、反应延迟（`DEFAULT_REACT_TICKS = 2`）、不可阻挡过滤与退避器在 [`counter_rules`]；
//! - Phase 0 标杆英雄：
//!   * 辛德拉（`league_syndra`）：瞬发 E-Q 反推打断突进 + 留技能纪律；
//!   * 波比（`league_poppy`）：反应式 W（坚定风采）精准断突进 + 断后 E 壁咚 / Q 追击与保护队友；
//! - 后续 Phase 1–4 无需单独建 crate 的反制英雄（风女、小炮、拉克丝、阿狸等）将直接注册在
//!   [`register`] 中。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_counter.log`（每次启动轮转到 `.prev.log`）。

use mod_api_stable::*;

pub const ID: &str = "league_counter";
/// 编进合集时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把本包 mod.mod_info 的版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_counter") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 向 `module` 注册第三层主动反击系统（独立 DLL 或合集 `league_addons` 共用）。
pub fn register(host: &StableHost, _module: &mut StableMod) {
    let v = host.game_version();
    counter_rules::init_log(format!(
        "=== {ID} v{VERSION} (Layer 3 reactive counter-combos: ThreatRadar react={}t priority={}, Phase 0: Syndra fast E-Q + Poppy reactive W) loaded: game {}.{}.{} abi {} log={} ===",
        counter_rules::DEFAULT_REACT_TICKS,
        counter_rules::COUNTER_PRIORITY,
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        counter_rules::LOG_PATH.display()
    ));
    host.log(
        LogLevel::Info,
        "league_counter loaded (Layer 3 reactive counter-combos: shared ThreatRadar, Syndra fast E-Q, Poppy reactive W).",
    );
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
    fn counter_priority_sits_between_offense_and_survival_overrides() {
        assert_eq!(ID, "league_counter");
        assert!(counter_rules::COUNTER_PRIORITY > 115);
        assert!(counter_rules::COUNTER_PRIORITY < 130);
    }
}
