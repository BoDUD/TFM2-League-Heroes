//! 小地图上两个坑的刷新倒计时（0.6.5，用户 2026-12-13：「小地图的大小龙计时好像对不上 你查一下」「如果有问题的话直接修复就行」）。
//!
//! 这两个倒计时是游戏自己画的（0.8.0 正式版的 EXE 反汇编，2026-12-13）：
//! - 模拟每 tick 给画面发一条消息（0x15fb850 里打包，消息标签 4）：当前 tick，营地表第 8 格（上半区的坑，原版地图上只有大龙）
//!   和第 9 格（下半区的坑，小龙）的「下次刷新 tick」。营地表在世界 +0x14800（Rin 的源码里叫 stock），每格 0x30，+0x18 是下次
//!   刷新，+0x20 是代数（坑被清空一次加一）。
//! - 画面的消息循环（0xd1db30）把这三个数原样抄进显示世界 +0x2e8 / +0x300 / +0x318（[`fields_in`] 从那几条指令里读出来，游戏
//!   更新挪了位置也找得到；认不出来就什么都不做）。
//! - 实体渲染（0x3541b30）画小地图时只看「下次刷新 > 现在」：是就在坑的位置画 分:秒（+0x300 画在左上的坑，+0x318 画在右下的
//!   坑），不管坑里的怪还在不在。原版地图上怪活着的时候下次刷新停在它出生那一刻，所以不画。
//!
//! Rin 的召唤师峡谷把上半区的坑轮流给虚空巢虫（8:00）、峡谷先锋（15:00）、纳什男爵（20:00）用，都改这一格的下次刷新。先锋被
//! 打死或者到点消失，坑的代数从 0 变成 1；20:00 第一只男爵出生那一刻，地图把代数清回 0（男爵不吃先锋那一代的成长），它自己的
//! 营地更新看见代数变了，当成坑刚被清空，给下次刷新记上「现在 + 6 分钟」。于是男爵还活着，小地图左上就开始倒数 6:00，数到 0
//! 什么也不出，男爵被打死以后才换成真的复活时间。（Rin 0.1.86 源码的 core/extra_camps.rs、herald/src/native.rs 读出来的；装着的
//! 0.1.102 没有源码，看峡谷比赛时日志里的 `PIT` 行会写男爵活着时游戏要画多少。）小龙坑按代码是对的，规矩一样套上：坑里的怪
//! 活着，就不该倒数。
//!
//! 改的是画面，不动模拟（什么时候刷都对，只是画错了）。显示钩子（`game_places::hook`，和 [`super::skin`] 同一个）每帧在游戏收完
//! 消息之后、画小地图之前走一遍显示世界（0xd2f130 里先调消息循环，再调挂在显示槽上的这些钩子；画小地图的 0x9f3a00 和更新的
//! 0x9f85e0 用的是同一个组件 +0x10 的这块状态）：
//! - 坑里的龙或男爵活着（没在播 dead），这一格又在倒数：写成「现在」，小地图就不画，记下游戏要画的那个数；
//! - 在播死亡动画，或者刚从画面上消失（[`GRACE`] 以内）：还是那个数（模拟还没清空营地）就接着不画；数变了（营地清空，记上了
//!   真的复活时间）就照游戏的画；
//! - 坑里没怪：照游戏的画。
//!
//! 巢虫、先锋活着的时候游戏本来就不倒数（下次刷新停在它们出生那一刻），不用看；只认名字以 monster 结尾的龙和男爵（[`pit_of`]），
//! 英雄的名字碰巧带 epic 也不会把真的倒计时藏掉。原版地图上一个数也不改。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, Once, OnceLock};

use game_places::hook::{Ent, ANIM_CAP, RES_CAP, VALUE};

use super::skin::{self, Kind};
use super::wlog;

/// 一秒几 tick（游戏设置的 tick_per_second，小地图拿它算 分:秒；这里只用来写日志）。
const TICKS_PER_SECOND: u64 = 60;

