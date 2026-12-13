//! HUD：比赛画面左上角（游戏顶栏下面、时间控制按钮右边）一块面板。0.6.6 起照游戏自己界面的样子画（深青黑的底、石板灰的边），
//! 用户 2026-12-13：「元素龙更新一下UI图标吧 现在左上角显示太诡异了 可以参考工坊热门元素龙的UI怎么显示的」，先画的扁平图标
//! 「这美术也太丑了吧」，小头像又「小龙最好是那种精致的图标 而不是这种直接显示小龙 参考英雄联盟对应的小龙的UI图标」：
//!
//! - 顶上一行：这一条（活着的）或下一条龙的徽记（还没刷出来是暗的那份）和名字；第二条小龙被拿下后「龙魂」和龙魂那种元素的
//!   徽记；纳什男爵活着时他的徽记和「已刷新」。
//! - 两队各一行：左边一道队伍颜色的竖条，四个龙槽（拿满四条就是龙魂），拿下的元素亚龙按拿的先后填进去；拿到龙魂时后面一个
//!   发光的龙槽和「炼狱龙魂」；远古龙之力 / 纳什男爵之手是徽记加倒计时。
//!
//! 两套图，都是一比一画（不缩放，不糊）：
//!
//! - 英雄联盟样子的图标（[`LOL_FILE`]）：记分板的元素菱形当龙槽（彩色的是拿下的，空槽是去掉纹样的灰菱形，龙魂的外面发光），
//!   小地图上的龙、男爵徽记放在顶上一行和倒计时前面。0.6.7 起仓库里、创意工坊上的这张是照这个排法重画的一套（原稿在
//!   assets/source/dragons_hud/，不是 Riot 的图）；tools/lol/dragons_lol_skin.py 取的 Riot 那份只在本机，不进仓库。
//! - 没有那张图时：战场上那几条龙自己的像素图缩成的小头像（`effects/league_dragons_hud#sheet.png`，tools/art/dragons_hud_icons.py
//!   缩的，位置表在 [`super::hud_atlas`]），放在 `ui/ingame/stack_bg` 那种格子里。
//!
//! 按界面高度挑最近的一种大小；图画不出来（`draw_sprite` 返回 false）就退一套（英雄联盟的 → 小头像 → 以前的元素色圆点和字），
//! 日志 `HUD icons` 一行写明。
//!
//! 内容来自 [`super::feed::record_at`]（屏幕时钟那一刻的状态记录）；没有大小龙的模式（死斗）这一局没有任何大小龙的事，不画。
//! 位置按游戏界面的节点算（`ingame.header` 的下沿、`ingame.time_control` 的右边，1920x1080 的界面坐标里是 (311, 56)），碰不到
//! 游戏的顶栏、比赛时间、左上角的时间控制、右边的击杀记录（`ingame.kills`，x 848 起），也碰不到彩蛋的公告（高度 16% 起）和
//! 玩家栏头像上彩蛋的计数、冠冕。

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::OnceLock;

use mod_api_stable::*;

use super::feed::Event;
use super::hud_atlas;
use super::notice::{em, Rect};
use super::rules::{Element, Record, DRAKES, SOUL_AT};
use super::screen::{colour, draw_text_in, BARON, BLUE, BOLD, FONT, RED, UI};
use super::words::{self, Lang};
use super::{counted, wlog};

/// 头像那张图在游戏里的名字：本包文件夹下的路径，不带扩展名（和 world.rs 的特效图一样）。
pub const HUD_TEX: &str = "asset/league_dragons/effects/league_dragons_hud#sheet";

/// 游戏界面的两种颜色（`ui/ingame/stack_bg`、`chart_bg`：深青黑的底、石板灰的边），0xRRGGBB00。
pub const INK: u32 = 0x06_14_1b_00;
pub const SLATE: u32 = 0x25_37_45_00;

/// 1080 高时一个头像最大多大（图集第二种大小，tools/art/dragons_hud_icons.py 的 BOX）。
pub const MINI: (f32, f32) = (30.0, 26.0);

/// 英雄联盟样子的小龙图标那张图（仓库里是重画的一套，0.6.7 起随包发）在游戏里的名字和文件名。
pub const LOL_TEX: &str = "asset/league_dragons/effects/league_dragons_hud_lol#sheet";
pub const LOL_FILE: &str = "league_dragons_hud_lol#sheet.png";
/// 那张图的排法，和 tools/lol/dragons_lol_skin.py 的 CELL / EMBLEM / DIAMOND / CELLS 一样（测试对着核）：每种大小
/// （[`hud_atlas::SCALES`]）一行，一行 [`LOL_CELLS`] 格，每格 `LOL_CELL` 见方，东西放在格子正中（都是偶数，正中是整像素）。
pub const LOL_CELL: [u16; 5] = [32, 42, 52, 64, 84];
/// 徽记、菱形多大（1080 高时 24、32）。
pub const LOL_EMBLEM: [u16; 5] = [18, 24, 30, 36, 48];
pub const LOL_DIAMOND: [u16; 5] = [24, 32, 40, 48, 64];
pub const LOL_CELLS: usize = 29;
pub const LOL_W: f32 = 29.0 * 84.0;
pub const LOL_H: f32 = (32 + 42 + 52 + 64 + 84) as f32;
/// 一行里的格子：徽记 0-7（[`hud_atlas::KEYS`] 的次序），暗的徽记 8-15，彩色菱形 16-21，空菱形 22，发光的菱形 23-28。
pub const LOL_DIM: usize = 8;
pub const LOL_DIAMOND_AT: usize = 16;
pub const LOL_EMPTY: usize = 22;
pub const LOL_SOUL_AT: usize = 23;

