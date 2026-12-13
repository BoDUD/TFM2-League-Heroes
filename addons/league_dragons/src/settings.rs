//! 玩家可调的持续时间（0.3.8，用户 2026-11-10：「远古龙的刷新时间和持续时间在哪调 玩家要调的话」「加配置文件」「就改持续时间」）：
//! 本包文件夹里的 `settings.ini`（记事本改：每行 `名字 = 秒数`，`#` 后面是说明），本包加载时（游戏启动）读一次，所有模拟都用
//! 这一份——预演和屏幕上一样。没有这个文件、某一行写错、超出范围：那一项用默认值，日志 `SETTINGS` 一行写明用的是什么。
//!
//! 刷新时间不在这里：远古巨龙就是游戏的小龙营地刷的，和元素亚龙共用游戏数据库编辑器里「元素亚龙」的刷新时间（文件里写明）。
//! 游戏自己的文字（`text/`，百科、增益说明）是写死的文件，还写默认的秒数；本包的公告、HUD、说明框写这里的。
//!
//! 0.4.0 加一项 `battlefield_effects`（战场上的特效怎么画，[`super::world`]）：0 不画、1 只一格一格画、2（默认）能画贴图
//! 就画贴图。只管画面，模拟不读它。0.5.0 加一项 `rift_terrain`（元素峡谷的地形，[`super::rift`]）：1（默认）有、0 没有
//! ——这一项是玩法，和持续时间一样加载时读一次，所有模拟都用这一份。
//!
//! 0.6.6 加一项 `kill_notices`（拿下小龙、龙魂、远古巨龙、纳什男爵，峡谷变形，远古处决时屏幕中间弹的公告，[`super::notice`]）：
//! 默认 0 不弹（用户 2026-12-13：「打完了不要显示弹出来的提示了」），1 照以前弹。刷新的公告和撞 mod 的警告不归它管，一直有。
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The file's name, in this mod's folder.
pub const FILE: &str = "settings.ini";
/// Ticks a second.
pub const TPS: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// 远古龙之力持续多少秒
    pub elder_buff_s: usize,
    /// 纳什男爵之手持续多少秒
    pub baron_buff_s: usize,
    /// 战场上的特效：0 不画，1 只一格一格画，2 能画贴图就画贴图
    pub effects: usize,
    /// 元素峡谷的地形：1 有，0 没有
    pub terrain: usize,
    /// Rin 的召唤师峡谷上远古龙之力、纳什男爵之手持续多少秒（0.6.0，英雄联盟是 150、180）
    pub rift_elder_buff_s: usize,
    pub rift_baron_buff_s: usize,
    /// 小龙的打法（起飞、龙息、海克斯科技亚龙的连锁闪电、炼金科技亚龙的攻速、远古积怨）：1 有，0 没有
    pub fighting: usize,
    /// 拿下之后弹的公告：0 不弹，1 弹
    pub kill_notices: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { elder_buff_s: super::rules::ELDER_T / TPS, baron_buff_s: super::rules::BARON_T / TPS, effects: EFFECTS_AUTO,
                   terrain: 1, rift_elder_buff_s: RIFT_ELDER_S, rift_baron_buff_s: RIFT_BARON_S, fighting: 1, kill_notices: 0 }
    }
}

/// 英雄联盟的远古龙之力、纳什男爵之手（秒）。
pub const RIFT_ELDER_S: usize = 150;
pub const RIFT_BARON_S: usize = 180;

/// `battlefield_effects`: nothing drawn, square by square only, the sheet when it is safe.
pub const EFFECTS_OFF: usize = 0;
pub const EFFECTS_SQUARES: usize = 1;
pub const EFFECTS_AUTO: usize = 2;

/// A key of the file: its name, the range it takes, where it goes.
struct Key {
    name: &'static str,
    lo: usize,
    hi: usize,
    set: fn(&mut Settings, usize),
}