/// 怪从画面上消失以后，倒计时还是它活着时那个数的，再藏这么久（tick）：模拟打死怪以后隔几 tick 才清空营地、记上复活时间
/// （日志里小龙是击杀后 5~9 tick），画面上的怪要是不播死亡动画直接没了，这几 tick 也别闪出错的数。
pub const GRACE: u64 = 2 * TICKS_PER_SECOND;

/// 消息循环里抄这三个数的那几条指令（0.8.0 正式版 rva 0xd1e24f），从消息 +0x30 / +0x38 / +0x40 读，写进显示世界。
/// [`WILD`] 里的字节不比：栈上取显示世界的偏移、三个字段的偏移。
const HANDLER: [u8; 40] = [
    0x48, 0x8b, 0x48, 0x30, // mov rcx, [rax+0x30]   当前 tick
    0x48, 0x8b, 0x95, 0, 0, 0, 0, // mov rdx, [rbp+?]   显示世界
    0x48, 0x89, 0x8a, 0, 0, 0, 0, // mov [rdx+?], rcx
    0x48, 0x8b, 0x48, 0x38, // mov rcx, [rax+0x38]   上半区的坑（营地第 8 格）
    0x48, 0x89, 0x8a, 0, 0, 0, 0, // mov [rdx+?], rcx
    0x48, 0x8b, 0x48, 0x40, // mov rcx, [rax+0x40]   下半区的坑（营地第 9 格）
    0x48, 0x89, 0x8a, 0, 0, 0, 0, // mov [rdx+?], rcx
];
const WILD: [std::ops::Range<usize>; 4] = [7..11, 14..18, 25..29, 36..40];
/// 三个字段的偏移在这段指令里的位置。
const NOW_AT: usize = 14;
const TOP_AT: usize = 25;
const BOTTOM_AT: usize = 36;

/// 显示世界里那三个字段的偏移，和读出它们的那段指令的 rva。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fields {
    pub now: usize,
    pub top: usize,
    pub bottom: usize,
    pub at: usize,
}

fn same(code: &[u8]) -> bool {
    code.len() >= HANDLER.len()
        && HANDLER.iter().enumerate().all(|(k, b)| WILD.iter().any(|r| r.contains(&k)) || code[k] == *b)
}

fn disp(code: &[u8], k: usize) -> usize {
    u32::from_le_bytes([code[k], code[k + 1], code[k + 2], code[k + 3]]) as usize
}

/// 在游戏的 .text（`text`，从 `text_rva` 起）里找消息循环抄倒计时的那几条指令，读出三个字段的偏移。只认正好一处、三个偏移
/// 都是 8 字节对齐的小数、各不相同的；别的情况说明认不得这一版游戏，什么都不做。
pub fn fields_in(text: &[u8], text_rva: usize) -> Result<Fields, String> {
    let n = HANDLER.len();
    let mut hits = Vec::new();
    if text.len() >= n {
        for i in 0..=text.len() - n {
            if text[i..i + 4] == HANDLER[..4] && same(&text[i..i + n]) {
                hits.push(i);
            }
        }
    }
    let [i] = hits[..] else {
        return Err(format!("the game's code copies the minimap's countdowns in {} places (want exactly one)", hits.len()));
    };
    let code = &text[i..i + n];
    let f = Fields { now: disp(code, NOW_AT), top: disp(code, TOP_AT), bottom: disp(code, BOTTOM_AT), at: text_rva + i };
    let small = [f.now, f.top, f.bottom].iter().all(|o| o % 8 == 0 && (0x40..0x1000).contains(o));
    if small && f.now != f.top && f.now != f.bottom && f.top != f.bottom {
        Ok(f)
    } else {
        Err(format!("odd display-world offsets {:#x} / {:#x} / {:#x} at rva {:#x}", f.now, f.top, f.bottom, f.at))
    }
}

/// 这一帧画面上坑里是什么样。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pit {
    /// 没有这个坑的怪
    Empty,
    /// 只有在播死亡动画的
    Dying,
    /// 有活着的
    Up,
}

