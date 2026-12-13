//! 小地图（0.2.0，用户 2026-12-13：「小地图也可以更新一下 参考一下工坊最热门的小地图的美术 还原出来一个小版本的召唤师峡谷地图
//! 还可以加上高地塔和水晶 还有塔皮镀层」「我要做的是我们的小地图 没搞错吧 我们有个小地图mod」「改 league_rift」，看过效果图后
//! 「按照你推荐的来」：方案二）。
//!
//! - 底图 minimap_5v5_bg.png 由 paint_rift.py 画：英雄联盟小地图的配色（深色的野区、浅色的路和营地空地、青灰石板的基地、
//!   青色的河），墙是游戏自己的墙（寻路和视野认的是它们）。高地塔和召唤水晶画在底图上——游戏里没有这两种建筑，只是样子，
//!   不会被推掉。
//! - 游戏自己画的塔和基地水晶的图标（`minimap_icons#sheet` 上的 `blue_tower_0` 之类，每帧排进界面那张 `"UI"`）在
//!   `post_render` 里就地换成本包图上的：图名换成一样长的本包的图（[`OWN_SHEET`]，本机有英雄联盟的图标图时换成
//!   [`LOL_SHEET`]），UV 换到那一块，画的位置按图标的中心重新摆（塔带镀层格子时高 22，往下多 4 行）。排的先后不动，所以
//!   英雄的头像照样盖在塔上面。
//! - 本机有英雄联盟的那一套（`tools/lol/rift_minimap_lol.py` 在这台机器上从英雄联盟的文件做出来，不进仓库）：底图也换成
//!   [`LOL_BG`]（高地塔、水晶用英雄联盟的图标画的那张），图标用 [`LOL_SHEET`]。没有就用仓库里自己画的。
//! - 镀层格子：src/plates.rs（要开着 Turret Plating 才有）。
//!
//! 命令的样子（0.8.0 的 EXE：小地图的画法在 0x3545c91 起，`0x1d7940` 造带边框的贴图命令、`0x1d77a0` 照图上的一块抄一条）：
//! 种类 4（标记 0x8000_0000_0000_0004），名字是命令自己的 String（+8：容量、指针、长度，容量 = 长度），UV（x、y、宽、高，
//! 按比例）在 +0x68，画在哪（x、y、宽、高）在 +0x78，z（都是 100，先排的在下面）在 +0x88。底图画在 320 x 320、UV 是
//! (0, 0, 1, 1)：每帧先认出底图、核对这两样，对不上就什么都不改，日志 `MINIMAP off` 写明看到了什么。
//! 换名字只就地改（新名字和原来一样长），借来的名字（容量是 [`BORROWED`]：游戏数据里共用的那一份）换成进程堆上的一份
//! （league_dragons portrait.rs 的做法：游戏用 HeapFree(GetProcessHeap()) 放掉命令的名字，System 分配器就是这个堆）。

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use mod_api_stable::*;

use super::plates::{self, Plating, FULL, SLOTS};
use super::ui::{self, Peek, Process, CMD};
use super::{counted, wlog};

/// 界面那张渲染层。
pub const UI: &str = "UI";
/// 游戏的小地图底图（`mod.override_info` 把它指到本包的 minimap_5v5_bg.png）。
pub const BG: &[u8] = b"asset/base/aseprite_resources/ingame/5v5/minimap_5v5_bg";
/// 游戏的小地图图标图。
pub const ICONS: &[u8] = b"asset/base/aseprite_resources/ingame/minimap_icons#sheet";
/// 本机的英雄联盟版底图：和 [`BG`] 一样长。
pub const LOL_BG: &[u8] = b"asset/league_rift/aseprite_resources/ingame/5v5/lol_map";
/// 本包自己画的图标图（仓库里的）：和 [`ICONS`] 一样长。
pub const OWN_SHEET: &[u8] = b"asset/league_rift/aseprite_resources/ingame/mm_own#sheet";
/// 本机的英雄联盟图标图：和 [`ICONS`] 一样长。
pub const LOL_SHEET: &[u8] = b"asset/league_rift/aseprite_resources/ingame/mm_lol#sheet";
/// 资源名 `asset/league_rift/<路径>` 是 mod 文件夹里的 `<路径>.png`。
const OWN_PREFIX: &str = "asset/league_rift/";

/// 名字的容量是这个数：借来的（`Cow::Borrowed`）。
pub const BORROWED: u64 = 0x8000_0000_0000_0000;
const TAG_PICTURE: u64 = 0x8000_0000_0000_0004;
const AT_NAME: usize = 0x08;
const AT_UV: usize = 0x68;
const AT_DEST: usize = 0x78;
/// 一次读多少条命令。
const BLOCK: usize = 64;
/// 底图画多大（游戏按 320 画；界面缩放了就按比例）、盖住多大的地图（世界单位）。
pub const MAP_PX: f32 = 320.0;
pub const MAP_UNITS: f32 = 960_000.0;

// ===================== 本包的图标图 =====================

