//! 本仓库给 SDK 加的一块（官方 SDK 里没有）：大地图版英雄数据的标记。
//!
//! 可选 mod league_bigmap（tools/kit/bigmap.py 做的）里我们英雄的数据，每个带附加包被动的地方 params 里多一个
//! `"rift_skill": 130`（百分比：130 = 1.3 倍）。只能是整数：游戏要被动参数都是整数（i64），2026-11-29 第一版写的 1.3
//! 让 mod 的 216 个英雄文件和刷过的存档都读不进去（「invalid type: floating point `1.3`, expected i64」）。
//! 游戏把被动参数交给 `configure` 时都经过 mod_shim 的 `passive_configure`，那里调 [`note`]，记下最近一次看到的倍数（没有
//! 这个键就是 1）。game_places::skill_scale 拿它决定附加包代码里写死的技能距离乘不乘：这一局用的英雄数据是哪一版，代码就
//! 跟哪一版，开着 mod 打旧生涯（存档里还是原来的英雄副本）也对得上。
//!
//! 同一个生涯里我们的英雄都来自同一份数据，所以「最近一次」就够了。一会儿 1.3 一会儿 1，说明 mod 没盖住所有英雄（比如排在
//! 附加包上面了），[`changes`] 记着变过几次。每个 DLL 各自静态链接这个 SDK，各有一份，只管自己注册的被动。

use std::sync::atomic::{AtomicU32, Ordering};

/// 参数里的键，带引号，按原样在 JSON 文本里找。
pub const KEY: &str = "\"rift_skill\"";

/// 最近一次的倍数 ×1000（1000 = 原样）。
static LAST: AtomicU32 = AtomicU32::new(1000);
/// 倍数变过几次。
static CHANGES: AtomicU32 = AtomicU32::new(0);

/// 一份被动参数 JSON 里写的倍数：百分比的整数除以 100。没有这个键、后面不是整数、不在 100 到 400 之间，都当 1。
pub fn factor_in(params_json: &str) -> f64 {
    let Some(at) = params_json.find(KEY) else { return 1.0 };
    let Some(rest) = params_json[at + KEY.len()..].trim_start().strip_prefix(':') else { return 1.0 };
    let rest = rest.trim_start();
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    let after = rest[end..].trim_start();
    if end == 0 || !(after.is_empty() || after.starts_with(',') || after.starts_with('}')) {
        return 1.0;
    }
    match rest[..end].parse::<u32>() {
        Ok(p) if (100..=400).contains(&p) => p as f64 / 100.0,
        _ => 1.0,
    }
}

/// `configure` 收到一份参数：记下它的倍数。
pub fn note(params_json: &str) {
    let k = (factor_in(params_json) * 1000.0).round() as u32;
    if LAST.swap(k, Ordering::Relaxed) != k {
        CHANGES.fetch_add(1, Ordering::Relaxed);
    }
}

/// 最近一次 `configure` 看到的倍数（还没有过就是 1）。
pub fn factor() -> f64 {
    LAST.load(Ordering::Relaxed) as f64 / 1000.0
}

/// 倍数变过几次（第一次从 1 变成 1.3 也算一次）。
pub fn changes() -> u32 {
    CHANGES.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marker_is_read_from_the_params_text() {
        assert_eq!(factor_in(r#"{"q_len":123500,"rift_skill":130}"#), 1.3);
        assert_eq!(factor_in(r#"{ "rift_skill" : 130 , "x": 1}"#), 1.3);
        assert_eq!(factor_in(r#"{"rift_skill":130}"#), 1.3);
        assert_eq!(factor_in(r#"{"rift_skill":100}"#), 1.0);
        // 没有、不是整数（游戏也读不进小数）、太离谱：都当原样
        assert_eq!(factor_in("{}"), 1.0);
        assert_eq!(factor_in(r#"{"rift_skill":1.3}"#), 1.0);
        assert_eq!(factor_in(r#"{"rift_skill":"big"}"#), 1.0);
        assert_eq!(factor_in(r#"{"rift_skill":40}"#), 1.0);
        assert_eq!(factor_in(r#"{"rift_skill_x":130}"#), 1.0);
    }
}