const KEYS: [Key; 8] = [
    Key { name: "elder_buff_seconds", lo: 10, hi: 600, set: |s, v| s.elder_buff_s = v },
    Key { name: "baron_buff_seconds", lo: 10, hi: 600, set: |s, v| s.baron_buff_s = v },
    Key { name: "battlefield_effects", lo: EFFECTS_OFF, hi: EFFECTS_AUTO, set: |s, v| s.effects = v },
    Key { name: "rift_terrain", lo: 0, hi: 1, set: |s, v| s.terrain = v },
    Key { name: "rift_elder_buff_seconds", lo: 10, hi: 600, set: |s, v| s.rift_elder_buff_s = v },
    Key { name: "rift_baron_buff_seconds", lo: 10, hi: 600, set: |s, v| s.rift_baron_buff_s = v },
    Key { name: "drake_fighting", lo: 0, hi: 1, set: |s, v| s.fighting = v },
    Key { name: "kill_notices", lo: 0, hi: 1, set: |s, v| s.kill_notices = v },
];

/// The settings in `text` (the file's), and a note for every line not taken (the log's).
pub fn parse(text: &str) -> (Settings, Vec<String>) {
    let mut s = Settings::default();
    let mut notes = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim_start_matches('\u{feff}').split('#').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('[') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            notes.push(format!("line {}: no '=' - {line:?} left out", i + 1));
            continue;
        };
        let (k, v) = (k.trim(), v.trim());
        let Some(key) = KEYS.iter().find(|key| key.name.eq_ignore_ascii_case(k)) else {
            notes.push(format!("line {}: unknown name {k:?} - left out", i + 1));
            continue;
        };
        match v.parse::<usize>() {
            Ok(n) if (key.lo..=key.hi).contains(&n) => (key.set)(&mut s, n),
            Ok(n) => notes.push(format!("line {}: {k} = {n} is outside {}-{} - the default kept", i + 1, key.lo, key.hi)),
            Err(_) => notes.push(format!("line {}: {k} = {v:?} is not a whole number - the default kept", i + 1)),
        }
    }
    (s, notes)
}

static SETTINGS: OnceLock<Settings> = OnceLock::new();

/// The settings in use: the file's once [`init`] read it, else the defaults (the tests, the bundle).
pub fn get() -> Settings {
    *SETTINGS.get_or_init(Settings::default)
}

/// 远古龙之力、纳什男爵之手持续多少 tick（`rift`：Rin 的召唤师峡谷，用 rift_ 开头的那两项）。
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
}

/// 战场上的特效怎么画（[`EFFECTS_OFF`] / [`EFFECTS_SQUARES`] / [`EFFECTS_AUTO`]）。
pub fn effects() -> usize {
    get().effects
}

/// 元素峡谷的地形开着没有。
pub fn terrain_on() -> bool {
    get().terrain != 0
}

/// 拿下之后的公告弹不弹。
pub fn kill_notices_on() -> bool {
    get().kill_notices != 0
}

/// Read `dir`/settings.ini once (at load, before any match): -> the log line.
pub fn init(dir: Option<PathBuf>) -> String {
    let path = dir.map(|d| d.join(FILE));
    let (s, mut notes) = match path.as_deref().map(std::fs::read) {
        Some(Ok(bytes)) => parse(&String::from_utf8_lossy(&bytes)),
        Some(Err(e)) => (Settings::default(), vec![format!("not read ({e}) - the defaults")]),
        None => (Settings::default(), vec!["this mod's folder not found - the defaults".to_string()]),
    };
    if SETTINGS.set(s).is_err() {
        notes.push("already set - kept as it was".into());
    }
    let s = get();
    format!("SETTINGS {}: elder_buff_seconds {} (default {}), baron_buff_seconds {} (default {}), battlefield_effects {} \
             (default {}: 0 none, 1 square by square, 2 the sheet when it is safe), rift_terrain {} (default 1: 0 off), \
             rift_elder_buff_seconds {} (default {RIFT_ELDER_S}), rift_baron_buff_seconds {} (default {RIFT_BARON_S}), \
             drake_fighting {} (default 1: 0 off), kill_notices {} (default 0: 1 on){}",
            path.as_deref().map_or_else(|| "-".into(), |p: &Path| p.display().to_string()), s.elder_buff_s,
            Settings::default().elder_buff_s, s.baron_buff_s, Settings::default().baron_buff_s, s.effects,
            Settings::default().effects, s.terrain, s.rift_elder_buff_s, s.rift_baron_buff_s, s.fighting, s.kill_notices,
            if notes.is_empty() { String::new() } else { format!("; {}", notes.join("; ")) })
}