/// 图上的排法（paint_rift.py 的 `icon_sheet` 一样）：每格 [`CELL_W`] x [`CELL_H`]，第 0 行蓝方、第 1 行红方；第 0 格基地水晶
/// （18 x 18），第 1 格塔（16 x 18），往后是带镀层格子的塔（16 x 22，格子在塔下面 4 行）：一共 t 层、还剩 n 层的在第
/// 1 + t(t+1)/2 + n 格（t = 1..=5）。东西放在格子里 x 往右 1（基地水晶 0）、y 0 起。
pub const CELL_W: u32 = 18;
pub const CELL_H: u32 = 24;
pub const COLS: u32 = 22;
pub const SHEET_W: u32 = CELL_W * COLS;
pub const SHEET_H: u32 = CELL_H * 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Nexus,
    Tower,
    /// (还剩几层, 一共几层)
    Plated(u32, u32),
}

/// 图上的一块（像素：x, y, 宽, 高）。
pub fn rect(icon: Icon, team: usize) -> [u32; 4] {
    let y = team.min(1) as u32 * CELL_H;
    match icon {
        Icon::Nexus => [0, y, 18, 18],
        Icon::Tower => [CELL_W + 1, y, 16, 18],
        Icon::Plated(n, t) => [(1 + t * (t + 1) / 2 + n.min(t)) * CELL_W + 1, y, 16, 22],
    }
}

pub fn uv(icon: Icon, team: usize) -> [f32; 4] {
    let r = rect(icon, team);
    [r[0] as f32 / SHEET_W as f32, r[1] as f32 / SHEET_H as f32, r[2] as f32 / SHEET_W as f32, r[3] as f32 / SHEET_H as f32]
}

/// 本包图上的 UV -> (图标, 队伍)。
pub fn icon_of_uv(uv: [f32; 4]) -> Option<(Icon, usize)> {
    let x = (uv[0] * SHEET_W as f32).round() as i64;
    let y = (uv[1] * SHEET_H as f32).round() as i64;
    let team = match y {
        0 => 0,
        y if y == CELL_H as i64 => 1,
        _ => return None,
    };
    let mut all = vec![Icon::Nexus, Icon::Tower];
    for t in 1..=plates::MOST_PLATES as u32 {
        all.extend((0..=t).map(|n| Icon::Plated(n, t)));
    }
    all.into_iter().find(|&i| rect(i, team)[0] as i64 == x).map(|i| (i, team))
}

/// 中心在 (cx, cy)、缩放 `s` 的这个图标画在哪（x, y, 宽, 高）：塔和游戏自己的一样，中心在 (7, 9) 那一点上（游戏的塔是
/// 14 x 18，本包的宽 16，往左多 1）；格子在塔下面多出来的 4 行。
pub fn dest(icon: Icon, centre: (f32, f32), s: f32) -> [f32; 4] {
    let (cx, cy) = centre;
    match icon {
        Icon::Nexus => [cx - 9.0 * s, cy - 9.0 * s, 18.0 * s, 18.0 * s],
        Icon::Tower => [cx - 8.0 * s, cy - 9.0 * s, 16.0 * s, 18.0 * s],
        Icon::Plated(..) => [cx - 8.0 * s, cy - 9.0 * s, 16.0 * s, 22.0 * s],
    }
}

/// 游戏的图标图（minimap_icons#data.sprite_sheet）上的塔和基地水晶：(基地水晶?, 队伍, x, 宽)，按比例；y 都是 0、高 9/13。
const GAME_ICONS: [(bool, usize, f32, f32); 4] = [
    (false, 0, 0.288_888_9, 0.077_777_78),
    (false, 1, 0.377_777_8, 0.077_777_78),
    (true, 0, 0.655_555_6, 0.1),
    (true, 1, 0.766_666_7, 0.1),
];

/// 游戏图标图上的 UV -> (基地水晶?, 队伍)；别的图标（英雄、小兵、野怪）：None。
pub fn game_icon(uv: [f32; 4]) -> Option<(bool, usize)> {
    let near = |a: f32, b: f32| (a - b).abs() < 0.003;
    if !near(uv[1], 0.0) || !near(uv[3], 9.0 / 13.0) {
        return None;
    }
    GAME_ICONS.iter().find(|g| near(uv[0], g.2) && near(uv[2], g.3)).map(|g| (g.0, g.1))
}

// ===================== 读命令 =====================

/// 一条命令：地址、名字 {容量, 指针, 原样}、UV、画在哪。
#[derive(Clone, Debug, PartialEq)]
pub struct Cmd {
    pub at: usize,
    pub cap: u64,
    pub ptr: usize,
    pub name: Vec<u8>,
    pub uv: [f32; 4],
    pub dest: [f32; 4],
}

/// 塔、基地水晶的一条：游戏的图（`ours` 假）还是已经换成本包的。
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub cmd: Cmd,
    pub nexus: bool,
    pub team: usize,
    pub ours: bool,
}

#[derive(Debug, Default)]
pub struct Found {
    /// 底图（游戏的名字或已经换成 [`LOL_BG`] 的）。
    pub bg: Vec<Cmd>,
    pub marks: Vec<Mark>,
    /// 图标图上别的东西（英雄、小兵、野怪……）有几条。
    pub other_icons: usize,
    /// 名字对、可 UV 认不出来的（日志用）。
    pub odd: Vec<String>,
}

fn f4(c: &[u8], at: usize) -> [f32; 4] {
    std::array::from_fn(|q| ui::f32_in(c, at + 4 * q))
}

/// 一条命令的字节（日志用）。
pub fn hex(c: &[u8]) -> String {
    c.chunks(8).map(|w| w.iter().map(|b| format!("{b:02x}")).collect::<String>()).collect::<Vec<_>>().join(" ")
}