/// HUD 里的一块（一队那一行，队伍竖条后面）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    /// 一个龙槽：拿下的那条元素亚龙，空槽是 None。
    Slot(Option<Element>),
    /// 这一队拿到的龙魂。
    Soul(Element),
    /// 远古龙之力（`baron` false）/ 纳什男爵之手还剩几秒、几个人拿着。
    Timer { baron: bool, left: usize, n: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hud {
    /// 活着的那条龙的元素，没有活着的就是下一条的。
    pub element: Element,
    pub alive: bool,
    pub baron_alive: bool,
    /// 两队（0 蓝、1 红）各一行。
    pub rows: [Vec<Piece>; 2],
    /// 撞上创意工坊的大小龙 mod：本包什么都不做，HUD 只写一行请玩家关掉它。
    pub conflict: bool,
    /// 还没有哪一队拿到龙魂时，龙魂会是的元素（峡谷的元素）。
    pub soul_next: Option<Element>,
}

/// 一队拿下的元素亚龙，按拿的先后：这一局的顺序是第一条、第二条，之后都是峡谷的元素（`rec.order`），所以按元素在顺序里的
/// 位置排就是拿的先后；顺序里没有的元素（不该有）排在后面。
pub fn taken(rec: &Record, team: usize) -> Vec<Element> {
    let mut seen = [false; 6];
    let mut out = Vec::new();
    let order = rec.order.iter().filter_map(|&c| Element::from_code(c)).chain(DRAKES);
    for e in order {
        let Some(slot) = e.slot() else { continue };
        if std::mem::replace(&mut seen[slot], true) {
            continue;
        }
        out.extend(std::iter::repeat_n(e, rec.stacks[team][slot] as usize));
    }
    out
}

/// 屏幕时钟 `t` 时的 HUD（`rec`：写在 `t` 或之前的最后一份状态记录）。
pub fn hud(rec: &Record, t: usize) -> Hud {
    let mut rows = [Vec::new(), Vec::new()];
    for (team, row) in rows.iter_mut().enumerate() {
        let got = taken(rec, team);
        for i in 0..got.len().max(SOUL_AT as usize) {
            row.push(Piece::Slot(got.get(i).copied()));
        }
        if let Some(e) = rec.soul.filter(|s| s.0 == team).and_then(|s| Element::from_code(s.1)) {
            row.push(Piece::Soul(e));
        }
        for (hold, baron) in [(rec.elder, false), (rec.baron, true)] {
            if let Some(h) = hold.filter(|h| h.team == team && h.until > t && h.lanes != 0) {
                row.push(Piece::Timer { baron, left: (h.until - t).div_ceil(60), n: h.lanes.count_ones() });
            }
        }
    }
    Hud {
        element: Element::from_code(rec.cur).unwrap_or(Element::Infernal),
        alive: rec.serpen_alive,
        baron_alive: rec.epic_alive,
        rows,
        conflict: rec.conflict,
        soul_next: rec.soul_shown(),
    }
}

/// 屏幕时钟只到整秒：模拟结束前这么多 tick 起就算比赛结束了（[`over`]）。
pub const END_MARGIN: usize = 60;

/// 屏幕上这一场结束了没有：模拟结束在 `end`（[`super::feed::ended_at`]），屏幕时钟 `t` 到了它前一秒。倒回去看回放时
/// `t` 小了，又画（用户 2026-11-10：「这东西一局对战结束了 还显示啊」）。
pub fn over(end: Option<usize>, t: usize) -> bool {
    end.is_some_and(|e| t + END_MARGIN >= e)
}

/// 要不要画：这一局到 `t` 有过大小龙的事，或者状态记录里有东西（活着的小龙 / 纳什男爵、层数、龙魂、远古 / 男爵、冲突）。
/// 没有小龙的模式里状态记录也写着（开局一份），但什么都没有：不画。
pub fn visible(rec: &Record, events: &[Event], t: usize) -> bool {
    events.iter().any(|e| e.tick <= t)
        || rec.serpen_alive
        || rec.epic_alive
        || rec.conflict
        || rec.soul.is_some()
        || rec.elder.is_some()
        || rec.baron.is_some()
        || rec.stacks.iter().flatten().any(|&n| n > 0)
}

/// 字号、间距、图标和龙槽的大小（按界面高度，1080 时：倒计时 17、别的字 15，顶上一行 28；英雄联盟的图标是徽记 24、菱形龙槽
/// 32，一队一行 34，面板 114 高；小头像是格子 34x30，一队一行 32，面板 110 高——底边都在彩蛋的公告（y 172.8 起）上面）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// 画英雄联盟的图标（[`LOL_FILE`]），不是小头像
    pub lol: bool,
    pub s: f32,
    pub font: f32,
    pub small: f32,
    pub pad: f32,
    pub gap: f32,
    /// 顶上一行、一队一行多高
    pub top_h: f32,
    pub row_h: f32,
    /// 用图集里第几种大小的头像（[`hud_atlas::SCALES`]），那一种的头像最大多大
    pub size: usize,
    pub mini: (f32, f32),
    /// 龙槽多大、槽和槽隔多远
    pub slot: (f32, f32),
    pub slot_gap: f32,
}

/// 界面高 `h` 时的尺寸，图标用哪一套看本机有没有英雄联盟的那张图（[`lol_now`]）。
pub fn metrics(h: f32) -> Metrics {
    metrics_for(h, lol_now())
}

pub fn metrics_for(h: f32, lol: bool) -> Metrics {
    let s = h / 1080.0;
    // 不比界面大的那几种里最大的一种（图标一比一画，宁小勿大）；都比它大就用最小的
    let size = hud_atlas::SCALES.iter().rposition(|&k| k <= s + 0.01).unwrap_or(0);
    let k = hud_atlas::SCALES[size];
    let (mini, slot) = if lol {
        let (e, d) = (LOL_EMBLEM[size] as f32, LOL_DIAMOND[size] as f32);
        ((e, e), (d, d))
    } else {
        let mini = (MINI.0 * k, MINI.1 * k);
        (mini, (mini.0 + 4.0, mini.1 + 4.0))
    };
    Metrics {
        lol,
        s,
        font: (17.0 * s).max(12.0),
        small: (15.0 * s).max(11.0),
        pad: (7.0 * s).max(4.0),
        gap: (6.0 * s).max(4.0),
        top_h: (28.0 * s).max(mini.1 + 2.0),
        row_h: slot.1 + 2.0,
        size,
        mini,
        slot,
        slot_gap: (3.0 * s).max(2.0),
    }
}

/// 顶上一行和两队之间那道线占多高。
fn divider(m: &Metrics) -> f32 {
    4.0 * m.s
}