/// 一个显示实体是哪个坑的怪：0 = 上半区的坑（纳什男爵），1 = 下半区的坑（小龙、远古巨龙）。资源名按 [`super::skin`] 认（它换过的
/// `league_baron`、`league_drake_…` 也认）；名字只认以 monster 结尾的（游戏的 `serpen_monster`、`epic_monster`），英雄、特效
/// 的名字里碰巧带 epic、serpen 的不算。
pub fn pit_of(name: &str, res: &str) -> Option<usize> {
    let by_name = || name.to_ascii_lowercase().ends_with("monster").then(|| skin::kind_of_name(name)).flatten();
    match skin::kind_of(res).or_else(by_name)? {
        Kind::Baron => Some(0),
        Kind::Drake => Some(1),
    }
}

/// 在播死亡动画（原生的小龙、莫尔加德都叫 dead）。
pub fn dying(anim: &str) -> bool {
    let a = anim.to_ascii_lowercase();
    a == "dead" || a == "die" || a.ends_with("_dead") || a.ends_with("_die") || a.starts_with("dead_") || a.contains("death")
}

/// 一个坑这一局记着的东西。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Watch {
    /// 坑里的怪活着时游戏要画的那个数（不画的那个）
    pub held: Option<u64>,
    /// 最后一次在画面上看见坑里的怪是哪个 tick
    pub seen: Option<u64>,
}

/// 这一帧要不要把这一格写成「现在」（小地图就不画）。`next`：游戏要画的下次刷新 tick。
pub fn hide(w: &mut Watch, pit: Pit, now: u64, next: u64) -> bool {
    let counting = next > now;
    if pit == Pit::Up {
        w.seen = Some(now);
        if counting {
            w.held = Some(next);
        }
        return counting;
    }
    if pit == Pit::Dying {
        w.seen = Some(now);
    }
    // 死亡动画在播，或者刚消失：营地还没清空（还是活着时那个数）就接着不画。新的一局 tick 从头数，上一局记的不算
    let fresh = pit == Pit::Dying || w.seen.is_some_and(|s| now >= s && now - s <= GRACE);
    if fresh && counting && w.held == Some(next) {
        return true;
    }
    // 营地清空了，游戏换上了真的复活时间：以后照它画
    if counting || !fresh {
        w.held = None;
    }
    false
}

/// 分:秒，和小地图一样往下取整。
fn clock(ticks: u64) -> String {
    let s = ticks / TICKS_PER_SECOND;
    format!("{}:{:02}", s / 60, s % 60)
}

const PIT_NAMES: [&str; 2] = ["top pit (Baron Nashor)", "bottom pit (drakes)"];

/// 每个显示世界（一局两个，差 0x478）两个坑各自记着的。
static WATCH: Mutex<Vec<(usize, [Watch; 2])>> = Mutex::new(Vec::new());
/// 这次启动写了几行 PIT（太多就不写了）。
static LINES: AtomicUsize = AtomicUsize::new(0);
const MAX_LINES: usize = 200;

fn say(line: String) {
    let n = LINES.fetch_add(1, Ordering::Relaxed);
    if n < MAX_LINES {
        wlog(line);
    } else if n == MAX_LINES {
        wlog(format!("PIT: {MAX_LINES} lines this launch, no more"));
    }
}

unsafe fn q(addr: usize) -> u64 {
    std::ptr::read_unaligned(addr as *const u64)
}

static FIELDS: OnceLock<Result<Fields, String>> = OnceLock::new();
static INSTALL: Once = Once::new();