/// 读一遍界面命令表（`list` 起 `n` 条）：小地图的底图和塔、基地水晶的图标（只读，不写）。
pub fn scan(p: &dyn Peek, list: usize, n: usize) -> Found {
    let mut out = Found::default();
    let mut i = 0;
    while i < n {
        let take = BLOCK.min(n - i);
        let Some(block) = ui::bytes(p, list + i * CMD, take * CMD) else { break };
        for j in 0..take {
            let c = &block[j * CMD..(j + 1) * CMD];
            if ui::u64_in(c, 0) != TAG_PICTURE {
                continue;
            }
            let (cap, ptr, len) = (ui::u64_in(c, AT_NAME), ui::u64_in(c, AT_NAME + 8) as usize, ui::u64_in(c, AT_NAME + 16) as usize);
            if len != BG.len() && len != ICONS.len() {
                continue;
            }
            let Some(name) = ui::bytes(p, ptr, len) else { continue };
            let cmd = Cmd { at: list + (i + j) * CMD, cap, ptr, uv: f4(c, AT_UV), dest: f4(c, AT_DEST), name };
            if cmd.name == BG || cmd.name == LOL_BG {
                out.bg.push(cmd);
            } else if cmd.name == ICONS {
                match game_icon(cmd.uv) {
                    Some((nexus, team)) => out.marks.push(Mark { cmd, nexus, team, ours: false }),
                    None => out.other_icons += 1,
                }
            } else if cmd.name == OWN_SHEET || cmd.name == LOL_SHEET {
                match icon_of_uv(cmd.uv) {
                    Some((icon, team)) => out.marks.push(Mark { cmd, nexus: icon == Icon::Nexus, team, ours: true }),
                    None => out.odd.push(format!("#{} {:?} uv {:?}: {}", i + j, String::from_utf8_lossy(&cmd.name), cmd.uv, hex(c))),
                }
            }
        }
        i += take;
    }
    out
}

// ===================== 怎么改 =====================

/// 用哪一套图。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// 本机有英雄联盟的底图和图标图。
    Lol,
    /// 仓库里本包自己画的。
    Own,
}

impl Style {
    pub fn sheet(self) -> &'static [u8] {
        match self {
            Style::Lol => LOL_SHEET,
            Style::Own => OWN_SHEET,
        }
    }

    /// 底图换成什么名字（自己画的那张由 `mod.override_info` 接手，名字不用改）。
    pub fn bg(self) -> &'static [u8] {
        match self {
            Style::Lol => LOL_BG,
            Style::Own => BG,
        }
    }
}

/// 一处改动。
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub cmd: Cmd,
    pub name: &'static [u8],
    pub uv: [f32; 4],
    pub dest: [f32; 4],
    /// 塔的哪一座（基地水晶、认不出来的塔：None）。
    pub slot: Option<usize>,
    pub icon: Icon,
    pub team: usize,
}

#[derive(Debug, Default)]
pub struct Plan {
    /// 底图：画在哪、缩放。
    pub map: [f32; 4],
    pub scale: f32,
    pub bg: Option<Cmd>,
    pub edits: Vec<Edit>,
    /// 塔的图标在哪都对不上本包摆的塔（日志用）。
    pub strays: Vec<String>,
}

/// 底图像不像：UV (0, 0, 1, 1)、宽高相等、大小合理。
pub fn bg_ok(bg: &Cmd) -> Result<(), String> {
    let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
    if !(near(bg.uv[0], 0.0) && near(bg.uv[1], 0.0) && near(bg.uv[2], 1.0) && near(bg.uv[3], 1.0)) {
        return Err(format!("the minimap's background has the UV {:?} (want 0, 0, 1, 1)", bg.uv));
    }
    let [x, y, w, h] = bg.dest;
    if !(x.is_finite() && y.is_finite() && (w - h).abs() < 0.5 && (80.0..4000.0).contains(&w)) {
        return Err(format!("the minimap's background is drawn at {:?} (want a square 80 to 4000 wide)", bg.dest));
    }
    Ok(())
}

/// 图标的中心：游戏的塔、基地水晶是画的那一块的正中；本包的塔中心在 (8, 9) 那一点（下面可能还有格子）。
pub fn centre(m: &Mark) -> (f32, f32) {
    let [x, y, w, h] = m.cmd.dest;
    if m.ours && !m.nexus {
        let s = w / 16.0;
        (x + 8.0 * s, y + 9.0 * s)
    } else {
        (x + w / 2.0, y + h / 2.0)
    }
}