/// 一队那一行开头的队伍竖条（4 宽）连同它后面的空。
fn bar_w(m: &Metrics) -> f32 {
    12.0 * m.s
}

/// 一块多宽。
pub fn piece_w(p: &Piece, lang: Lang, m: &Metrics) -> f32 {
    match *p {
        Piece::Slot(_) => m.slot.0,
        Piece::Soul(e) => m.slot.0 + 6.0 * m.s + em(&words::soul(lang, e)) * m.small,
        Piece::Timer { left, .. } => m.slot.0 + 5.0 * m.s + em(&words::clock(left)) * m.font,
    }
}

/// 一块前面空多少：龙槽挨着，龙魂、计时前面空得多些。
fn lead(p: &Piece, first: bool, m: &Metrics) -> f32 {
    match p {
        _ if first => 0.0,
        Piece::Slot(_) => m.slot_gap,
        Piece::Soul(_) => 10.0 * m.s,
        Piece::Timer { .. } => 12.0 * m.s,
    }
}

/// 一行（连同队伍竖条）多宽。
pub fn row_w(row: &[Piece], lang: Lang, m: &Metrics) -> f32 {
    bar_w(m) + row.iter().enumerate().map(|(i, p)| lead(p, i == 0, m) + piece_w(p, lang, m)).sum::<f32>()
}

/// 顶上一行几段之间空多少。
fn sep(m: &Metrics) -> f32 {
    3.0 * m.gap
}

/// 字和挨着它的头像之间空多少。
fn nudge(m: &Metrics) -> f32 {
    4.0 * m.s
}

/// 顶上一行多宽：头像和这一条 / 下一条龙；「龙魂」和那种元素的头像；纳什男爵活着时他的头像和「已刷新」。面板比以前高，
/// 右边不能到击杀记录（x 848），整句的「ドラゴンソウル：ケミテック」「バロンナッシャー出現中」在日文里放不下，所以元素和男爵用头像。
pub fn top_w(h: &Hud, lang: Lang, m: &Metrics) -> f32 {
    let mut w = m.mini.0 + m.gap + em(&words::dragon_status(lang, h.element, h.alive)) * m.small;
    if h.soul_next.is_some() {
        w += sep(m) + em(words::soul_label(lang)) * m.small + nudge(m) + m.mini.0;
    }
    if h.baron_alive {
        w += sep(m) + m.mini.0 + nudge(m) + em(words::up_word(lang)) * m.small;
    }
    w
}

/// 框的大小：(宽, 高)。冲突时只有一行字。
pub fn size(h: &Hud, lang: Lang, m: &Metrics) -> (f32, f32) {
    if h.conflict {
        return (em(words::conflict_line(lang)) * m.small + 2.0 * m.pad, m.top_h + 2.0 * m.pad);
    }
    let content = h.rows.iter().map(|r| row_w(r, lang, m)).fold(top_w(h, lang, m), f32::max);
    (content + 2.0 * m.pad, 2.0 * m.pad + m.top_h + divider(m) + 2.0 * m.row_h)
}

/// 框放在哪：游戏顶栏（`header`）下沿往下 6、时间控制按钮（`time_ctrl`，看得见时）右边 10；找不到节点时用 1920x1080 布局里
/// 的位置（顶栏 50 高、时间控制到 x 301）。不出画面。
pub fn place(ui: (f32, f32), header: Option<Rect>, time_ctrl: Option<Rect>, (w, h): (f32, f32)) -> Rect {
    let s = ui.1 / 1080.0;
    let y = header.filter(|r| r.3 > 0.0).map_or(56.0 * s, |r| r.1 + r.3 + 6.0 * s);
    let x = time_ctrl.filter(|r| r.2 > 0.0).map_or(311.0 * s, |r| r.0 + r.2 + 10.0 * s);
    (x.min(ui.0 - w - 8.0 * s).max(8.0 * s), y, w, h)
}

/// 远古龙之力 / 纳什男爵之手的小圆点在一个英雄头像上的位置：(圆心 x, 圆心 y, 半径)。头像左边，远古在中间、纳什男爵在下面
/// （彩蛋的计数在头像右下、冠冕在上缘，都碰不到）。
pub fn holder_dot(icon: Rect, baron: bool) -> (f32, f32, f32) {
    let (x, y, w, h) = icon;
    (x + 0.20 * w, y + if baron { 0.82 } else { 0.47 } * h, 0.13 * w)
}

/// 远古龙之力的颜色（淡金）和纳什男爵之手的（紫）。
pub fn hold_colour(baron: bool) -> u32 {
    if baron {
        BARON
    } else {
        colour(Element::Elder)
    }
}

/// 一个头像在图集里是第几个（[`hud_atlas::KEYS`]）：元素按名字找，`None` 是纳什男爵。
pub fn icon_key(e: Option<Element>) -> usize {
    let name = e.map_or("baron", Element::key);
    hud_atlas::KEYS.iter().position(|k| *k == name).unwrap_or(0)
}

/// 这一个头像在图上的 uv 和画出来的大小。
pub fn icon_uv(size: usize, key: usize, dim: bool) -> ((f32, f32, f32, f32), (f32, f32)) {
    let (x, y, w, h) = hud_atlas::RECTS[size.min(hud_atlas::SCALES.len() - 1)][key][dim as usize];
    let (w, h) = (w as f32, h as f32);
    ((x as f32 / hud_atlas::W, y as f32 / hud_atlas::H, w / hud_atlas::W, h / hud_atlas::H), (w, h))
}

/// 头像那张图在不在本包文件夹里（effects/ 下，和特效图一起）。
fn sheet_on_disk() -> bool {
    static ON_DISK: OnceLock<bool> = OnceLock::new();
    *ON_DISK.get_or_init(|| super::settings::dll_dir().is_some_and(|d| d.join("effects").join(hud_atlas::FILE).is_file()))
}

/// 英雄联盟样子的那张图在不在本包的 effects/ 里（0.6.7 起随包发；本机可以换成 Riot 的那份）。
fn lol_on_disk() -> bool {
    static ON_DISK: OnceLock<bool> = OnceLock::new();
    *ON_DISK.get_or_init(|| super::settings::dll_dir().is_some_and(|d| d.join("effects").join(LOL_FILE).is_file()))
}