/// 显示钩子每帧调（游戏收完消息、画小地图之前）。
unsafe fn fix(world: usize, ents: &[Ent]) {
    let Some(Ok(f)) = FIELDS.get() else { return };
    let mut pits = [Pit::Empty; 2];
    let mut who = [String::new(), String::new()];
    for e in ents {
        let v = e.elem + VALUE;
        let name = skin::name_of(v).unwrap_or_default();
        let res = skin::string_at(v + RES_CAP, 160).unwrap_or_default();
        let Some(p) = pit_of(&name, &res) else { continue };
        let state = if dying(&skin::string_at(v + ANIM_CAP, 64).unwrap_or_default()) { Pit::Dying } else { Pit::Up };
        if state > pits[p] {
            pits[p] = state;
            who[p] = if name.is_empty() { res } else { name };
        }
    }
    let Ok(mut watch) = WATCH.try_lock() else { return };
    let k = match watch.iter().position(|h| h.0 == world) {
        Some(k) => k,
        // 坑里一直没怪的世界（菜单、别的画面）不记
        None if pits == [Pit::Empty; 2] => return,
        None => {
            if watch.len() >= 16 {
                watch.remove(0);
            }
            watch.push((world, [Watch::default(); 2]));
            watch.len() - 1
        }
    };
    let now = q(world + f.now);
    for (p, off) in [(0, f.top), (1, f.bottom)] {
        let slot = world + off;
        let next = q(slot);
        let w = &mut watch[k].1[p];
        let was = w.held;
        if hide(w, pits[p], now, next) {
            std::ptr::write_unaligned(slot as *mut u64, now);
            if was != Some(next) {
                let how = match pits[p] {
                    Pit::Up => "is up",
                    Pit::Dying => "is dying, the camp not cleared yet",
                    Pit::Empty => "just left the screen, the camp not cleared yet",
                };
                say(format!("PIT world {world:#x} {}: {} {how}, but the game would count down {} on the minimap (next spawn \
                             tick {next}, now {now}) - not drawn", PIT_NAMES[p], who[p], clock(next - now)));
            }
        } else if was.is_some() && w.held.is_none() {
            say(if next > now {
                format!("PIT world {world:#x} {}: the camp cleared, the minimap counts down {} as the game says (next spawn \
                         tick {next}, now {now})", PIT_NAMES[p], clock(next - now))
            } else {
                format!("PIT world {world:#x} {}: the monster left the screen (now {now}, next spawn tick {next})", PIT_NAMES[p])
            });
        }
    }
}

#[cfg(windows)]
fn find_fields() -> Result<Fields, String> {
    #[link(name = "kernel32")]
    extern "system" {
        // 和 screen.rs 里的声明一样写 isize（同一个函数两种写法编译器会警告）
        fn GetModuleHandleW(name: *const u16) -> isize;
    }
    let module = unsafe { GetModuleHandleW(std::ptr::null()) };
    if module == 0 {
        return Err("no module handle".into());
    }
    let img = unsafe { game_places::Image::from_module_light(module as usize)? };
    fields_in(img.text, img.text_rva)
}

#[cfg(not(windows))]
fn find_fields() -> Result<Fields, String> {
    Err("not Windows".into())
}