/// 这一帧要怎么改（不写）：`low` 是屏幕这一刻每座塔最低的血。
pub fn plan(f: &Found, style: Style, plating: &Plating, low: &[u16; SLOTS]) -> Result<Plan, String> {
    let bg = f.bg.first().ok_or("no minimap background this frame")?;
    bg_ok(bg)?;
    let map = bg.dest;
    let s = map[2] / MAP_PX;
    let mut out = Plan { map, scale: s, ..Default::default() };
    if bg.name != style.bg() {
        out.bg = Some(bg.clone());
    }
    for m in &f.marks {
        let c = centre(m);
        let world = ((c.0 - map[0]) / map[2] * MAP_UNITS, (c.1 - map[1]) / map[3] * MAP_UNITS);
        let (icon, slot) = if m.nexus {
            (Icon::Nexus, None)
        } else {
            let slot = plates::slot_at(m.team, world.0 as f64, world.1 as f64);
            if slot.is_none() {
                out.strays.push(format!("a {} tower icon at ({:.0}, {:.0}) = world ({:.0}, {:.0})", ["blue", "red"][m.team.min(1)],
                                        c.0, c.1, world.0, world.1));
            }
            let plated = slot.and_then(|sl| plating.of(sl, low[sl]));
            (plated.map_or(Icon::Tower, |(n, t)| Icon::Plated(n as u32, t as u32)), slot)
        };
        out.edits.push(Edit {
            cmd: m.cmd.clone(),
            name: style.sheet(),
            uv: uv(icon, m.team),
            dest: dest(icon, c, s),
            slot,
            icon,
            team: m.team,
        });
    }
    Ok(out)
}

// ===================== 写 =====================

/// 命令的名字换成 `to`（一样长）：自己的就地改，借来的换成进程堆上的一份。-> 怎么换的；换不了：None。
///
/// # Safety
/// `cmd` 是这一帧还没画的命令，`cmd.ptr`、`cmd.cap` 是刚从它读出来的。
pub unsafe fn rename(cmd: &Cmd, to: &[u8]) -> Option<&'static str> {
    if cmd.name == to {
        return Some("kept");
    }
    if to.len() != cmd.name.len() {
        return None;
    }
    if cmd.cap & BORROWED == 0 && cmd.cap as usize >= to.len() {
        std::ptr::copy_nonoverlapping(to.as_ptr(), cmd.ptr as *mut u8, to.len());
        return Some("in place");
    }
    if cmd.cap != BORROWED {
        return None;
    }
    let layout = Layout::from_size_align(to.len(), 1).ok()?;
    let new = System.alloc(layout);
    if new.is_null() {
        return None;
    }
    std::ptr::copy_nonoverlapping(to.as_ptr(), new, to.len());
    let field = (cmd.at + AT_NAME) as *mut u64;
    field.write_unaligned(to.len() as u64);
    field.add(1).write_unaligned(new as u64);
    Some("a copy of its own")
}

unsafe fn put4(at: usize, v: [f32; 4]) {
    let p = at as *mut f32;
    for (q, x) in v.iter().enumerate() {
        p.add(q).write_unaligned(*x);
    }
}

/// 照 [`plan`] 改。-> (改了几条, 改不了的)。
///
/// # Safety
/// 同 [`rename`]：计划是这一帧刚读出来的。
pub unsafe fn apply(p: &Plan, style: Style) -> (usize, Vec<String>) {
    let mut done = 0;
    let mut failed = Vec::new();
    if let Some(bg) = &p.bg {
        match rename(bg, style.bg()) {
            Some(_) => done += 1,
            None => failed.push(format!("the background's name (capacity {:#x})", bg.cap)),
        }
    }
    for e in &p.edits {
        if rename(&e.cmd, e.name).is_none() {
            failed.push(format!("a {:?} icon's name (capacity {:#x})", e.icon, e.cmd.cap));
            continue;
        }
        put4(e.cmd.at + AT_UV, e.uv);
        put4(e.cmd.at + AT_DEST, e.dest);
        done += 1;
    }
    (done, failed)
}

// ===================== 每帧 =====================

/// 这个 DLL 所在的文件夹：`mods/league_rift`。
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
        PathBuf::from(OsString::from_wide(&buf[..n])).parent().map(|p| p.to_path_buf())
    }
}

#[cfg(not(windows))]
pub fn dll_dir() -> Option<PathBuf> {
    None
}

/// 资源名对应的文件（mod 文件夹里）。
pub fn file_of(name: &[u8]) -> PathBuf {
    let rel = std::str::from_utf8(name).unwrap_or("").trim_start_matches(OWN_PREFIX);
    PathBuf::from(format!("{rel}.png"))
}

/// 用哪一套（看一次盘）：英雄联盟的底图和图标图都在 -> Lol；自己画的图标图在 -> Own；都不在：None（不改）。
fn style() -> (Option<Style>, &'static str) {
    static STYLE: OnceLock<(Option<Style>, String)> = OnceLock::new();
    let (s, note) = STYLE.get_or_init(|| {
        let Some(dir) = dll_dir() else { return (None, "the mod's folder is unknown".to_string()) };
        let has = |name: &[u8]| dir.join(file_of(name)).is_file();
        if has(LOL_BG) && has(LOL_SHEET) {
            (Some(Style::Lol), format!("League's own structure icons ({} and {}, made on this machine)",
                                       file_of(LOL_BG).display(), file_of(LOL_SHEET).display()))
        } else if has(OWN_SHEET) {
            (Some(Style::Own), format!("this mod's own icons ({}; League's: background {}, icons {})", file_of(OWN_SHEET).display(),
                                       has(LOL_BG), has(LOL_SHEET)))
        } else {
            (None, format!("{} is not in {}", file_of(OWN_SHEET).display(), dir.display()))
        }
    });
    (*s, note.as_str())
}

struct Seen {
    /// 上一句总的（变了才写）。
    told: String,
    /// 屏幕上那一场、Turret Plating 的配置（换一场读一次）。
    plating: Option<(Option<(u64, u64)>, Plating)>,
    /// 每座塔上次画的图标（变了写一行）：屏幕上那一场。
    drawn: Option<((u64, u64), [Option<Icon>; SLOTS])>,
}

