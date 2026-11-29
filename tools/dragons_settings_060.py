"""英雄联盟大小龙 0.6.0：settings.ini 加三项——召唤师峡谷上的远古龙之力 / 纳什男爵之手秒数（英雄联盟 150、180），小龙的打法开关。
    python -I -X utf8 tools/dragons_settings_060.py
"""
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1] / "addons" / "league_dragons"

p = ROOT / "src" / "settings.rs"
t = p.read_text(encoding="utf-8")


def rep(old, new, n=1):
    global t
    c = t.count(old)
    if c != n:
        sys.exit(f"settings.rs: {old[:60]!r} found {c}, want {n}")
    t = t.replace(old, new)


BS = "\\"

rep('''    /// 元素峡谷的地形：1 有，0 没有
    pub terrain: usize,
}''', '''    /// 元素峡谷的地形：1 有，0 没有
    pub terrain: usize,
    /// Rin 的召唤师峡谷上远古龙之力、纳什男爵之手持续多少秒（0.6.0，英雄联盟是 150、180）
    pub rift_elder_buff_s: usize,
    pub rift_baron_buff_s: usize,
    /// 小龙的打法（起飞、龙息、海克斯科技亚龙的连锁闪电、炼金科技亚龙的攻速、远古龙之怒）：1 有，0 没有
    pub fighting: usize,
}''')
rep('''        Settings { elder_buff_s: super::rules::ELDER_T / TPS, baron_buff_s: super::rules::BARON_T / TPS, effects: EFFECTS_AUTO,
                   terrain: 1 }''', '''        Settings { elder_buff_s: super::rules::ELDER_T / TPS, baron_buff_s: super::rules::BARON_T / TPS, effects: EFFECTS_AUTO,
                   terrain: 1, rift_elder_buff_s: RIFT_ELDER_S, rift_baron_buff_s: RIFT_BARON_S, fighting: 1 }''')
rep('''/// `battlefield_effects`: nothing drawn, square by square only, the sheet when it is safe.''', '''/// 英雄联盟的远古龙之力、纳什男爵之手（秒）。
pub const RIFT_ELDER_S: usize = 150;
pub const RIFT_BARON_S: usize = 180;

/// `battlefield_effects`: nothing drawn, square by square only, the sheet when it is safe.''')
rep('''const KEYS: [Key; 4] = [''', '''const KEYS: [Key; 7] = [''')
rep('''    Key { name: "rift_terrain", lo: 0, hi: 1, set: |s, v| s.terrain = v },
];''', '''    Key { name: "rift_terrain", lo: 0, hi: 1, set: |s, v| s.terrain = v },
    Key { name: "rift_elder_buff_seconds", lo: 10, hi: 600, set: |s, v| s.rift_elder_buff_s = v },
    Key { name: "rift_baron_buff_seconds", lo: 10, hi: 600, set: |s, v| s.rift_baron_buff_s = v },
    Key { name: "drake_fighting", lo: 0, hi: 1, set: |s, v| s.fighting = v },
];''')
rep('''/// 远古龙之力、纳什男爵之手持续多少 tick。
pub fn elder_t() -> usize {
    get().elder_buff_s * TPS
}

pub fn baron_t() -> usize {
    get().baron_buff_s * TPS
}''', '''/// 远古龙之力、纳什男爵之手持续多少 tick（`rift`：Rin 的召唤师峡谷，用 rift_ 开头的那两项）。
pub fn elder_t(rift: bool) -> usize {
    let s = get();
    (if rift { s.rift_elder_buff_s } else { s.elder_buff_s }) * TPS
}

pub fn baron_t(rift: bool) -> usize {
    let s = get();
    (if rift { s.rift_baron_buff_s } else { s.baron_buff_s }) * TPS
}

/// 小龙的打法开着没有。
pub fn fighting_on() -> bool {
    get().fighting != 0
}''')
rep('''             (default {}: 0 none, 1 square by square, 2 the sheet when it is safe), rift_terrain {} (default 1: 0 off){}",''',
    '''             (default {}: 0 none, 1 square by square, 2 the sheet when it is safe), rift_terrain {} (default 1: 0 off), ''' + BS + '''
             rift_elder_buff_seconds {} (default {RIFT_ELDER_S}), rift_baron_buff_seconds {} (default {RIFT_BARON_S}), ''' + BS + '''
             drake_fighting {} (default 1: 0 off){}",''')
rep('''            Settings::default().effects, s.terrain,
            if notes.is_empty()''', '''            Settings::default().effects, s.terrain, s.rift_elder_buff_s, s.rift_baron_buff_s, s.fighting,
            if notes.is_empty()''')
rep('''        // the rift's terrain: on unless the file says 0
        assert_eq!((d.terrain, parse("rift_terrain = 0").0.terrain, parse("rift_terrain = 1").0.terrain), (1, 0, 1));
    }''', '''        // the rift's terrain: on unless the file says 0
        assert_eq!((d.terrain, parse("rift_terrain = 0").0.terrain, parse("rift_terrain = 1").0.terrain), (1, 0, 1));
        // 召唤师峡谷上的两项：英雄联盟的 150、180 秒；小龙的打法默认开
        assert_eq!((d.rift_elder_buff_s, d.rift_baron_buff_s, d.fighting), (150, 180, 1));
        let s = parse("rift_elder_buff_seconds = 120''' + BS + '''nrift_baron_buff_seconds=240''' + BS + '''ndrake_fighting = 0").0;
        assert_eq!((s.rift_elder_buff_s, s.rift_baron_buff_s, s.fighting, s.elder_buff_s), (120, 240, 0, 90));
        assert_eq!((elder_t(false), baron_t(false), elder_t(true), baron_t(true)), (90 * TPS, 120 * TPS, 150 * TPS, 180 * TPS));
    }''')
p.write_text(t, encoding="utf-8")
print("settings.rs ok")

ini = ROOT / "settings.ini"
t = ini.read_text(encoding="utf-8")
old = "# 战场上的特效怎么画"
assert t.count(old) == 1
t = t.replace(old, """# Rin 的召唤师峡谷（大地图）上的远古龙之力、纳什男爵之手持续多少秒（10–600，默认 150 和 180，英雄联盟的数）。
# 上面两项是游戏自带的 5v5 小地图用的
rift_elder_buff_seconds = 150
rift_baron_buff_seconds = 180

# 小龙的打法（0 或 1，默认 1），英雄联盟的规矩：开打时把身边的人击退（起飞），每下攻击多打目标当前生命的 5%（龙息），
# 海克斯科技亚龙每第 4 下攻击连锁闪电、减速，炼金科技亚龙越残血攻速越快（最多 +200%），远古龙之怒（一队每拿 1 条元素
# 亚龙，元素亚龙受到这一队的伤害 -15%，最多 -60%）。0 = 小龙照游戏原来的打
drake_fighting = 1

# 战场上的特效怎么画""")
ini.write_text(t, encoding="utf-8")
print("settings.ini ok")