/// 英雄联盟的那张图画不出来过：这次开游戏剩下的时间都画小头像。
static LOL_FAILED: AtomicBool = AtomicBool::new(false);

/// 这一帧画英雄联盟的图标吗：图在、也没画不出来过。
pub fn lol_now() -> bool {
    lol_on_disk() && !LOL_FAILED.load(Ordering::Relaxed)
}

/// 图标画得出来没有：0 还没画过，1 小头像画出来了，2 画不出来（改画圆点），3 英雄联盟的图标画出来了。
static ICONS: AtomicU8 = AtomicU8::new(0);

fn icons_now(state: u8, m: &Metrics) {
    if ICONS.swap(state, Ordering::Relaxed) != state && counted("hud_icons").is_some() {
        wlog(match state {
            3 => format!("HUD icons: the League-style set from effects/{LOL_FILE} (size {} of {:?}, UI scale {:.2})",
                         m.size, hud_atlas::SCALES, m.s),
            1 => format!("HUD icons drawn from effects/{} (size {} of {:?}, UI scale {:.2}; effects/{LOL_FILE} on disk: {})",
                         hud_atlas::FILE, m.size, hud_atlas::SCALES, m.s, lol_on_disk()),
            _ => format!("HUD icons NOT drawn (effects/{} on disk: {}; draw_sprite said no) - the old element discs instead",
                         hud_atlas::FILE, sheet_on_disk()),
        });
    }
}

/// 英雄联盟那张图上第 `cell` 格（大小 `size`）的 uv 和边长。
pub fn lol_uv(size: usize, cell: usize) -> ((f32, f32, f32, f32), f32) {
    let size = size.min(LOL_CELL.len() - 1);
    let side = LOL_CELL[size] as f32;
    let y: f32 = LOL_CELL[..size].iter().map(|&c| c as f32).sum();
    let x = cell.min(LOL_CELLS - 1) as f32 * side;
    ((x / LOL_W, y / LOL_H, side / LOL_W, side / LOL_H), side)
}

/// 英雄联盟那张图上的一格，中心在 (cx, cy)。画不出来：记下来，返回 false（这一块改画小头像，以后都画小头像）。
fn lol_cell(ctx: &mut StableClient<'_>, cell: usize, (cx, cy): (f32, f32), m: &Metrics) -> bool {
    if !m.lol || LOL_FAILED.load(Ordering::Relaxed) {
        return false;
    }
    let (uv, side) = lol_uv(m.size, cell);
    // 左上角落在整像素上，一比一画不糊（pivot 0：x、y 就是左上角，world::sprite_top_left）
    let (x, y) = ((cx - side / 2.0).round(), (cy - side / 2.0).round());
    let drawn = ctx.draw_sprite(UI, LOL_TEX, &StableSpriteParams {
        x,
        y,
        z: 907,
        pivot_x: 0.0,
        pivot_y: 0.0,
        uv,
        sample_nearest: true,
        ..StableSpriteParams::default()
    });
    if drawn {
        icons_now(3, m);
    } else if !LOL_FAILED.swap(true, Ordering::Relaxed) && counted("hud_icons").is_some() {
        wlog(format!("HUD icons: effects/{LOL_FILE} is there but draw_sprite said no - the portraits from now on"));
    }
    drawn
}

/// 画 HUD（`at` 是 [`place`] 算好的框）。
pub fn draw(ctx: &mut StableClient<'_>, at: Rect, h: &Hud, lang: Lang, m: &Metrics) {
    let (x, y, w, bh) = at;
    // 面板：石板灰的边、深青黑的底（游戏界面的两种颜色）
    ctx.draw_rect(UI, x, y, w, bh, 900, 6.0 * m.s, SLATE | 0xf0);
    ctx.draw_rect(UI, x + 1.0, y + 1.0, w - 2.0, bh - 2.0, 901, 5.0 * m.s, INK | 0xe6);
    let left = x + m.pad;
    if h.conflict {
        draw_text_in(ctx, words::conflict_line(lang), FONT, (left, y + m.pad, w + 4.0 * m.small, m.top_h), 909, m.small,
                     0xff_d2_3c_ff, TextAlignXV1::Left);
        return;
    }
    // the dragon up (or next), the soul to come, Baron
    let y0 = y + m.pad;
    let cy = y0 + m.top_h / 2.0;
    icon(ctx, Some(h.element), !h.alive, (left + m.mini.0 / 2.0, cy), lang, m);
    let status = words::dragon_status(lang, h.element, h.alive);
    let sx = left + m.mini.0 + m.gap;
    let sw = em(&status) * m.small;
    let (font, tc) = if h.alive { (BOLD, 0xf4_ee_dc_ff) } else { (FONT, 0x9a_a6_ae_ff) };
    draw_text_in(ctx, &status, font, (sx, y0, sw + 2.0 * m.small, m.top_h), 909, m.small, tc, TextAlignXV1::Left);
    let mut bx = sx + sw + sep(m);
    if let Some(e) = h.soul_next {
        let label = words::soul_label(lang);
        let lw = em(label) * m.small;
        draw_text_in(ctx, label, BOLD, (bx, y0, lw + 2.0 * m.small, m.top_h), 909, m.small, colour(e) | 0xff, TextAlignXV1::Left);
        bx += lw + nudge(m);
        icon(ctx, Some(e), false, (bx + m.mini.0 / 2.0, cy), lang, m);
        bx += m.mini.0 + sep(m);
    }
    if h.baron_alive {
        icon(ctx, None, false, (bx + m.mini.0 / 2.0, cy), lang, m);
        bx += m.mini.0 + nudge(m);
        let up = words::up_word(lang);
        draw_text_in(ctx, up, FONT, (bx, y0, (em(up) + 2.0) * m.small, m.top_h), 909, m.small, BARON | 0xff, TextAlignXV1::Left);
    }
    // a line, then the two teams
    let ly = (y0 + m.top_h + divider(m) / 2.0 - 0.5).round();
    ctx.draw_rect(UI, left, ly, w - 2.0 * m.pad, 1.0, 902, 0.0, SLATE | 0xff);
    for (team, row) in h.rows.iter().enumerate() {
        let rcy = y0 + m.top_h + divider(m) + m.row_h * (team as f32 + 0.5);
        let bar_h = m.slot.1 - 4.0 * m.s;
        ctx.draw_rect(UI, left, rcy - bar_h / 2.0, 4.0 * m.s, bar_h, 902, 1.0, if team == 0 { BLUE } else { RED } | 0xff);
        let mut px = left + bar_w(m);
        for (i, p) in row.iter().enumerate() {
            px += lead(p, i == 0, m);
            piece(ctx, (px, rcy), p, lang, m);
            px += piece_w(p, lang, m);
        }
    }
}