/// 加载时挂上（一个 DLL 只挂一次）。
pub fn install_once() {
    INSTALL.call_once(|| match FIELDS.get_or_init(find_fields) {
        Ok(f) => match game_places::hook::add("league_dragons_pit_timers", fix, |m: &str| wlog(m)) {
            Ok(p) => wlog(format!(
                "PIT on: {p}: the minimap's pit countdowns are display world +{:#x} (now) / +{:#x} (top pit) / +{:#x} (bottom \
                 pit), copied there by the game at rva {:#x}; not drawn while the pit's monster is up",
                f.now, f.top, f.bottom, f.at
            )),
            Err(e) => wlog(format!("PIT off ({e}): the minimap draws the game's pit countdowns as they are")),
        },
        Err(e) => wlog(format!("PIT off ({e}): the minimap draws the game's pit countdowns as they are")),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0.8.0 正式版那几条指令（rva 0xd1e24f）原样。
    const REAL: [u8; 40] = [
        0x48, 0x8b, 0x48, 0x30, 0x48, 0x8b, 0x95, 0x80, 0x08, 0x00, 0x00, 0x48, 0x89, 0x8a, 0xe8, 0x02, 0x00, 0x00, 0x48, 0x8b,
        0x48, 0x38, 0x48, 0x89, 0x8a, 0x00, 0x03, 0x00, 0x00, 0x48, 0x8b, 0x48, 0x40, 0x48, 0x89, 0x8a, 0x18, 0x03, 0x00, 0x00,
    ];

    #[test]
    fn reads_the_three_offsets() {
        let mut text = vec![0xccu8; 300];
        // 一段只像开头的（mov rcx, [rax+0x30] 之后不一样）不算
        text[10..14].copy_from_slice(&REAL[..4]);
        text[100..140].copy_from_slice(&REAL);
        let f = fields_in(&text, 0x1000).unwrap();
        assert_eq!(f, Fields { now: 0x2e8, top: 0x300, bottom: 0x318, at: 0x1000 + 100 });
    }

    #[test]
    fn two_copies_or_none_or_odd_offsets_are_not_used() {
        let mut text = vec![0x90u8; 200];
        assert!(fields_in(&text, 0).is_err());
        text[0..40].copy_from_slice(&REAL);
        text[100..140].copy_from_slice(&REAL);
        assert!(fields_in(&text, 0).is_err(), "two places: which one?");
        let mut odd = REAL;
        odd[25..29].copy_from_slice(&0x2e8u32.to_le_bytes());
        assert!(fields_in(&odd, 0).is_err(), "the same field twice");
        let mut far = REAL;
        far[36..40].copy_from_slice(&0x12_0000u32.to_le_bytes());
        assert!(fields_in(&far, 0).is_err(), "not a field of the display world");
    }

    /// 装着的游戏在本机时核对一下（CI 上没有就跳过）。
    #[test]
    fn the_installed_game_if_here() {
        let path = std::env::var("TFM2_EXE")
            .unwrap_or_else(|_| "D:/steam/steamapps/common/Teamfight Manager2/TeamfightManager2.exe".to_string());
        let Ok(data) = std::fs::read(&path) else {
            eprintln!("no game at {path}: skipped");
            return;
        };
        let img = game_places::Image::from_file(&data).expect("the game's EXE parses");
        let f = fields_in(img.text, img.text_rva).expect("the installed game copies the countdowns once");
        assert_eq!((f.now, f.top, f.bottom), (0x2e8, 0x300, 0x318), "{f:x?}");
        eprintln!("the installed game: {f:x?}");
    }

    #[test]
    fn which_pit() {
        assert_eq!(pit_of("epic_monster", "epic_monster"), Some(0));
        assert_eq!(pit_of("epic_monster", "asset/base/aseprite_resources/ingame/league_baron"), Some(0));
        assert_eq!(pit_of("serpen_monster", "serpen_monster"), Some(1));
        assert_eq!(pit_of("serpen_monster", "asset/base/aseprite_resources/ingame/league_drake_ocean_rift"), Some(1));
        // 别的模组换了资源名，名字还是游戏的
        assert_eq!(pit_of("serpen_monster", "smart_drake_ocean"), Some(1));
        assert_eq!(pit_of("epic_monster", ""), Some(0));
        // 先锋、巢虫活着时游戏本来就不倒数，不看；英雄、特效的名字碰巧带 epic / serpen 的不算
        assert_eq!(pit_of("tfm2_rift_herald", "tfm2_rift_herald"), None);
        assert_eq!(pit_of("rift_voidgrub_L", ""), None);
        assert_eq!(pit_of("epic_swordsman", "epic_swordsman"), None);
        assert_eq!(pit_of("serpentine_fx", "serpentine_fx"), None);
        assert_eq!(pit_of("tower", "tower"), None);
        assert_eq!(pit_of("nexus", "nexus"), None);
        assert_eq!(pit_of("hypnotist", "hypnotist"), None);
        assert!(dying("dead") && dying("e_dead") && dying("die") && !dying("idle") && !dying("attack_left") && !dying(""));
    }

    const M: u64 = 3600; // 一分钟

    /// Rin 的峡谷：20:00 男爵出生那一刻游戏把下次刷新记成 26:00，活着的时候不画，死了营地清空换成真的 6 分钟才画。
    #[test]
    fn rift_first_baron_is_not_counted_down_while_up() {
        let mut w = Watch::default();
        // 19:50 坑空着，倒数 0:10 到 20:00：照画
        assert!(!hide(&mut w, Pit::Empty, 20 * M - 600, 20 * M));
        // 20:00 男爵出生，游戏记成 26:00：不画
        assert!(hide(&mut w, Pit::Up, 20 * M, 26 * M));
        assert!(hide(&mut w, Pit::Up, 23 * M, 26 * M));
        // 上一帧写成了「现在」，这一帧还没来新消息：本来就不画，也别忘了那个数
        assert!(!hide(&mut w, Pit::Up, 23 * M, 23 * M));
        assert_eq!(w.held, Some(26 * M));
        // 23:00 被打死，在播 dead，营地还没清空：还是 26:00，不画
        assert!(hide(&mut w, Pit::Dying, 23 * M + 2, 26 * M));
        // 清空了：29:00（死后 6 分钟），照画
        assert!(!hide(&mut w, Pit::Dying, 23 * M + 8, 29 * M + 8));
        assert_eq!(w.held, None);
        assert!(!hide(&mut w, Pit::Dying, 23 * M + 9, 29 * M + 8));
        assert!(!hide(&mut w, Pit::Empty, 23 * M + 60, 29 * M + 8));
    }

    /// 画面上的男爵不播死亡动画、被打死就没了：营地清空前那几 tick 也不画错的数。
    #[test]
    fn a_baron_that_vanishes_at_once() {
        let mut w = Watch::default();
        assert!(hide(&mut w, Pit::Up, 20 * M, 26 * M));
        assert!(hide(&mut w, Pit::Up, 23 * M, 26 * M));
        for t in 1..8 {
            assert!(hide(&mut w, Pit::Empty, 23 * M + t, 26 * M), "tick +{t}");
        }
        assert!(!hide(&mut w, Pit::Empty, 23 * M + 8, 29 * M + 8));
        assert_eq!(w.held, None);
        assert!(!hide(&mut w, Pit::Empty, 23 * M + 9, 29 * M + 8));
    }

    /// 怪不见了、数又一直没变（没见过）：过了 GRACE 照游戏的画，不会一直藏着。
    #[test]
    fn gone_for_good_is_drawn_after_the_grace() {
        let mut w = Watch::default();
        assert!(hide(&mut w, Pit::Up, 20 * M, 26 * M));
        assert!(hide(&mut w, Pit::Empty, 20 * M + GRACE, 26 * M));
        assert!(!hide(&mut w, Pit::Empty, 20 * M + GRACE + 1, 26 * M));
        assert_eq!(w.held, None);
        assert!(!hide(&mut w, Pit::Empty, 20 * M + GRACE + 2, 26 * M));
    }

    /// 同一块显示世界开了新的一局：上一局记的不算。
    #[test]
    fn a_new_match_starts_clean() {
        let mut w = Watch { held: Some(5 * M), seen: Some(30 * M) };
        assert!(!hide(&mut w, Pit::Empty, 60, 5 * M));
        assert_eq!(w.held, None);
    }

    /// 原版的规矩：活着时下次刷新停在出生那一刻，死了营地清空才记复活时间。这里一个数也不改。
    #[test]
    fn native_respawns_are_left_alone() {
        let mut w = Watch::default();
        assert!(!hide(&mut w, Pit::Empty, 0, 5 * M));
        assert!(!hide(&mut w, Pit::Up, 5 * M, 5 * M));
        assert!(!hide(&mut w, Pit::Up, 7 * M, 5 * M));
        // 打死了，营地清空，dead 还在播：复活倒数马上照画
        assert!(!hide(&mut w, Pit::Dying, 7 * M + 6, 12 * M + 6));
        // 画面上的怪不播死亡动画直接没了也一样
        assert!(!hide(&mut w, Pit::Empty, 7 * M + 7, 12 * M + 6));
        assert!(!hide(&mut w, Pit::Empty, 7 * M + 60, 12 * M + 6));
        assert_eq!(w.held, None);
    }

    /// 尸体一直不走的话（没见过），营地一清空也照画，不会一直藏着。
    #[test]
    fn a_body_that_stays_does_not_hide_the_respawn() {
        let mut w = Watch::default();
        assert!(hide(&mut w, Pit::Up, 20 * M, 26 * M));
        assert!(!hide(&mut w, Pit::Dying, 21 * M + 8, 27 * M + 8));
        for t in 0..100 {
            assert!(!hide(&mut w, Pit::Dying, 21 * M + 9 + t, 27 * M + 8));
        }
    }

    #[test]
    fn clock_like_the_minimap() {
        assert_eq!(clock(6 * M), "6:00");
        assert_eq!(clock(6 * M - 1), "5:59");
        assert_eq!(clock(59), "0:00");
    }
}