/// The folder this DLL was loaded from: `mods/league_dragons` (league_main warm.rs).
#[cfg(windows)]
pub fn dll_dir() -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut usize) -> i32;
        fn GetModuleFileNameW(module: usize, buf: *mut u16, len: u32) -> u32;
    }
    const FROM_ADDRESS: u32 = 0x4;
    const UNCHANGED_REFCOUNT: u32 = 0x2;
    let mut module = 0usize;
    let mut buf = vec![0u16; 32_768];
    unsafe {
        if GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT, dll_dir as *const () as *const u16, &mut module) == 0 {
            return None;
        }
        let n = GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) as usize;
        if n == 0 || n >= buf.len() {
            return None;
        }
        PathBuf::from(OsString::from_wide(&buf[..n])).parent().map(Path::to_path_buf)
    }
}

#[cfg(not(windows))]
pub fn dll_dir() -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_sets_the_two_durations() {
        let d = Settings::default();
        assert_eq!((d.elder_buff_s, d.baron_buff_s), (90, 120));
        let (s, notes) = parse("\u{feff}# comment\n[远古巨龙]\nelder_buff_seconds = 150   # 远古龙之力\nBARON_BUFF_SECONDS=180\n");
        assert_eq!((s.elder_buff_s, s.baron_buff_s), (150, 180));
        assert!(notes.is_empty(), "{notes:?}");
        // how the battlefield effects are drawn: 0, 1 or 2 (the default)
        assert_eq!(d.effects, EFFECTS_AUTO);
        assert_eq!(parse("battlefield_effects = 1").0.effects, EFFECTS_SQUARES);
        assert_eq!(parse("battlefield_effects = 0").0.effects, EFFECTS_OFF);
        let (s, notes) = parse("battlefield_effects = 3");
        assert!(s.effects == EFFECTS_AUTO && notes[0].contains("outside 0-2"), "{notes:?}");
        // the rift's terrain: on unless the file says 0
        assert_eq!((d.terrain, parse("rift_terrain = 0").0.terrain, parse("rift_terrain = 1").0.terrain), (1, 0, 1));
        // 召唤师峡谷上的两项：英雄联盟的 150、180 秒；小龙的打法默认开
        assert_eq!((d.rift_elder_buff_s, d.rift_baron_buff_s, d.fighting), (150, 180, 1));
        let s = parse("rift_elder_buff_seconds = 120\nrift_baron_buff_seconds=240\ndrake_fighting = 0").0;
        assert_eq!((s.rift_elder_buff_s, s.rift_baron_buff_s, s.fighting, s.elder_buff_s), (120, 240, 0, 90));
        assert_eq!((elder_t(false), baron_t(false), elder_t(true), baron_t(true)), (90 * TPS, 120 * TPS, 150 * TPS, 180 * TPS));
        // 拿下之后的公告默认不弹，写 1 才弹
        assert_eq!((d.kill_notices, parse("kill_notices = 1").0.kill_notices), (0, 1));
        assert!(!kill_notices_on());
    }

    #[test]
    fn a_bad_line_keeps_the_default_and_says_why() {
        let (s, notes) = parse("elder_buff_seconds = 5\nbaron_buff_seconds = 2分钟\nelder_buff_seconds\nsoul = 3\n");
        assert_eq!(s, Settings::default());
        assert_eq!(notes.len(), 4, "{notes:?}");
        assert!(notes[0].contains("outside 10-600") && notes[1].contains("not a whole number"), "{notes:?}");
        assert!(notes[2].contains("no '='") && notes[3].contains("unknown name"), "{notes:?}");
    }

    /// The file shipped in the mod parses to the defaults with no note (src/../settings.ini).
    #[test]
    fn the_shipped_file_is_the_defaults() {
        let (s, notes) = parse(include_str!("../settings.ini"));
        assert_eq!(s, Settings::default());
        assert!(notes.is_empty(), "{notes:?}");
    }
}
