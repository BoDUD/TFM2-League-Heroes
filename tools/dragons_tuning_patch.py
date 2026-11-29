"""英雄联盟大小龙 0.6.0 第一步：每层亚龙的数值按地图分两套（用户 2026-11-29：「按推荐都做」）。

游戏自带的 5v5（一局十几分钟）保留放大过的数（SHORT）；Rin 的召唤师峡谷（一局二三十分钟）用英雄联盟的原数（LEAGUE）。
rules.rs 加 Tuning；drake_buff / ocean_heal 带上它；云端在峡谷上照英雄联盟只在脱战时加移速（新 buff league_dragons_cloud_calm）。
一次性脚本，每处替换都核对次数。
    python -I -X utf8 tools/dragons_tuning_patch.py
"""
import pathlib
import sys

SRC = pathlib.Path(__file__).resolve().parents[1] / "addons" / "league_dragons" / "src"


def edit(rel, pairs):
    path = SRC / rel
    text = path.read_text(encoding="utf-8")
    for old, new, n in pairs:
        found = text.count(old)
        if found != n:
            sys.exit(f"{rel}: 「{old[:60]}」 找到 {found} 处，应该 {n} 处")
        text = text.replace(old, new)
    path.write_text(text, encoding="utf-8")
    print(f"{rel}: {len(pairs)} 处")


rules = (SRC / "rules.rs").read_text(encoding="utf-8")
start = rules.index("// ===================== 每层亚龙 =====================")
end = rules.index("// ===================== 中和游戏自带的小龙 buff =====================")
NEW_STACKS = '''// ===================== 每层亚龙（按地图分两套） =====================

/// 按地图分的数值。游戏自带的 5v5 一局十几分钟、拿不到几条龙，数值放大过（[`SHORT`]，用户 11-09：「我要明显的感受到小龙有
/// 属性加成」）；Rin 的召唤师峡谷一局二三十分钟，和英雄联盟一样长，用英雄联盟的原数值（[`LEAGUE`]，用户 11-29：「按推荐都做」，
/// 数字照英雄联盟维基）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tuning {
    /// 每层炼狱：攻击力、法强 %。
    pub infernal: i32,
    /// 每层山脉：护甲、魔抗 %。
    pub mountain: i32,
    /// 每层海洋：每 [`OCEAN_EVERY`] tick 回复已损生命的千分比。
    pub ocean_pm: usize,
    /// 每层云端：移速 %；`cloud_calm` 时只在脱战（[`CALM_T`] 里没打出伤害也没挨打）时有（英雄联盟的规矩），否则一直有。
    pub cloud: i32,
    pub cloud_calm: bool,
    /// 每层海克斯：攻速 %、`skill_cooldown_mult`（相当于技能急速：冷却变成 100 / (100 + x)）。
    pub hextech_as: i32,
    pub hextech_cd: i32,
    /// 每层炼金科技：韧性 %、生命偷取 %（英雄联盟是治疗和护盾强度，游戏没有这一项，用生命偷取代替）。
    pub chem_tenacity: usize,
    pub chem_vamp: i32,
}

/// 放大过的（游戏自带的 5v5 和别的地图）：炼狱 8%，山脉 10%，海洋 3%，云端一直 +8% 移速，海克斯攻速 10%、冷却 -8%，炼金科技
/// 韧性 10%、生命偷取 3%。
pub const SHORT: Tuning = Tuning {
    infernal: 8, mountain: 10, ocean_pm: 30, cloud: 8, cloud_calm: false, hextech_as: 10, hextech_cd: 9,
    chem_tenacity: 10, chem_vamp: 3,
};

/// 英雄联盟的原数值（Rin 的召唤师峡谷）：炼狱攻击力、法强 3%，山脉护甲、魔抗 5%，海洋每 5 秒 2.5% 已损生命，云端脱战移速 5%，
/// 海克斯攻速 5%、技能急速 5，炼金科技韧性 6%、生命偷取 2%（代替治疗和护盾强度 6%）。
pub const LEAGUE: Tuning = Tuning {
    infernal: 3, mountain: 5, ocean_pm: 25, cloud: 5, cloud_calm: true, hextech_as: 5, hextech_cd: 5,
    chem_tenacity: 6, chem_vamp: 2,
};

/// 这一场用哪一套：Rin 的召唤师峡谷用英雄联盟的原数值，别的地图用放大过的。
pub fn tuning(rift: bool) -> &'static Tuning {
    if rift { &LEAGUE } else { &SHORT }
}

/// 海洋多久回一次血。
pub const OCEAN_EVERY: usize = 300;
/// 脱战：这么多 tick 里没打出伤害也没挨打（英雄联盟是 5 秒）。
pub const CALM_T: usize = 300;
/// 多久看一次脱战没有。
pub const CALM_CHECK: usize = 30;

/// 一队拿下的某种元素亚龙的 buff：`league_dragons_dk_<元素>`，数值 = 每层 × 层数（只挂一个，层数变了换掉）。
pub const DK: &str = "league_dragons_dk_";

pub fn drake_name(e: Element) -> String {
    format!("{DK}{}", e.key())
}

pub fn drake_buff(t: &Tuning, e: Element, n: u8) -> BuffV1 {
    let k = n as i32;
    let mut b = BuffV1::named(&drake_name(e));
    match e {
        Element::Infernal => {
            b.attack_mult = t.infernal * k;
            b.magic_power_mult = t.infernal * k;
        }
        Element::Mountain => {
            b.defence_mult = t.mountain * k;
            b.magic_resistance_mult = t.mountain * k;
        }
        // the regen is a pulse of the hook's (ocean_heal): the buff only names the stacks
        Element::Ocean | Element::Elder => {}
        // 脱战才有的移速另挂 cloud_calm_buff；这个只记层数
        Element::Cloud if t.cloud_calm => {}
        Element::Cloud => b.move_speed_mult = t.cloud * k,
        Element::Hextech => {
            b.attack_speed_mult = t.hextech_as * k;
            b.skill_cooldown_mult = t.hextech_cd * k;
        }
        Element::Chemtech => {
            b.toughness = t.chem_tenacity * n as usize;
            b.vamp = t.chem_vamp * k;
        }
    }
    b
}

/// 云端脱战的移速（[`Tuning::cloud_calm`] 时）：脱战就挂上，打出伤害或挨打就拿掉。
pub const CLOUD_CALM: &str = "league_dragons_cloud_calm";

pub fn cloud_calm_buff(t: &Tuning, n: u8) -> BuffV1 {
    let mut b = BuffV1::named(CLOUD_CALM);
    b.move_speed_mult = t.cloud * n as i32;
    b
}

/// 海洋亚龙每 [`OCEAN_EVERY`] tick 回的生命：已损生命的千分之 `ocean_pm` × 层数。
pub fn ocean_heal(t: &Tuning, hp: usize, max: usize, stacks: u8) -> usize {
    max.saturating_sub(hp) * t.ocean_pm * stacks as usize / 1000
}

'''
rules = rules[:start] + NEW_STACKS + rules[end:]
(SRC / "rules.rs").write_text(rules, encoding="utf-8")
print("rules.rs: 每层亚龙按地图分两套")

edit("lib.rs", [
    ("                want.push(rules::drake_buff(e, n));", "                want.push(rules::drake_buff(self.tune(), e, n));", 1),
    ("            let amount = rules::ocean_heal(hp, max, n);", "            let amount = rules::ocean_heal(self.tune(), hp, max, n);", 1),
])
edit("tests.rs", [
    ("&rules::drake_buff(o[0], 1)", "&rules::drake_buff(&rules::SHORT, o[0], 1)", 1),
])
