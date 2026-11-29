//! 大地图版技能距离（用户 2026-11-27：「少数写在我们代码里的特殊技能距离这次没改，比如佐伊 Q 的飞星。这个也处理一下」）。
//!
//! 玩 Rin 的大地图时开可选 mod league_bigmap（tools/kit/bigmap.py 做的；用户 2026-11-29：「我是想发布工坊啊 所以不想用那个
//! CMD版本了」「做可选的大地图 mod」）：英雄数据里的技能距离、被动参数里的距离在那个 mod 里已经乘了 1.3，每个带附加包被动的
//! 地方 params 里还多一个 `"rift_skill": 130`（百分比，被动参数只能是整数）。这里管附加包代码里写死的技能距离和速度：最近一次交给被动的参数里有这个标记
//! 就乘 1.3，没有就原样（mod_api_stable::rift_skill 记着）。跟的是这一局真在用的英雄数据：开着 mod 打旧生涯，存档里还是
//! 原来的英雄副本，代码也就原样。11-27 到 11-29 看的是游戏目录里的标记文件 rift_skill_big.flag（那个切换脚本不用了）。
//!
//! 只给技能用：普攻距离、身体大小、塔、地图边界、墙格、画面上的偏移都不要套它。数和 bigmap.py 一样算：整数四舍五入，
//! 「整张图」那么大的数（≥ 90 万，原版地图边长 96 万）按两张图的边长之比放大。

/// 大地图版的倍数：英雄按英雄联盟 ×100 换算，Rin 的大地图是召唤师峡谷的 1.3 倍大。
pub const BIG: f64 = 1.3;
/// 这么大的数是「整张图」。
pub const MAP_WIDE: f64 = 900_000.0;
/// 大地图边长 / 原版地图边长。
pub const MAP_RATIO: f64 = 1_937_454.0 / 960_000.0;

/// 现在的倍数：这一局英雄数据里的 `rift_skill`（大地图 mod 开着、并且是开着它新开的生涯：1.3），没有就是 1。
pub fn factor() -> f64 {
    mod_api_stable::rift_skill::factor()
}

/// 现在是不是大地图版。
pub fn big() -> bool {
    factor() != 1.0
}

/// 按倍数 `f` 乘一个距离或速度（不取整）。
pub fn scale_with(v: f64, f: f64) -> f64 {
    if f == 1.0 || v == 0.0 {
        return v;
    }
    if v.abs() >= MAP_WIDE {
        v * MAP_RATIO
    } else {
        v * f
    }
}

/// 能按大地图版乘的数。
pub trait Dist: Copy {
    fn sk(self) -> Self;
}

macro_rules! int_dist {
    ($($t:ty),*) => {$(
        impl Dist for $t {
            fn sk(self) -> Self {
                let f = factor();
                if f == 1.0 {
                    self
                } else {
                    scale_with(self as f64, f).round() as $t
                }
            }
        }
    )*};
}
int_dist!(u64, i64, usize, isize, u32, i32);

impl Dist for f64 {
    fn sk(self) -> Self {
        scale_with(self, factor())
    }
}

impl Dist for f32 {
    fn sk(self) -> Self {
        scale_with(self as f64, factor()) as f32
    }
}

/// 一个写死的技能距离 / 速度在现在这一版里的值：`sk(R_RANGE)`。
pub fn sk<T: Dist>(v: T) -> T {
    v.sk()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaling_matches_the_switch_script() {
        assert_eq!(scale_with(64_000.0, BIG), 83_200.0);
        assert_eq!(scale_with(6_000.0, BIG), 7_800.0);
        assert_eq!(scale_with(960_000.0, BIG).round(), 1_937_454.0);
        assert_eq!(scale_with(-9_500.0, BIG), -12_350.0);
        assert_eq!(scale_with(95_000.0, 1.0), 95_000.0);
    }

    /// 倍数跟着交给被动的参数走：有标记乘，没标记（原来的数据）原样。改的是全局的数，所以放在一个测试里，最后换回原样。
    #[test]
    fn the_factor_follows_the_marker_in_the_hero_data() {
        assert_eq!(factor(), 1.0);
        assert!(!big());
        assert_eq!(sk(95_000u64), 95_000);
        assert_eq!(sk(4_000.5f64), 4_000.5);
        assert_eq!(sk(-12_000i64), -12_000);
        mod_api_stable::rift_skill::note(r#"{"q_len":123500,"rift_skill":130}"#);
        assert!(big());
        assert_eq!(sk(95_000u64), 123_500);
        assert_eq!(sk(960_000i64), 1_937_454);
        assert_eq!(sk(6_000.0f64), 7_800.0);
        mod_api_stable::rift_skill::note(r#"{"q_len":95000}"#);
        assert_eq!(factor(), 1.0);
        assert_eq!(sk(95_000u64), 95_000);
    }
}