static SEEN: Mutex<Seen> = Mutex::new(Seen { told: String::new(), plating: None, drawn: None });

fn tell(seen: &mut Seen, line: String) {
    if seen.told != line {
        seen.told.clone_from(&line);
        if let Some(k) = counted("minimap") {
            wlog(format!("{line} #{k}"));
        }
    }
}

/// 每帧（比赛画面上）：小地图的底图和塔、基地水晶的图标换成本包的。
pub fn fix(ctx: &StableClient<'_>) {
    let Ok(mut seen) = SEEN.lock() else { return };
    let (style, note) = style();
    let Some(style) = style else {
        tell(&mut seen, format!("MINIMAP off: {note} - the game's own icons stay"));
        return;
    };
    let p = Process;
    let (list, n) = match ui::list_now(ctx, &p, UI) {
        Ok(v) => v,
        Err(why) => {
            tell(&mut seen, format!("MINIMAP off: {why}"));
            return;
        }
    };
    let found = scan(&p, list, n);
    if found.bg.is_empty() {
        // 小地图没画（比赛画面以外、过场）：什么都不说，免得每次进出都写
        return;
    }
    let t = game_places::clock::screen_tick();
    let (screen, low) = plates::low_at(t.unwrap_or(0)).map_or((None, [FULL; SLOTS]), |(sc, l)| (Some(sc), l));
    let fresh = seen.plating.as_ref().is_none_or(|(sc, _)| *sc != screen);
    if fresh {
        let pl = plates::read_plating();
        if let Some(k) = counted("plating") {
            wlog(format!("PLATING {} for the screen's match {screen:?}: {} #{k}", if pl.on { "on" } else { "off" }, pl.note));
        }
        seen.plating = Some((screen, pl));
    }
    let plating = seen.plating.as_ref().map(|x| x.1.clone()).unwrap_or_default();
    let plan = match plan(&found, style, &plating, &low) {
        Ok(v) => v,
        Err(why) => {
            let first = found.bg.first().map(|c| format!("{:?} at {:#x}", String::from_utf8_lossy(&c.name), c.at)).unwrap_or_default();
            tell(&mut seen, format!("MINIMAP off: {why} ({first}) - nothing changed"));
            return;
        }
    };
    let (done, failed) = unsafe { apply(&plan, style) };
    let towers = plan.edits.iter().filter(|e| e.icon != Icon::Nexus).count();
    tell(&mut seen, format!(
        "MINIMAP on: {note}; the background at {:?} (scale {:.2}){}; {} tower icons ({} placed on this mod's towers), {} nexus \
         icons, {} other icons of the game's sheet; {} commands changed{}{}",
        plan.map, plan.scale, if plan.bg.is_some() { ", renamed to League's" } else { "" }, towers,
        plan.edits.iter().filter(|e| e.slot.is_some()).count(), plan.edits.len() - towers, found.other_icons, done,
        if failed.is_empty() { String::new() } else { format!("; not changed: {failed:?}") },
        if plan.strays.is_empty() { String::new() } else { format!("; strays: {:?}", plan.strays) }));
    for odd in found.odd.iter().take(2) {
        if let Some(k) = counted("minimap odd") {
            wlog(format!("MINIMAP odd: {odd} #{k}"));
        }
    }
    // 每座塔的格子变了写一行
    let sc = screen.unwrap_or((u64::MAX, u64::MAX));
    if seen.drawn.as_ref().is_none_or(|d| d.0 != sc) {
        seen.drawn = Some((sc, [None; SLOTS]));
    }
    if let Some((_, drawn)) = seen.drawn.as_mut() {
        for e in &plan.edits {
            let Some(slot) = e.slot else { continue };
            if drawn[slot] != Some(e.icon) {
                if drawn[slot].is_some() {
                    if let Some(k) = counted("plates") {
                        wlog(format!("PLATES {}: {:?} -> {:?} (lowest health {:.1}%) at screen t={t:?} #{k}",
                                     plates::slot_name(slot), drawn[slot], e.icon, low[slot] as f32 / 10.0));
                    }
                }
                drawn[slot] = Some(e.icon);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TOWERS;

    fn png_dims(path: &std::path::Path) -> (u32, u32) {
        let b = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(&b[12..16], b"IHDR", "{}", path.display());
        (u32::from_be_bytes(b[16..20].try_into().unwrap()), u32::from_be_bytes(b[20..24].try_into().unwrap()))
    }

    fn here() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn our_names_are_as_long_as_the_games() {
        assert_eq!(BG.len(), 55);
        assert_eq!(ICONS.len(), 56);
        assert_eq!(LOL_BG.len(), BG.len());
        assert_eq!(OWN_SHEET.len(), ICONS.len());
        assert_eq!(LOL_SHEET.len(), ICONS.len());
        assert_eq!(file_of(OWN_SHEET), PathBuf::from("aseprite_resources/ingame/mm_own#sheet.png"));
        assert_eq!(file_of(LOL_BG), PathBuf::from("aseprite_resources/ingame/5v5/lol_map.png"));
    }

    #[test]
    fn the_own_sheet_is_in_the_repo_at_its_size() {
        assert_eq!(png_dims(&here().join(file_of(OWN_SHEET))), (SHEET_W, SHEET_H));
        assert_eq!(png_dims(&here().join("aseprite_resources/ingame/5v5/minimap_5v5_bg.png")), (320, 320));
    }

    #[test]
    fn the_local_league_files_stay_out_of_git() {
        let ignore = std::fs::read_to_string(here().join("../../.gitignore")).unwrap();
        for name in [LOL_BG, LOL_SHEET] {
            let path = format!("addons/league_rift/{}", file_of(name).display());
            assert!(ignore.lines().any(|l| l.trim() == path), "{path} is not in .gitignore");
        }
    }

    fn every_icon() -> Vec<Icon> {
        let mut all = vec![Icon::Nexus, Icon::Tower];
        for t in 1..=plates::MOST_PLATES as u32 {
            all.extend((0..=t).map(|n| Icon::Plated(n, t)));
        }
        all
    }

    #[test]
    fn every_icon_has_a_cell_of_its_own_and_reads_back_from_its_uv() {
        let all = every_icon();
        assert_eq!(all.len() as u32, COLS);
        for team in 0..2 {
            let mut cols: Vec<u32> = Vec::new();
            for &i in &all {
                let r = rect(i, team);
                assert!(r[0] + r[2] <= SHEET_W && r[1] + r[3] <= SHEET_H, "{i:?} {r:?}");
                let col = r[0] / CELL_W;
                assert!(r[0] + r[2] <= (col + 1) * CELL_W && r[3] <= CELL_H, "{i:?} spills out of its cell: {r:?}");
                cols.push(col);
                assert_eq!(icon_of_uv(uv(i, team)), Some((i, team)));
            }
            cols.sort();
            cols.dedup();
            assert_eq!(cols.len(), all.len());
        }
        assert_eq!(icon_of_uv([0.5, 0.3, 0.1, 0.1]), None);
    }

    #[test]
    fn the_games_tower_and_nexus_icons_are_known_by_their_uv() {
        // minimap_icons#data.sprite_sheet 原样
        assert_eq!(game_icon([0.2888889, 0.0, 0.07777778, 0.6923077]), Some((false, 0)));
        assert_eq!(game_icon([0.37777779, 0.0, 0.07777778, 0.6923077]), Some((false, 1)));
        assert_eq!(game_icon([0.65555555, 0.0, 0.1, 0.6923077]), Some((true, 0)));
        assert_eq!(game_icon([0.76666665, 0.0, 0.1, 0.6923077]), Some((true, 1)));
        // 英雄、小兵、野怪
        assert_eq!(game_icon([0.0, 0.0, 0.13333334, 0.9230769]), None);
        assert_eq!(game_icon([0.46666667, 0.0, 0.044444446, 0.30769232]), None);
        assert_eq!(game_icon([0.5777778, 0.0, 0.06666667, 0.46153846]), None);
    }

    #[test]
    fn a_tower_keeps_its_centre_and_its_plates_hang_below() {
        let c = (100.0, 50.0);
        assert_eq!(dest(Icon::Tower, c, 1.0), [92.0, 41.0, 16.0, 18.0]);
        assert_eq!(dest(Icon::Plated(2, 4), c, 1.0), [92.0, 41.0, 16.0, 22.0]);
        assert_eq!(dest(Icon::Nexus, c, 2.0), [82.0, 32.0, 36.0, 36.0]);
        let ours = Mark { cmd: Cmd { at: 0, cap: 56, ptr: 0, name: OWN_SHEET.to_vec(), uv: uv(Icon::Plated(2, 4), 0),
                                     dest: dest(Icon::Plated(2, 4), c, 1.5) }, nexus: false, team: 0, ours: true };
        assert_eq!(centre(&ours), c);
        let game = Mark { cmd: Cmd { at: 0, cap: 56, ptr: 0, name: ICONS.to_vec(), uv: [0.2888889, 0.0, 0.07777778, 0.6923077],
                                     dest: [93.0, 41.0, 14.0, 18.0] }, nexus: false, team: 0, ours: false };
        assert_eq!(centre(&game), c);
    }

    // ---- 一张真的命令表（在测试进程的内存里），读、改、再读

    /// 测试里直接读指针（命令表是这个进程里的真内存）。
    struct Direct;
    impl Peek for Direct {
        fn read(&self, addr: usize, buf: &mut [u8]) -> bool {
            unsafe { std::ptr::copy_nonoverlapping(addr as *const u8, buf.as_mut_ptr(), buf.len()) };
            true
        }
    }

    struct Table {
        cmds: Vec<u8>,
        names: Vec<Box<[u8]>>,
    }

    impl Table {
        fn new(n: usize) -> Table {
            Table { cmds: vec![0u8; n * CMD], names: Vec::new() }
        }

        fn picture(&mut self, i: usize, name: &[u8], borrowed: bool, uv: [f32; 4], dest: [f32; 4]) {
            let b: Box<[u8]> = name.into();
            let ptr = b.as_ptr() as u64;
            self.names.push(b);
            let c = &mut self.cmds[i * CMD..(i + 1) * CMD];
            c[0..8].copy_from_slice(&TAG_PICTURE.to_le_bytes());
            let cap = if borrowed { BORROWED } else { name.len() as u64 };
            c[8..16].copy_from_slice(&cap.to_le_bytes());
            c[16..24].copy_from_slice(&ptr.to_le_bytes());
            c[24..32].copy_from_slice(&(name.len() as u64).to_le_bytes());
            for q in 0..4 {
                c[AT_UV + 4 * q..AT_UV + 4 * q + 4].copy_from_slice(&uv[q].to_le_bytes());
                c[AT_DEST + 4 * q..AT_DEST + 4 * q + 4].copy_from_slice(&dest[q].to_le_bytes());
            }
            c[0x88..0x8c].copy_from_slice(&100i32.to_le_bytes());
        }

        fn list(&self) -> usize {
            self.cmds.as_ptr() as usize
        }
    }

    /// 小地图在屏幕 (1500, 700)、320 见方：蓝方上路外塔、红方中路内塔、蓝方基地水晶、一个英雄头像、一个蓝方小兵。
    fn minimap() -> (Table, [f32; 4]) {
        let map = [1500.0, 700.0, 320.0, 320.0];
        let mut t = Table::new(8);
        t.picture(0, BG, false, [0.0, 0.0, 1.0, 1.0], map);
        let at = |x: i64, y: i64| (map[0] + x as f32 / 3000.0, map[1] + y as f32 / 3000.0);
        let top = TOWERS.iter().find(|t| t.0 == "Top").unwrap().1;
        let (cx, cy) = at(top.0, top.1);
        t.picture(1, ICONS, false, [0.2888889, 0.0, 0.07777778, 0.6923077], [cx - 7.0, cy - 9.0, 14.0, 18.0]);
        let mid2 = TOWERS.iter().find(|t| t.0 == "Mid2").unwrap().1;
        let (cx, cy) = at(mid2.1, mid2.0);
        t.picture(2, ICONS, true, [0.37777779, 0.0, 0.07777778, 0.6923077], [cx - 7.0, cy - 9.0, 14.0, 18.0]);
        let (nx, ny) = at(96_000, 864_000);
        t.picture(3, ICONS, false, [0.65555555, 0.0, 0.1, 0.6923077], [nx - 9.0, ny - 9.0, 18.0, 18.0]);
        t.picture(4, ICONS, false, [0.0, 0.0, 0.13333334, 0.9230769], [1600.0, 800.0, 24.0, 24.0]);
        t.picture(5, ICONS, false, [0.46666667, 0.0, 0.044444446, 0.30769232], [1610.0, 810.0, 8.0, 8.0]);
        (t, map)
    }

    fn plating() -> Plating {
        Plating { on: true, lines: [vec![80, 60, 40, 20], vec![80, 60, 40, 20], vec![]], note: String::new() }
    }

    #[test]
    fn the_minimap_is_found_and_reskinned_in_place() {
        let (t, map) = minimap();
        let f = scan(&Direct, t.list(), 8);
        assert_eq!(f.bg.len(), 1);
        assert_eq!(f.marks.len(), 3);
        assert_eq!(f.other_icons, 2);
        let mut low = [FULL; SLOTS];
        let top = TOWERS.iter().position(|t| t.0 == "Top").unwrap();
        let mid2 = TOWERS.iter().position(|t| t.0 == "Mid2").unwrap();
        low[top] = 550; // 掉过 80%、60% 两道线：还剩两层
        let p = plan(&f, Style::Lol, &plating(), &low).unwrap();
        assert_eq!(p.scale, 1.0);
        assert_eq!(p.map, map);
        assert!(p.strays.is_empty(), "{:?}", p.strays);
        let icons: Vec<_> = p.edits.iter().map(|e| (e.icon, e.team, e.slot)).collect();
        assert_eq!(icons, vec![(Icon::Plated(2, 4), 0, Some(top)), (Icon::Plated(4, 4), 1, Some(8 + mid2)), (Icon::Nexus, 0, None)]);
        let (done, failed) = unsafe { apply(&p, Style::Lol) };
        assert_eq!((done, failed.len()), (4, 0), "{failed:?}");
        // 再读一遍：名字换了，UV 是本包图上那一块，中心没动
        let g = scan(&Direct, t.list(), 8);
        assert_eq!(g.bg[0].name, LOL_BG);
        assert!(g.marks.iter().all(|m| m.ours && m.cmd.name == LOL_SHEET));
        for (before, after) in f.marks.iter().zip(&g.marks) {
            let (a, b) = (centre(before), centre(after));
            assert!((a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3, "{a:?} -> {b:?}");
        }
        // 借来的那条（红方中路内塔）换成了自己的一份，原来那份没动
        assert_eq!(&*t.names[2], ICONS);
        // 再改一遍还是一样（命令要是留到下一帧也认得）
        let p2 = plan(&g, Style::Lol, &plating(), &low).unwrap();
        assert_eq!(p2.edits.iter().map(|e| (e.icon, e.dest)).collect::<Vec<_>>(),
                   p.edits.iter().map(|e| (e.icon, e.dest)).collect::<Vec<_>>());
        assert!(p2.bg.is_none());
    }

    #[test]
    fn without_turret_plating_the_towers_have_no_plates_and_the_own_style_keeps_the_background() {
        let (t, _) = minimap();
        let f = scan(&Direct, t.list(), 8);
        let p = plan(&f, Style::Own, &Plating::default(), &[FULL; SLOTS]).unwrap();
        assert!(p.bg.is_none());
        assert!(p.edits.iter().all(|e| matches!(e.icon, Icon::Tower | Icon::Nexus)));
        assert!(p.edits.iter().all(|e| e.name == OWN_SHEET));
    }

    #[test]
    fn a_minimap_that_does_not_look_right_is_left_alone() {
        let (mut t, _) = minimap();
        t.picture(0, BG, false, [0.0, 0.0, 0.5, 1.0], [1500.0, 700.0, 320.0, 320.0]);
        let f = scan(&Direct, t.list(), 8);
        assert!(plan(&f, Style::Own, &plating(), &[FULL; SLOTS]).unwrap_err().contains("UV"));
        let (mut t, _) = minimap();
        t.picture(0, BG, false, [0.0, 0.0, 1.0, 1.0], [1500.0, 700.0, 320.0, 200.0]);
        let f = scan(&Direct, t.list(), 8);
        assert!(plan(&f, Style::Own, &plating(), &[FULL; SLOTS]).unwrap_err().contains("square"));
        let empty = Table::new(3);
        assert!(plan(&scan(&Direct, empty.list(), 3), Style::Own, &plating(), &[FULL; SLOTS]).is_err());
    }

    /// 效果图用（`LEAGUE_RIFT_PREVIEW=<json>` 时才跑）：一张小地图，16 座塔里红方中路外塔倒了，几座掉过镀层，照游戏的
    /// 样子排进命令表，走一遍 scan -> plan -> apply，把改完的命令（图名、UV、画在哪）写出来，效果图照它们画。
    #[test]
    fn dump_for_the_preview() {
        let Some(out) = std::env::var_os("LEAGUE_RIFT_PREVIEW") else { return };
        let map = [0.0, 0.0, 320.0, 320.0];
        let dead = TOWERS.iter().position(|t| t.0 == "Mid").map(|i| 8 + i);
        let mut low = [FULL; SLOTS];
        for (ty, team, v) in [("Top", 0, 500), ("Mid", 0, 700), ("Top", 1, 1000), ("Bottom", 1, 300), ("Top2", 0, 900)] {
            low[team * 8 + TOWERS.iter().position(|t| t.0 == ty).unwrap()] = v;
        }
        let mut lines = Vec::new();
        for (style, plating, tag) in [(Style::Lol, plating(), "lol"), (Style::Own, plating(), "own"), (Style::Lol, Plating::default(), "lol_no_plating")] {
            let mut t = Table::new(20);
            t.picture(0, BG, false, [0.0, 0.0, 1.0, 1.0], map);
            let mut k = 1;
            for team in 0..2 {
                for (i, (_, (x, y))) in TOWERS.iter().enumerate() {
                    if Some(team * 8 + i) == dead {
                        continue;
                    }
                    let (wx, wy) = if team == 0 { (*x, *y) } else { (*y, *x) };
                    let (cx, cy) = (wx as f32 / 3000.0, wy as f32 / 3000.0);
                    let u = [[0.2888889, 0.0, 0.07777778, 0.6923077], [0.37777779, 0.0, 0.07777778, 0.6923077]][team];
                    t.picture(k, ICONS, false, u, [cx - 7.0, cy - 9.0, 14.0, 18.0]);
                    k += 1;
                }
                let (nx, ny) = [(96_000.0f32, 864_000.0f32), (864_000.0, 96_000.0)][team];
                let u = [[0.65555555, 0.0, 0.1, 0.6923077], [0.76666665, 0.0, 0.1, 0.6923077]][team];
                t.picture(k, ICONS, false, u, [nx / 3000.0 - 9.0, ny / 3000.0 - 9.0, 18.0, 18.0]);
                k += 1;
            }
            let f = scan(&Direct, t.list(), k);
            let p = plan(&f, style, &plating, &low).unwrap();
            assert!(p.strays.is_empty(), "{:?}", p.strays);
            unsafe { apply(&p, style) };
            let g = scan(&Direct, t.list(), k);
            for c in g.bg.iter().chain(g.marks.iter().map(|m| &m.cmd)) {
                lines.push(format!("{{\"scene\":\"{tag}\",\"name\":\"{}\",\"uv\":{:?},\"dest\":{:?}}}",
                                   String::from_utf8_lossy(&c.name), c.uv, c.dest));
            }
        }
        std::fs::write(out, format!("[\n{}\n]\n", lines.join(",\n"))).unwrap();
    }

    #[test]
    fn a_scaled_minimap_scales_the_icons() {
        let (t, _) = minimap();
        let mut t = t;
        // 界面放大 1.5 倍：底图 480 见方，塔的图标 21 x 27
        let map = [1000.0, 500.0, 480.0, 480.0];
        t.picture(0, BG, false, [0.0, 0.0, 1.0, 1.0], map);
        let top = TOWERS.iter().find(|t| t.0 == "Top").unwrap().1;
        let (cx, cy) = (map[0] + top.0 as f32 / 2000.0, map[1] + top.1 as f32 / 2000.0);
        t.picture(1, ICONS, false, [0.2888889, 0.0, 0.07777778, 0.6923077], [cx - 10.5, cy - 13.5, 21.0, 27.0]);
        let f = scan(&Direct, t.list(), 2);
        let p = plan(&f, Style::Own, &plating(), &[FULL; SLOTS]).unwrap();
        assert_eq!(p.scale, 1.5);
        assert_eq!(p.edits[0].dest, [cx - 12.0, cy - 13.5, 24.0, 33.0]);
        assert_eq!(p.edits[0].slot, TOWERS.iter().position(|t| t.0 == "Top"));
    }
}