/// 鼠标停在 HUD（`at`）上时：框下面一个说明框（[`words::tip_lines`]），太宽就把字缩小，不出画面。
pub fn draw_tip(ctx: &mut StableClient<'_>, at: Rect, rec: &Record, terrain: Option<Element>, lang: Lang, m: &Metrics,
                ui: (f32, f32)) {
    let lines = words::tip_lines(lang, rec, terrain);
    let widest = lines.iter().map(|l| em(&l.0)).fold(0.0f32, f32::max);
    let room = ui.0 - at.0 - 16.0 * m.s;
    let size = (m.small * 0.95).min(room / (widest + 1.0)).max(9.0);
    let row = size * 1.45;
    let (w, h) = (widest * size + 2.0 * m.pad + 4.0, row * lines.len() as f32 + 2.0 * m.pad);
    let (x, y) = (at.0, at.1 + at.3 + 6.0 * m.s);
    ctx.draw_rect(UI, x, y, w, h, 940, 6.0 * m.s, 0x0c_0e_16_f0);
    ctx.draw_rect(UI, x, y, w, 2.0 * m.s, 941, 0.0, 0xff_d8_8a_c0);
    for (i, (text, colour, bold)) in lines.iter().enumerate() {
        let ly = y + m.pad + row * i as f32;
        draw_text_in(ctx, text, if *bold { BOLD } else { FONT }, (x + m.pad, ly, w, row), 942, size, *colour, TextAlignXV1::Left);
    }
}

/// 一个格子（游戏 `ui/ingame/stack_bg` 那种）：石板灰的边、深青黑的底，左上角在 (x, y)。`ring` 给了颜色时边换成它、底垫
/// 一层淡的；`glow` 外面再发一圈光（龙魂）。
fn slot(ctx: &mut StableClient<'_>, (x, y): (f32, f32), ring: Option<u32>, glow: bool, m: &Metrics) {
    let (w, h) = m.slot;
    let r = 5.0 * m.s;
    if let (true, Some(c)) = (glow, ring) {
        let o = 3.0 * m.s;
        ctx.draw_rect(UI, x - o, y - o, w + 2.0 * o, h + 2.0 * o, 902, r + o, c | 0x48);
        ctx.draw_rect(UI, x - 1.0, y - 1.0, w + 2.0, h + 2.0, 903, r + 1.0, c | 0x90);
    }
    ctx.draw_rect(UI, x, y, w, h, 904, r, ring.map_or(SLATE | 0xff, |c| c | 0xff));
    let i = if glow { 2.0 } else { 1.0 };
    ctx.draw_rect(UI, x + i, y + i, w - 2.0 * i, h - 2.0 * i, 905, r - 1.0, INK | 0xff);
    if let Some(c) = ring {
        // 一眼看得出是哪种龙
        ctx.draw_rect(UI, x + i, y + i, w - 2.0 * i, h - 2.0 * i, 906, r - 1.0, c | 0x30);
    }
}

/// 一个图标，中心在 (cx, cy)：`e` 是元素亚龙 / 远古巨龙，`None` 是纳什男爵；`dim` 画暗的那份。英雄联盟的徽记，没有就是小头像，
/// 都画不出来就画以前的元素色圆点和字。
fn icon(ctx: &mut StableClient<'_>, e: Option<Element>, dim: bool, (cx, cy): (f32, f32), lang: Lang, m: &Metrics) {
    if lol_cell(ctx, icon_key(e) + if dim { LOL_DIM } else { 0 }, (cx, cy), m) {
        return;
    }
    if sheet_on_disk() && ICONS.load(Ordering::Relaxed) != 2 {
        let (uv, (w, h)) = icon_uv(m.size, icon_key(e), dim);
        // 左上角落在整像素上，一比一画不糊；引擎的 pivot 给 0 时 x、y 就是左上角（world::sprite_top_left）
        let (x, y) = ((cx - w / 2.0).round(), (cy - h / 2.0).round());
        let drawn = ctx.draw_sprite(UI, HUD_TEX, &StableSpriteParams {
            x,
            y,
            z: 907,
            pivot_x: 0.0,
            pivot_y: 0.0,
            uv,
            sample_nearest: true,
            ..StableSpriteParams::default()
        });
        icons_now(if drawn { 1 } else { 2 }, m);
        if drawn {
            return;
        }
    } else {
        icons_now(2, m);
    }
    // 以前的圆点：元素色，里面一个字（纳什男爵是紫的，写「男爵」的头一个字）
    let r = m.mini.1 * 0.4;
    let a = if dim { 0x90 } else { 0xff };
    let (c, g) = match e {
        Some(e) => (colour(e), words::glyph(lang, e).to_string()),
        None => (BARON, words::timer_label(lang, true).chars().next().map_or_else(String::new, String::from)),
    };
    ctx.draw_circle(UI, cx, cy, r + 1.0, 907, 0x08_0a_10_00 | a);
    ctx.draw_circle(UI, cx, cy, r, 908, c | a);
    let size = if em(&g) > 1.05 { r * 0.92 } else { r * 1.24 };
    draw_text_in(ctx, &g, BOLD, (cx - 2.0 * r, cy - r, 4.0 * r, 2.0 * r), 909, size, 0x14_16_20_00 | a, TextAlignXV1::Center);
}

/// 一块，左边在 `x`、竖直中心在 `cy`。英雄联盟的图标：龙槽是菱形（拿下的彩色、空的灰框、龙魂发光），倒计时前面是徽记；
/// 小头像：格子里放头像。
fn piece(ctx: &mut StableClient<'_>, (x, cy): (f32, f32), p: &Piece, lang: Lang, m: &Metrics) {
    let y = cy - m.slot.1 / 2.0;
    let mid = (x + m.slot.0 / 2.0, cy);
    // 一个元素亚龙在菱形那几格里排第几（KEYS 的头六个）
    let nth = |e: Element| icon_key(Some(e)).min(5);
    match *p {
        Piece::Slot(None) => {
            if !lol_cell(ctx, LOL_EMPTY, mid, m) {
                slot(ctx, (x, y), None, false, m);
            }
        }
        Piece::Slot(Some(e)) => {
            if !lol_cell(ctx, LOL_DIAMOND_AT + nth(e), mid, m) {
                slot(ctx, (x, y), Some(colour(e)), false, m);
                icon(ctx, Some(e), false, mid, lang, m);
            }
        }
        Piece::Soul(e) => {
            if !lol_cell(ctx, LOL_SOUL_AT + nth(e), mid, m) {
                slot(ctx, (x, y), Some(colour(e)), true, m);
                icon(ctx, Some(e), false, mid, lang, m);
            }
            let tx = x + m.slot.0 + 6.0 * m.s;
            let text = words::soul(lang, e);
            draw_text_in(ctx, &text, BOLD, (tx, y, (em(&text) + 2.0) * m.small, m.slot.1), 909, m.small, colour(e) | 0xff,
                         TextAlignXV1::Left);
        }
        Piece::Timer { baron, left, .. } => {
            let c = hold_colour(baron);
            if !m.lol || LOL_FAILED.load(Ordering::Relaxed) {
                slot(ctx, (x, y), Some(c), false, m);
            }
            icon(ctx, if baron { None } else { Some(Element::Elder) }, false, mid, lang, m);
            let tx = x + m.slot.0 + 5.0 * m.s;
            let text = words::clock(left);
            draw_text_in(ctx, &text, BOLD, (tx, y, (em(&text) + 2.0) * m.font, m.slot.1), 909, m.font, c | 0xff,
                         TextAlignXV1::Left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::feed::What;
    use super::super::notice::{eggs_lanes, overlap};
    use super::super::rules::HoldRec;

    fn rec() -> Record {
        Record { tick: 100, cur: 1, order: [1, 3, 4], ..Record::default() }
    }

    use Element::*;

    #[test]
    fn the_record_becomes_two_rows() {
        let mut r = rec();
        r.stacks[0] = [2, 0, 1, 0, 0, 0];
        r.stacks[1] = [0, 0, 0, 1, 0, 0];
        r.soul = Some((0, 1));
        r.serpen_alive = true;
        r.elder = Some(HoldRec { team: 1, lanes: 0b10110, until: 10_000 });
        r.baron = Some(HoldRec { team: 0, lanes: 0b1, until: 9_000 });
        let h = hud(&r, 8_941);
        assert_eq!((h.element, h.alive, h.baron_alive, h.conflict), (Infernal, true, false, false));
        assert_eq!(h.rows[0], vec![Piece::Slot(Some(Infernal)), Piece::Slot(Some(Infernal)), Piece::Slot(Some(Ocean)),
                                   Piece::Slot(None), Piece::Soul(Infernal), Piece::Timer { baron: true, left: 1, n: 1 }]);
        assert_eq!(h.rows[1], vec![Piece::Slot(Some(Cloud)), Piece::Slot(None), Piece::Slot(None), Piece::Slot(None),
                                   Piece::Timer { baron: false, left: 18, n: 3 }]);
        // time up, or all its holders dead: no timer; nothing at all: four empty slots
        let h = hud(&r, 10_000);
        assert!(!h.rows[1].iter().any(|p| matches!(p, Piece::Timer { .. })));
        r.elder = Some(HoldRec { team: 1, lanes: 0, until: 10_000 });
        r.stacks[1] = [0; 6];
        assert_eq!(hud(&r, 9_500).rows[1], vec![Piece::Slot(None); 4]);
    }

    /// 龙槽按拿的先后：这一局的顺序（第一条、第二条、峡谷的元素），顺序里没有的元素排在后面。
    #[test]
    fn the_slots_fill_in_the_order_the_drakes_were_taken() {
        let mut r = Record { order: [2, 5, 3], ..rec() };
        r.stacks[0] = [0, 1, 2, 0, 0, 0];
        r.stacks[1] = [0, 0, 1, 0, 1, 0];
        assert_eq!(taken(&r, 0), vec![Mountain, Ocean, Ocean]);
        assert_eq!(taken(&r, 1), vec![Hextech, Ocean]);
        r.stacks[1] = [0, 0, 1, 0, 1, 1];
        assert_eq!(taken(&r, 1), vec![Hextech, Ocean, Chemtech]);
        // the same element twice in the order (it should not be) counts once
        r.order = [3, 3, 2];
        assert_eq!(taken(&r, 0), vec![Ocean, Ocean, Mountain]);
        // more than four (a soul rule changed one day): every one shows
        r.stacks[0] = [3, 0, 2, 0, 0, 0];
        assert_eq!(hud(&r, 0).rows[0].len(), 5);
    }

    #[test]
    fn the_soul_shows_once_the_second_drake_is_taken() {
        let mut r = rec();
        r.serpen_alive = true;
        assert_eq!(hud(&r, 200).soul_next, None, "the first drake");
        r.stacks[0] = [1, 0, 0, 0, 0, 0];
        assert_eq!(hud(&r, 200).soul_next, None, "one taken, the second alive");
        r.stacks[1] = [0, 0, 1, 0, 0, 0];
        r.serpen_alive = false;
        assert_eq!(hud(&r, 200).soul_next, Element::from_code(4), "two taken: the rift's element");
        r.soul = Some((0, 4));
        assert_eq!(hud(&r, 200).soul_next, None, "claimed: the soul piece instead");
    }

    #[test]
    fn nothing_shows_once_the_match_is_over() {
        assert!(!over(None, 99_999), "not over yet");
        assert!(!over(Some(40_878), 40_000), "playing");
        assert!(over(Some(40_878), 40_818), "the clock's last second");
        assert!(over(Some(40_878), 40_919), "the result screen");
        assert!(!over(Some(40_878), 20_000), "wound back in the replay: drawn again");
    }

    #[test]
    fn nothing_shows_in_a_mode_without_dragons() {
        let r = rec();
        assert!(!visible(&r, &[], 5_000));
        let spawn = Event { m: 1, s: 1, tick: 7_200, what: What::DrakeSpawn { element: Ocean } };
        assert!(!visible(&r, std::slice::from_ref(&spawn), 7_199));
        assert!(visible(&r, std::slice::from_ref(&spawn), 7_200));
        assert!(visible(&Record { epic_alive: true, ..rec() }, &[], 5_000));
        assert!(visible(&Record { conflict: true, ..rec() }, &[], 5_000));
    }

    /// The biggest box (four drakes, a soul, both timers, in each language) keeps clear of the game's header, its match
    /// clock, the time controls, the kill log and the easter eggs' notices, in the 1920x1080 layout's own places.
    #[test]
    fn the_box_keeps_clear_of_the_game_and_the_eggs() {
        let ui = (1920.0, 1080.0);
        let header = (0.0, 0.0, 1920.0, 50.0);
        let time_ctrl = (19.0, 64.0, 282.0, 36.0);
        let game_time = (930.0, 44.0, 60.0, 28.0);
        let kills = (848.0, 141.0, 130.0, 900.0);
        let (eggs_banner, eggs_toast) = eggs_lanes(ui);
        let full = || {
            vec![Piece::Slot(Some(Chemtech)), Piece::Slot(Some(Mountain)), Piece::Slot(Some(Hextech)),
                 Piece::Slot(Some(Chemtech)), Piece::Soul(Chemtech), Piece::Timer { baron: false, left: 90, n: 5 },
                 Piece::Timer { baron: true, left: 120, n: 5 }]
        };
        let worst = Hud { element: Chemtech, alive: true, baron_alive: true, rows: [full(), full()], conflict: false,
                          soul_next: Some(Chemtech) };
        // both sets of icons: League's own (made on the player's machine) and the portraits
        for lol in [true, false] {
            let m = metrics_for(ui.1, lol);
            let want = if lol { (1, (24.0, 24.0), (32.0, 32.0), 34.0, 28.0) } else { (1, MINI, (34.0, 30.0), 32.0, 28.0) };
            assert_eq!((m.size, m.mini, m.slot, m.row_h, m.top_h), want);
            for lang in Lang::ALL {
                for h in [worst.clone(), Hud { alive: false, ..worst.clone() }, Hud { conflict: true, ..worst.clone() }] {
                    let at = place(ui, Some(header), Some(time_ctrl), size(&h, lang, &m));
                    for (what, r) in [("header", header), ("time controls", time_ctrl), ("match clock", game_time),
                                      ("kill log", kills), ("eggs' banner", eggs_banner), ("eggs' toast", eggs_toast)] {
                        assert!(!overlap(at, r), "lol {lol} {lang:?} conflict {}: {at:?} covers the {what} {r:?}", h.conflict);
                    }
                    assert!(at.0 >= 0.0 && at.0 + at.2 <= ui.0 && at.1 + at.3 <= ui.1);
                    // readable: the text is at least 12 px at 1080
                    assert!(m.small >= 12.0 && m.font >= 12.0);
                }
            }
            // smaller screens scale down and stay inside
            let small = (1280.0, 720.0);
            let m = metrics_for(small.1, lol);
            let at = place(small, None, None, size(&worst, Lang::En, &m));
            assert!(at.0 + at.2 <= small.0 && m.font >= 12.0);
        }
        // the layout's own place when the nodes aren't there
        let at = place(ui, None, None, (300.0, 80.0));
        assert_eq!((at.0, at.1), (311.0, 56.0));
        // off the player's machine (the tests, the Workshop) there is no League sheet: the portraits
        assert!(!metrics(ui.1).lol);
    }

    /// 每种界面高度挑的头像都放得进它的格子（一比一画，不出格），越大的界面挑的不会更小。
    #[test]
    fn every_icon_fits_its_slot() {
        let mut last = 0;
        for h in [540.0, 720.0, 900.0, 1080.0, 1200.0, 1440.0, 1600.0, 2160.0, 2880.0] {
            let m = metrics_for(h, false);
            assert!(m.size >= last, "{h}");
            last = m.size;
            for key in 0..hud_atlas::KEYS.len() {
                for dim in [false, true] {
                    let (_, (w, h_)) = icon_uv(m.size, key, dim);
                    assert!(w <= m.slot.0 - 2.0 && h_ <= m.slot.1 - 2.0, "{h}: {} {w}x{h_} in {:?}", hud_atlas::KEYS[key], m.slot);
                    assert!(w <= m.mini.0 + 0.5 && h_ <= m.mini.1 + 0.5 && h_ <= m.top_h);
                }
            }
        }
        assert_eq!(metrics(1080.0).size, 1);
        assert_eq!(metrics(2160.0).size, hud_atlas::SCALES.len() - 1);
    }

    /// 图集和它的位置表对得上：图在本包的 effects/ 里，大小是表上写的，每个头像都在图里；元素按名字找到自己的那一个。
    #[test]
    fn the_icon_sheet_is_where_the_mod_draws_it_from() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("effects");
        let png = std::fs::read(dir.join(hud_atlas::FILE)).expect("effects/league_dragons_hud#sheet.png");
        assert_eq!(png[..8], [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        let dim = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!((dim(16), dim(20)), (hud_atlas::W as u32, hud_atlas::H as u32), "run tools/art/dragons_hud_icons.py");
        assert_eq!(HUD_TEX, format!("asset/league_dragons/effects/{}", hud_atlas::FILE.trim_end_matches(".png")));
        for size in hud_atlas::RECTS {
            for pair in size {
                for (x, y, w, h) in pair {
                    assert!(w > 0 && h > 0 && (x + w) as f32 <= hud_atlas::W && (y + h) as f32 <= hud_atlas::H);
                }
            }
        }
        for e in [Infernal, Mountain, Ocean, Cloud, Hextech, Chemtech, Elder] {
            assert_eq!(hud_atlas::KEYS[icon_key(Some(e))], e.key());
        }
        assert_eq!(hud_atlas::KEYS[icon_key(None)], "baron");
        let (uv, (w, h)) = icon_uv(1, icon_key(Some(Ocean)), false);
        let r = hud_atlas::RECTS[1][icon_key(Some(Ocean))][0];
        assert!((uv.0 * hud_atlas::W - r.0 as f32).abs() < 1e-3 && (uv.1 * hud_atlas::H - r.1 as f32).abs() < 1e-3);
        assert_eq!((w, h), (r.2 as f32, r.3 as f32));
    }

    /// 英雄联盟那张图的排法和 tools/lol/dragons_lol_skin.py 写的一样（仓库里重画的那套也照这个排，这里核两边的表）；每种大小的徽记、
    /// 菱形放得进格子、放得进它那一行，格子都在图里。
    #[test]
    fn the_league_sheet_is_laid_out_as_the_tool_writes_it() {
        let tool = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/lol/dragons_lol_skin.py");
        let src = std::fs::read_to_string(&tool).expect("tools/lol/dragons_lol_skin.py");
        let after = |key: &str| -> &str {
            let at = src.find(key).unwrap_or_else(|| panic!("{key:?} in the tool")) + key.len();
            &src[at..]
        };
        let list = |name: &str| -> Vec<u16> {
            let rest = after(&format!("\n{name} = ["));
            rest[..rest.find(']').unwrap()].split(',').map(|v| v.trim().parse().unwrap()).collect()
        };
        assert_eq!(list("CELL"), LOL_CELL);
        assert_eq!(list("EMBLEM"), LOL_EMBLEM);
        assert_eq!(list("DIAMOND"), LOL_DIAMOND);
        let cells = after("\nCELLS = ");
        assert_eq!(cells[..cells.find(|c: char| !c.is_ascii_digit()).unwrap()].parse::<usize>().unwrap(), LOL_CELLS);
        let file = after("\nFILE = \"");
        assert_eq!(&file[..file.find('"').unwrap()], LOL_FILE);
        assert_eq!(LOL_TEX, format!("asset/league_dragons/effects/{}", LOL_FILE.trim_end_matches(".png")));
        assert_eq!(LOL_W, LOL_CELLS as f32 * *LOL_CELL.last().unwrap() as f32);
        assert_eq!(LOL_H, LOL_CELL.iter().map(|&c| c as f32).sum::<f32>());
        assert_eq!(LOL_CELL.len(), hud_atlas::SCALES.len());
        assert_eq!((LOL_DIM, LOL_DIAMOND_AT, LOL_EMPTY, LOL_SOUL_AT + 6), (8, 16, 22, LOL_CELLS));
        for size in 0..LOL_CELL.len() {
            // even sizes: an icon sits on whole pixels in the middle of its cell
            for v in [LOL_CELL[size], LOL_EMBLEM[size], LOL_DIAMOND[size]] {
                assert_eq!(v % 2, 0);
            }
            assert!(LOL_EMBLEM[size] < LOL_CELL[size] && LOL_DIAMOND[size] < LOL_CELL[size]);
            for cell in [0, LOL_CELLS - 1] {
                let (uv, side) = lol_uv(size, cell);
                assert!(uv.0 >= 0.0 && uv.1 >= 0.0);
                assert!((uv.0 + uv.2) * LOL_W <= LOL_W + 1e-3 && (uv.1 + uv.3) * LOL_H <= LOL_H + 1e-3);
                assert_eq!(side, LOL_CELL[size] as f32);
            }
        }
        // 1080: the second row; the ocean diamond is cell 16 + 2
        let (uv, side) = lol_uv(1, LOL_DIAMOND_AT + icon_key(Some(Ocean)));
        assert_eq!(((uv.0 * LOL_W).round(), (uv.1 * LOL_H).round(), side), (18.0 * 42.0, 32.0, 42.0));
        for h in [540.0, 720.0, 900.0, 1080.0, 1440.0, 2160.0, 2880.0] {
            let m = metrics_for(h, true);
            assert!(m.mini.1 <= m.top_h && m.slot.1 + 2.0 <= m.row_h + 0.01, "{h}: {m:?}");
            assert_eq!((m.mini.0, m.slot.0), (LOL_EMBLEM[m.size] as f32, LOL_DIAMOND[m.size] as f32));
        }
    }

    /// The holders' dots sit on the left of the champion icon, clear of the easter eggs' count badge and ice crown.
    #[test]
    fn the_holder_dots_keep_clear_of_the_eggs_badges() {
        let icon = (372.0, 200.0, 40.0, 40.0);
        let (x, y, w, h) = icon;
        // league_eggs notice.rs: the count badge and the crown's parts
        let (bw, bh) = (w * 0.62, h * 0.52);
        let badge = (x + w - bw * 0.85, y + h - bh * 0.8, bw, bh);
        let u = w / 10.0;
        let crown = (x + w / 2.0 - 3.5 * u, y - 2.0 * u, 7.0 * u, 4.6 * u);
        let mut boxes = Vec::new();
        for baron in [false, true] {
            let (cx, cy, r) = holder_dot(icon, baron);
            let b = (cx - r - 1.0, cy - r - 1.0, 2.0 * r + 2.0, 2.0 * r + 2.0);
            assert!(b.0 >= x && b.0 + b.2 <= x + w && b.1 >= y && b.1 + b.3 <= y + h, "{baron}: inside the icon");
            assert!(!overlap(b, badge) && !overlap(b, crown), "{baron}");
            boxes.push(b);
        }
        assert!(!overlap(boxes[0], boxes[1]));
    }

    /// 0.6.7 起随包发的那张（照英雄联盟的样子重画的一套，原稿 assets/source/dragons_hud/；用户 2026-12-13：「gemini做了一套
    /// 用这个吧」）在 effects/ 里，大小是 LOL_* 表上的。
    #[test]
    fn the_redrawn_league_sheet_ships_in_effects() {
        let png = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("effects").join(LOL_FILE))
            .expect("effects/league_dragons_hud_lol#sheet.png");
        assert_eq!(png[..8], [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        let dim = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!((dim(16) as f32, dim(20) as f32), (LOL_W, LOL_H));
    }
}
