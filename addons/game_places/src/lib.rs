//! 运行时在游戏 EXE 里找地址（用户 2026-10-20：「变身的api 官方没提供的api 想个方法做个动态寻地址的 后面游戏更新了我们
//! 维护压力小一点」「包括ppu」）。
//!
//! league.dll（PPU 高清帧：取动画表 / 贴图、战场画身体、界面的调用点）和 15 个整身变身附加包（显示更新的槽）以前都按
//! 写死的 rva 找游戏里的函数，游戏一更新全部失效，要人用 tools/re/find_build.py 重找、改 16 处。现在：
//!
//! - 特征码（`sigs.rs`，由 tools/re/make_sigs.py 从 hd_engine/src/build.rs 列的版本离线生成：跳转 / 调用的目标和
//!   rip 相对位移由 capstone 判定后挖空）在加载时按字节搜 `.text`；调用点靠扫 `E8 rel32`；函数边界用 EXE 自己的
//!   `.pdata`；界面画英雄的五处按「四次取尺寸的间距」打分（同 find_build.py 第 5 步）。不需要反汇编器。
//! - [`resolve`]：找全 league.dll 要的每个地址（[`Places`]），找不到或不唯一就报错（league.dll 照旧退回 1x 帧）。
//!   列出的版本的特征码找不到时按形状兜底（0.6.5 → 0.7.0 实测：旧特征码 + 兜底在 0.7.0 上找全，与 build.rs 一致）：取表函数按
//!   「开头 + 拼键调用 + 哈希调用」，身体绘制的四次取尺寸按间距不管寄存器，缩放读取认 r12 的 SIB 写法，缩放 / 恢复命令的标签从
//!   实体渲染的代码里读，按名字出命令的函数按调用者和长度检查认。
//! - 界面画英雄的五处（0.7.2 起）：取尺寸认「它取图之后的头四次间接调用」（0.7.2 图鉴和选人位把取图挪到选帧之后，
//!   从取表调用往后数会数到别的调用）；五处认不全时只是没有界面小图集、界面英雄按普通界面大小画，战场的地址照样用
//!   （0.9.30 在 0.7.2 上因为认不出图鉴整个放弃，英雄全画成 1x）。图鉴和选人位交名字的地方：0.7.1 以前调图片节点的
//!   设置函数；0.7.2 把它内联了，这两处自己把名字复制进节点（[`Places::ui_inline`]：取贴图后不调任何认得的函数，而且
//!   名字是它自己拼的——取动画表之前同一个函数调了两次），由 hd_engine 就地改名；自己拼贴图命令再设 UV 的写法（cmd_uv）
//!   也认。两样都不是的那一处不用小图集（它的 `ui_sheet_ret` 记 0），别的几处照用。
//! - [`display`]：显示更新函数和它的槽，所有挂这个槽的 DLL 共用；第一个找到的写进进程环境变量
//!   `LEAGUE_DISPLAY_PLACES`（在任何钩子改槽之前），后来的直接读——槽被改过以后就搜不到原指针了。
//!
//! 结构体里的偏移（显示世界的实体表、实体值里的名字 / 动画名 / buff 表 / 缩放等）：0.6.3 到 0.7.4 一个都没变，0.8.0_beta1
//! 整体挪了（2026-12-02），0.8.0 正式版只把实体表又往后挪了 0x18（2026-12-09）。现在都在 [`hook`] 里（`Off`：实体值的每个
//! 字段两个偏移；`TableOff`：表的三个字段跟着显示函数里读出来的元素数位置走），用哪套看显示函数的机器码（[`hook::display_of`]：
//! 表的元素数在哪、每格多大），认不得的布局不挂钩子；这里找实体渲染时读缩放的偏移也按它（0.7 是 +0x1b4，0.8.0 是 +0x274）。
//! 文件版 [`Image::from_file`] 给测试和离线检查用：`cargo test -p hd_engine` 拿游戏目录里的 EXE 跑一遍 [`resolve`]，
//! 必须和 build.rs 列的地址完全一致。

use std::collections::{HashMap, HashSet};

pub mod clock;
pub mod hook;
pub mod life;
pub mod pickup;
pub mod sigs;
pub mod skill_scale;
pub mod terrain;

/// 一段特征码：`mask` 为 0 的字节不比。
#[derive(Clone, Copy, Debug)]
pub struct Pattern {
    pub bytes: &'static [u8],
    pub mask: &'static [u8],
}

impl Pattern {
    fn at(&self, code: &[u8], i: usize) -> bool {
        i.checked_add(self.bytes.len()).is_some_and(|e| e <= code.len())
            && self.bytes.iter().zip(self.mask).enumerate().all(|(k, (b, m))| *m == 0 || code[i + k] == *b)
    }
}

/// 一个 PE 映像里要用的部分：`.text`、`.rdata`、`.pdata` 的函数表。
pub struct Image<'a> {
    /// 映像基址（文件里的 ImageBase，或进程里的模块地址）：`.rdata` 里的指针 = base + rva
    pub base: u64,
    pub text_rva: usize,
    pub text: &'a [u8],
    pub rdata_rva: usize,
    pub rdata: &'a [u8],
    /// (起点 rva, 终点 rva)，按起点排好
    pub funcs: Vec<(usize, usize)>,
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}

/// PE 头：(映像基址, [(名字, rva, 映像里的大小, 文件偏移, 文件里的大小)], .pdata 的 (rva, 大小))
#[allow(clippy::type_complexity)]
fn headers(h: &[u8]) -> Option<(u64, Vec<([u8; 8], usize, usize, usize, usize)>, (usize, usize))> {
    let pe = u32_at(h, 0x3c)? as usize;
    if h.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let coff = pe + 4;
    let n = u16_at(h, coff + 2)? as usize;
    let opt_size = u16_at(h, coff + 16)? as usize;
    let opt = coff + 20;
    if u16_at(h, opt)? != 0x20b {
        return None; // PE32+ only
    }
    let base = u64_at(h, opt + 24)?;
    let dirs = opt + 112;
    let pdata = (u32_at(h, dirs + 3 * 8)? as usize, u32_at(h, dirs + 3 * 8 + 4)? as usize);
    let mut secs = Vec::new();
    for k in 0..n {
        let s = opt + opt_size + 40 * k;
        let name: [u8; 8] = h.get(s..s + 8)?.try_into().ok()?;
        secs.push((name, u32_at(h, s + 12)? as usize, u32_at(h, s + 8)? as usize, u32_at(h, s + 20)? as usize,
                   u32_at(h, s + 16)? as usize));
    }
    Some((base, secs, pdata))
}

fn named(n: &[u8; 8], want: &str) -> bool {
    n.split(|c| *c == 0).next() == Some(want.as_bytes())
}

fn funcs_of(raw: &[u8]) -> Vec<(usize, usize)> {
    let mut f: Vec<(usize, usize)> = raw
        .chunks_exact(12)
        .map(|c| (u32::from_le_bytes(c[0..4].try_into().unwrap()) as usize, u32::from_le_bytes(c[4..8].try_into().unwrap()) as usize))
        .filter(|f| f.0 != 0 && f.1 > f.0)
        .collect();
    f.sort_unstable();
    f
}

impl<'a> Image<'a> {
    /// 磁盘上的 EXE（测试、离线检查）。
    pub fn from_file(data: &'a [u8]) -> Result<Image<'a>, String> {
        let (base, secs, pdata) = headers(data).ok_or("not a PE32+ file")?;
        let sec = |name: &str| secs.iter().find(|s| named(&s.0, name)).ok_or(format!("no {name}"));
        let file = |s: &([u8; 8], usize, usize, usize, usize)| -> Result<&'a [u8], String> {
            data.get(s.3..s.3 + s.2.min(s.4)).ok_or_else(|| "section past the file".to_string())
        };
        let (t, r) = (sec(".text")?, sec(".rdata")?);
        let p = secs.iter().find(|s| s.1 <= pdata.0 && pdata.0 < s.1 + s.2).ok_or("no .pdata")?;
        let praw = data.get(p.3 + pdata.0 - p.1..p.3 + pdata.0 - p.1 + pdata.1).ok_or(".pdata past the file")?;
        Ok(Image { base, text_rva: t.1, text: file(t)?, rdata_rva: r.1, rdata: file(r)?, funcs: funcs_of(praw) })
    }

    /// 本进程的主模块（游戏 EXE），直接读映射好的内存。
    ///
    /// # Safety
    /// `module` must be the base of a PE32+ image mapped in this process (GetModuleHandleW(null)).
    pub unsafe fn from_module(module: usize) -> Result<Image<'static>, String> {
        let head = std::slice::from_raw_parts(module as *const u8, 0x1000);
        let (_, secs, pdata) = headers(head).ok_or("the module's headers are not PE32+")?;
        let sec = |name: &str| secs.iter().find(|s| named(&s.0, name)).ok_or(format!("no {name}"));
        let (t, r) = (sec(".text")?, sec(".rdata")?);
        let mem = |rva: usize, len: usize| std::slice::from_raw_parts((module + rva) as *const u8, len);
        Ok(Image {
            base: module as u64,
            text_rva: t.1,
            text: mem(t.1, t.2),
            rdata_rva: r.1,
            rdata: mem(r.1, r.2),
            funcs: funcs_of(mem(pdata.0, pdata.1)),
        })
    }

    /// [`Image::from_module`] without the .pdata function table (enough for [`display`]).
    ///
    /// # Safety
    /// As [`Image::from_module`].
    pub unsafe fn from_module_light(module: usize) -> Result<Image<'static>, String> {
        let head = std::slice::from_raw_parts(module as *const u8, 0x1000);
        let (_, secs, _) = headers(head).ok_or("the module's headers are not PE32+")?;
        let sec = |name: &str| secs.iter().find(|s| named(&s.0, name)).ok_or(format!("no {name}"));
        let (t, r) = (sec(".text")?, sec(".rdata")?);
        let mem = |rva: usize, len: usize| std::slice::from_raw_parts((module + rva) as *const u8, len);
        Ok(Image { base: module as u64, text_rva: t.1, text: mem(t.1, t.2), rdata_rva: r.1, rdata: mem(r.1, r.2),
                   funcs: Vec::new() })
    }

    /// `len` bytes at `rva` in .text or .rdata.
    pub fn read(&self, rva: usize, len: usize) -> Option<&'a [u8]> {
        for (start, s) in [(self.text_rva, self.text), (self.rdata_rva, self.rdata)] {
            if rva >= start && rva + len <= start + s.len() {
                return Some(&s[rva - start..rva - start + len]);
            }
        }
        None
    }

    /// Every rva in .text where `p` matches.
    pub fn find(&self, p: &Pattern) -> Vec<usize> {
        // the first unmasked byte as the anchor
        let Some(k) = p.mask.iter().position(|m| *m != 0) else { return Vec::new() };
        let first = p.bytes[k];
        let t = self.text;
        let mut out = Vec::new();
        let mut i = k;
        while i < t.len() {
            match t[i..].iter().position(|b| *b == first) {
                None => break,
                Some(off) => {
                    let at = i + off - k;
                    if i + off >= k && p.at(t, at) {
                        out.push(self.text_rva + at);
                    }
                    i += off + 1;
                }
            }
        }
        out
    }

    /// The target of the `call rel32` at `rva`, if one is there.
    pub fn call_target(&self, rva: usize) -> Option<usize> {
        let b = self.read(rva, 5)?;
        (b[0] == 0xe8).then(|| (rva as i64 + 5 + i32::from_le_bytes(b[1..5].try_into().unwrap()) as i64) as usize)
    }

    /// Every `call rel32` in .text to one of `targets`, in one pass: target -> call sites.
    pub fn calls_to(&self, targets: &HashSet<usize>) -> HashMap<usize, Vec<usize>> {
        let t = self.text;
        let mut out: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut i = 0;
        while let Some(off) = t[i..].iter().position(|b| *b == 0xe8) {
            let at = i + off;
            if at + 5 <= t.len() {
                let rel = i32::from_le_bytes(t[at + 1..at + 5].try_into().unwrap()) as i64;
                let tgt = (self.text_rva as i64 + at as i64 + 5 + rel) as usize;
                if targets.contains(&tgt) {
                    out.entry(tgt).or_default().push(self.text_rva + at);
                }
            }
            i = at + 1;
        }
        out
    }

    /// The function (from .pdata) holding `rva`.
    pub fn func_of(&self, rva: usize) -> Option<(usize, usize)> {
        let i = self.funcs.partition_point(|f| f.0 <= rva);
        (i > 0 && self.funcs[i - 1].0 <= rva && rva < self.funcs[i - 1].1).then(|| self.funcs[i - 1])
    }

    /// The `call rel32` targets inside [from, to).
    fn calls_in(&self, from: usize, to: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut a = from;
        while a + 5 <= to {
            if let Some(t) = self.call_target(a) {
                if self.func_of(t).is_some_and(|f| f.0 == t) {
                    out.push(t);
                }
            }
            a += 1;
        }
        out
    }

    /// The aligned qwords in .rdata equal to base + `rva`.
    pub fn pointers_to(&self, rva: usize) -> Vec<usize> {
        let want = (self.base + rva as u64).to_le_bytes();
        self.rdata
            .chunks_exact(8)
            .enumerate()
            .filter(|(_, c)| *c == want)
            .map(|(k, _)| self.rdata_rva + 8 * k)
            .collect()
    }
}

fn one<T: Copy + std::fmt::LowerHex>(what: &str, v: &[T]) -> Result<T, String> {
    match v {
        [x] => Ok(*x),
        [] => Err(format!("{what}: not found")),
        _ => Err(format!("{what}: {} candidates ({:#x}, {:#x}, ...)", v.len(), v[0], v[1])),
    }
}

/// league.dll 要的地址（rva），对应 hd_engine/src/build.rs 的 `Build`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    pub anim: usize,
    pub sheet: usize,
    pub hash: usize,
    pub display_fn: usize,
    pub display_slot: usize,
    pub battle_anim_ret: Vec<usize>,
    pub battle_size_ret: Vec<usize>,
    pub ui_anim_ret: Vec<usize>,
    pub ui_size_ret: Vec<usize>,
    pub ui_sized_anim_ret: Vec<usize>,
    pub ui_sized_size_ret: Vec<usize>,
    /// the UI drawers' own sheet lookups (league.dll's UI sheets: optional - empty when not found; 0 for a drawer whose
    /// hand-over of the name is not known: that one keeps the battle sheets)
    pub ui_sheet_ret: Vec<usize>,
    /// the functions they hand the sheet's name to (0: not found): the draw command made from a name, the image node's
    /// setter (to 0.7.1), the UV setter of the sprite command the encyclopedia and the pick slot build (0.7.2)
    pub cmd_by_name: usize,
    pub node_image: usize,
    pub cmd_uv: usize,
    /// the encyclopedia / pick slot (0, 1) when they hand the name on themselves: no sink called after the sheet lookup,
    /// the name copied into the image node by the drawer (0.7.2: the node's setter inlined) - hd_engine renames it where
    /// it stands
    pub ui_inline: Vec<usize>,
    pub body_draw: usize,
    pub cmd_grow: usize,
    /// the view node draw (league.dll's dense effects: optional - 0 when not found)
    pub effect_draw: usize,
    /// the Animated and ThreePhase projectile pictures' renders (league.dll's dense projectile pictures: optional - 0
    /// when not found, and those effect sheets stay at 1x)
    pub proj_render: usize,
    pub proj_render3: usize,
    /// the tags of the scale / restore commands the entity render wraps the body draw's commands in
    pub cmd_scale: u64,
    pub cmd_restore: u64,
    /// how each UI drawer was told apart (for the log)
    pub notes: Vec<String>,
}

/// A UI drawer candidate: (spacing score, its call of the anim lookup, its four size asks).
type Scored = (usize, usize, [usize; 4]);

/// An indirect call (`call reg`, `call r8-r15`, `call [reg+disp8]`) starting at `i`: its length.
fn indirect_call(code: &[u8], i: usize) -> Option<usize> {
    let b = |k: usize| code.get(i + k).copied();
    match (b(0)?, b(1)?, b(2)) {
        (0xff, m, _) if (0xd0..=0xd7).contains(&m) => Some(2),
        (0xff, m, Some(_)) if (0x50..=0x57).contains(&m) && m != 0x54 => Some(3),
        (0x41, 0xff, Some(m)) if (0xd0..=0xd7).contains(&m) => Some(3),
        (0x41, 0xff, Some(m)) if (0x50..=0x57).contains(&m) && m != 0x54 => Some(4),
        _ => None,
    }
}

/// A caller of the anim lookup at `c` -> (its first call of the sheet lookup after it in the same function, the first four
/// indirect calls after that and their lengths: a UI drawer's size asks), else None. A drawer looks the hero's sheet up
/// after its anim lookup and asks the sheet's size right after (UV = frame / size); 0.7.2 moved the encyclopedia's and
/// the pick slot's sheet lookup after their frame choice (tools/re/find_build.py drawer_window, the same rule).
fn drawer_window(img: &Image, c: usize, sheet: usize) -> Option<(usize, [usize; 4], [usize; 4])> {
    let end = img.func_of(c).map_or(c + 0x800, |f| f.1.min(c + 0x800));
    let s = (c + 5..end).find(|a| img.call_target(*a) == Some(sheet))?;
    let code = img.read(s + 5, 0x400)?;
    let (mut asks, mut lens, mut n, mut i) = ([0; 4], [0; 4], 0, 0);
    while i < code.len() && n < 4 {
        match indirect_call(code, i) {
            Some(len) => {
                (asks[n], lens[n]) = (s + 5 + i, len);
                n += 1;
                i += len;
            }
            None => i += 1,
        }
    }
    (n == 4).then_some((s, asks, lens))
}

/// The first direct call within 0x40 bytes after each `movabs r64, 0x80000000000000xx` (a draw command's tag) in
/// [from, to): the function a drawer hands the draw command it just built to (0.7.2's UV setter; find_build.py
/// tagged_calls).
fn tagged_calls(img: &Image, from: usize, to: usize) -> HashSet<usize> {
    let mut out = HashSet::new();
    let Some(w) = img.read(from, to.saturating_sub(from)) else { return out };
    for i in 0..w.len().saturating_sub(9) {
        if (w[i] == 0x48 || w[i] == 0x49) && (0xb8..=0xbf).contains(&w[i + 1]) && w[i + 3..i + 10] == [0, 0, 0, 0, 0, 0, 0x80] {
            let call = (i + 10..(i + 0x40).min(w.len().saturating_sub(4)))
                .find_map(|j| img.call_target(from + j).filter(|t| img.func_of(*t).is_some_and(|f| f.0 == *t)));
            out.extend(call);
        }
    }
    out
}

/// `movss xmm, [reg+scale]` (mod 10) at the start of `w`, with or without a REX prefix (0.6.4 read +0x1b4 through rdi,
/// 0.6.5 through r13: `f3 41 0f 10 8d b4 01 00 00`), or through r12 (0.7.0: `f3 41 0f 10 8c 24 b4 01 00 00` - the SIB
/// form r12 needs; without REX.B the same bytes read [rsp+0x1b4], a local). 0.8.0 reads +0x274 through r15.
fn reads_scale(w: &[u8], scale: usize) -> bool {
    let rex = w.get(1).copied().filter(|r| (0x40..=0x4f).contains(r));
    let k = if rex.is_some() { 2 } else { 1 };
    if w.first() != Some(&0xf3) || w.get(k..k + 3).is_none_or(|x| x[0] != 0x0f || x[1] != 0x10 || !(0x80..0xc0).contains(&x[2]))
    {
        return false;
    }
    let want = (scale as u32).to_le_bytes();
    let disp = |at: usize| w.get(at..at + 4) == Some(&want[..]);
    let rex_b = rex.is_some_and(|r| r & 1 == 1);
    match w[k + 2] & 7 {
        5 if !rex_b => false, // [rbp+0x1b4]: a local of the frame
        4 => rex_b && w.get(k + 3) == Some(&0x24) && disp(k + 4),
        _ => disp(k + 3),
    }
}

/// How far each of the body draw's size asks may sit from where the listed spacing puts it (0.8.0_beta1: one byte).
pub const NEAR: usize = 3;

/// In function `f`: every run of four size asks (`call r64`) each within [`NEAR`] bytes of the listed spacing
/// ([`sigs::BODY_ASKS`] offsets) - one candidate per place each ask is the only call there. The `ff d0..d7` inside a
/// `41 ff d0..d7` is not a call of its own.
fn near_spacing(img: &Image, f: (usize, usize)) -> Vec<Vec<usize>> {
    let Some(code) = img.read(f.0, f.1 - f.0) else { return Vec::new() };
    let call_at = |i: usize| code.get(i..).is_some_and(calls_reg) && !(i > 0 && code[i - 1] == 0x41 && calls_reg(&code[i - 1..]));
    let offs: Vec<usize> = sigs::BODY_ASKS.iter().map(|(d, _)| *d).collect();
    let mut out = Vec::new();
    for p in 0..code.len() {
        if !call_at(p) {
            continue;
        }
        let mut at = vec![p];
        for o in &offs[1..] {
            let near: Vec<usize> = (p + o - NEAR.min(p + o)..=p + o + NEAR).filter(|q| *q > *at.last().unwrap() && call_at(*q)).collect();
            if near.len() != 1 {
                break;
            }
            at.push(near[0]);
        }
        if at.len() == offs.len() {
            out.push(at.into_iter().map(|a| f.0 + a).collect());
        }
    }
    out
}

/// `call r64` at the start of `w` (ff d0..d7 but d4, 41 ff d0..d7): the size asks through registers holding a vtable's
/// entries.
fn calls_reg(w: &[u8]) -> bool {
    matches!(w, [0xff, 0xd0..=0xd3 | 0xd5..=0xd7, ..] | [0x41, 0xff, 0xd0..=0xd7, ..])
}

/// The first two `movabs r64, 0x80000000000000xx` (a draw command's niche tag) in `w`, if the second is the first + 1:
/// the entity render's scale and restore commands, written right after its read of the scale.
fn command_tags(w: &[u8]) -> Option<(u64, u64)> {
    let mut tags = Vec::new();
    for i in 0..(w.len() + 1).saturating_sub(10) {
        if (w[i] == 0x48 || w[i] == 0x49) && (0xb8..=0xbf).contains(&w[i + 1]) && w[i + 3..i + 10] == [0, 0, 0, 0, 0, 0, 0x80] {
            tags.push(0x8000_0000_0000_0000 | w[i + 2] as u64);
            if tags.len() == 2 {
                break;
            }
        }
    }
    match tags[..] {
        [s, r] if r == s + 1 => Some((s, r)),
        _ => None,
    }
}

/// 钩子要搬走的函数头有多长：从入口起一条条整指令地数，凑够跳转要盖住的 12 字节为止。只认搬到别处照样能跑的几种
/// 指令：push r64（50..57、41 50..57）、sub rsp imm8 / imm32（48 83 ec ib / 48 81 ec id）、movabs r64, imm64
///（48 / 49 b8..bf）、寄存器之间的 mov r64, r64（48 / 49 / 4c / 4d 89，modrm 的 mod 位是 11）。两个资源查找和多数被挂
/// 的函数正好是那 8 个 push（12 字节）；0.8.0 的 Animated 投射物 render 是 5 个 push、sub rsp 0x40、mov rsi, rcx
///（14 字节，2026-12-10）。别的开头返回 None，不挂：比如已经被哪个 DLL 换成 movabs rax + jmp rax 的入口（movabs 后面
/// 跟的 ff e0 不认）。hd_engine 的 src/lookup.rs（挂钩）和 src/ui.rs（界面取图的跳板）都用这一条规则。
pub fn prologue_len(code: &[u8]) -> Option<usize> {
    let mut i = 0;
    while i < 12 {
        match code.get(i..)? {
            [0x50..=0x57, ..] => i += 1,
            [0x41, 0x50..=0x57, ..] => i += 2,
            [0x48, 0x83, 0xec, _, ..] => i += 4,
            [0x48, 0x81, 0xec, _, _, _, _, ..] => i += 7,
            [0x48 | 0x49, 0xb8..=0xbf, _, _, _, _, _, _, _, _, ..] => i += 10,
            [0x48 | 0x49 | 0x4c | 0x4d, 0x89, 0xc0..=0xff, ..] => i += 3,
            _ => return None,
        }
    }
    Some(i)
}

/// 图片节点设置函数（`node_image`：`(node, &String, &uv)`）的开头形态：有可搬走的函数头，且在前 `0x30` 字节里
/// 从 `[rdx+8]` 与 `[rdx+0x10]` 读入 `&String` 的指针和长度（`48/4c 8b [mod=01 rm=rdx] disp8`），不管编译器分配哪几个
/// 寄存器（0.8.0 -> 0.8.1 换了 rdi / rsi / rbx，开头 48 字节特征码不再一致）。
pub(crate) fn is_node_image_head(code: &[u8]) -> bool {
    let load_rdx = |disp: u8| {
        code.windows(4)
            .any(|w| (w[0] == 0x48 || w[0] == 0x4c) && w[1] == 0x8b && (w[2] & 0xc7) == 0x42 && w[3] == disp)
    };
    prologue_len(code).is_some() && load_rdx(0x08) && load_rdx(0x10)
}

/// Finds every place of [`Places`] in `img` by the patterns of [`sigs`] (find_build.py's steps without a disassembler).
pub fn resolve(img: &Image) -> Result<Places, String> {
    resolve_with(img, None)
}

/// [`resolve`], with the display handler and slot (rvas) given when already known - in the game process take them from
/// [`display`] (another DLL may have swapped the slot already, and then it can no longer be found by its pointer).
pub fn resolve_with(img: &Image, display: Option<(usize, usize)>) -> Result<Places, String> {
    use sigs::*;
    // 1. the hash and the 33 HashMap<String, _>::get heads calling it - by the listed build's head, else by their shape
    // (0.6.5 -> 0.7.0, a newer compiler: no head in common): the prologue and `sub rsp`, a call building the key, then a
    // call of the hash, both in the first 0x90 bytes
    let hashes: HashSet<usize> = img.find(&HASH).into_iter().collect();
    let mut lookups: Vec<(usize, usize)> = img
        .find(&ANIM)
        .into_iter()
        .filter_map(|f| img.call_target(f + HASH_CALL).filter(|t| hashes.contains(t)).map(|t| (f, t)))
        .collect();
    let mut shaped = false;
    if lookups.is_empty() {
        shaped = true;
        lookups = img
            .funcs
            .iter()
            .filter(|f| img.read(f.0, PROLOGUE.len()) == Some(PROLOGUE))
            .filter_map(|f| match img.calls_in(f.0, f.0 + 0x90)[..] {
                [_, t, ..] if hashes.contains(&t) => Some((f.0, t)),
                _ => None,
            })
            .collect();
    }
    let hash_t: Vec<usize> = {
        let mut v: Vec<usize> = lookups.iter().map(|l| l.1).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    // by its shape a lookup may call another of the hash's look-alikes: the anim lookup's own decides (step 2)
    let hash = if shaped { 0 } else { one("the hash the lookups call", &hash_t)? };
    let lookups: Vec<usize> = lookups.iter().filter(|l| hash == 0 || l.1 == hash).map(|l| l.0).collect();
    // 2. the battlefield frame lookup: a caller of a lookup with its two size asks at the old offsets
    let set: HashSet<usize> = lookups.iter().copied().collect();
    let callers = img.calls_to(&set);
    let mut hits = Vec::new();
    for f in &lookups {
        for c in callers.get(f).into_iter().flatten() {
            if BATTLE_ASKS.iter().all(|(d, x)| img.read(c + d, x.len()) == Some(*x)) {
                hits.push((*f, *c));
            }
        }
    }
    let (anim, frame_call) = match hits.as_slice() {
        [h] => *h,
        [] => return Err("the battlefield frame lookup's call: not found".into()),
        _ => return Err(format!("the battlefield frame lookup's call: {} candidates", hits.len())),
    };
    let hash = match hash {
        0 => img.calls_in(anim, anim + 0x90).get(1).copied().ok_or("the anim lookup's call of the hash: not found")?,
        h => h,
    };
    let same_hash = |f: usize| img.calls_in(f, f + 0x90).get(1) == Some(&hash);
    let frame_fn = img.func_of(frame_call).ok_or("the frame lookup has no .pdata entry")?;
    let mut sheets: Vec<usize> = img
        .calls_in(frame_fn.0, frame_fn.1)
        .into_iter()
        .filter(|t| set.contains(t) && *t != anim && same_hash(*t))
        .collect();
    sheets.sort_unstable();
    sheets.dedup();
    let sheet = one("the sheet lookup in the frame lookup", &sheets)?;
    let mut battle_size_ret: Vec<usize> = BATTLE_ASKS.iter().map(|(d, x)| frame_call + d + x.len()).collect();
    // 3. the body draw: a caller of the frame lookup holding its four size asks at the old spacing
    let fset: HashSet<usize> = [frame_fn.0].into_iter().collect();
    let mut bodies = Vec::new();
    for c in img.calls_to(&fset).remove(&frame_fn.0).unwrap_or_default() {
        let Some(f) = img.func_of(c) else { continue };
        let Some(code) = img.read(f.0, f.1 - f.0) else { continue };
        let first = BODY_ASKS[0].1;
        let mut i = 0;
        while let Some(off) = code[i..].windows(first.len()).position(|w| w == first) {
            let p = f.0 + i + off;
            if BODY_ASKS.iter().all(|(d, x)| img.read(p + d, x.len()) == Some(*x)) {
                bodies.push((f.0, p));
            }
            i += off + 1;
        }
    }
    let mut notes = Vec::new();
    if bodies.is_empty() {
        // the same spacing through other registers (0.6.5 -> 0.7.0: call r13 -> call r15)
        for c in img.calls_to(&fset).remove(&frame_fn.0).unwrap_or_default() {
            let Some(f) = img.func_of(c) else { continue };
            let Some(code) = img.read(f.0, f.1 - f.0) else { continue };
            for i in 0..code.len() {
                if BODY_ASKS.iter().all(|(d, _)| code.get(i + d..).is_some_and(calls_reg)) {
                    bodies.push((f.0, f.0 + i));
                }
            }
        }
        if !bodies.is_empty() {
            notes.push("the body draw's size asks found by their spacing (other registers than the listed build's)".into());
        }
    }
    // each ask's place: at the listed spacing, or (below) within NEAR bytes of it
    let mut asks: Vec<(usize, Vec<usize>)> = bodies.iter().map(|(f, p)| (*f, BODY_ASKS.iter().map(|(d, _)| p + d).collect())).collect();
    if asks.is_empty() {
        // 0.7.4 -> 0.8.0_beta1: the third and fourth ask one byte further on (0/31/51/65 -> 0/31/52/66)
        for c in img.calls_to(&fset).remove(&frame_fn.0).unwrap_or_default() {
            let Some(f) = img.func_of(c) else { continue };
            asks.extend(near_spacing(img, f).into_iter().map(|a| (f.0, a)));
        }
        if !asks.is_empty() {
            notes.push(format!("the body draw's size asks found within {NEAR} bytes each of the listed spacing"));
        }
    }
    asks.sort_unstable();
    asks.dedup();
    let (body_draw, ask_at) = match asks.as_slice() {
        [b] => b.clone(),
        [] => return Err("the body draw (four size asks at the old spacing): not found".into()),
        _ => return Err(format!("the body draw: {} candidates", asks.len())),
    };
    for a in ask_at {
        let n = if img.read(a, 1) == Some(&[0x41][..]) { 3 } else { 2 };
        battle_size_ret.push(a + n);
    }
    // 4. the display handler and its slot, and its layout: where the entity's draw scale is (hook::layout_of)
    let (display_fn, display_slot) = match display {
        Some(d) => d,
        None => display_in(img)?,
    };
    let layout = hook::layout_of(img.read(display_fn, hook::LAYOUT_SCAN).ok_or("the display handler cannot be read")?)?;
    let scale_at = hook::SCALE.of(layout);
    // the entity render reads `movss xmm, [reg+<scale>]` soon after its call of the body draw (the hooks rely on it), and
    // right after that writes the tags of the scale / restore commands it wraps the body draw's commands in
    let bset: HashSet<usize> = [body_draw].into_iter().collect();
    let renders: Vec<(usize, usize)> = img
        .calls_to(&bset)
        .remove(&body_draw)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|c| img.read(c, 0x200).and_then(|w| (0..w.len()).find(|i| reads_scale(&w[*i..], scale_at))).map(|i| (c, c + i)))
        .collect();
    let (render_call, scale_read) = match renders[..] {
        [r] => r,
        [] => return Err(format!("the entity render (movss [reg+{scale_at:#x}] after the body draw): not found")),
        _ => return Err(format!("the entity render: {} candidates", renders.len())),
    };
    let (cmd_scale, cmd_restore) = img
        .read(scale_read, 0x200)
        .and_then(command_tags)
        .ok_or("the entity render's scale / restore command tags: not found after its read of the scale")?;
    let render_fn = img.func_of(render_call).ok_or("the entity render has no .pdata entry")?;
    let body_fn = img.func_of(body_draw).ok_or("the body draw has no .pdata entry")?;
    let mut grows: Vec<usize> = img
        .calls_in(body_fn.0, body_fn.1)
        .into_iter()
        .filter(|g| img.read(*g, 0x40).is_some_and(|h| h.windows(GROW_MARK.len()).any(|w| w == GROW_MARK)))
        .collect();
    grows.sort_unstable();
    grows.dedup();
    let cmd_grow = one("grow_one of the 0xd0-byte draw commands", &grows)?;
    // 5. the UI drawers: every caller of the anim lookup with a sheet lookup after it, scored by the spacing of the four
    // indirect calls after that sheet lookup (its size asks, drawer_window). Not told apart clearly: no UI drawers
    // (Places::ui_* empty) - the UI draws the battle sheets and dense heroes at the plain UI size, the battlefield's
    // places stand on their own (0.7.2: league.dll 0.9.30 gave up the whole build over the encyclopedia and drew 1x)
    let aset: HashSet<usize> = [anim].into_iter().collect();
    let anim_callers = img.calls_to(&aset).remove(&anim).unwrap_or_default();
    let windows: HashMap<usize, (usize, [usize; 4], [usize; 4])> =
        anim_callers.iter().filter_map(|c| drawer_window(img, *c, sheet).map(|w| (*c, w))).collect();
    let mut sites: Vec<(usize, Vec<Scored>)> = Vec::new();
    for (old_call, old) in UI {
        let o: Vec<i64> = old.iter().map(|x| *x as i64).collect();
        let mut scored: Vec<Scored> = windows
            .iter()
            .map(|(c, (_, asks, lens))| {
                let w: Vec<i64> = (0..4).map(|j| (asks[j] + lens[j]) as i64 - (c + 5) as i64).collect();
                let d = (0..4).map(|j| (w[j] - w[0] - (o[j] - o[0])).unsigned_abs() as usize).sum::<usize>()
                    + (w[0] - o[0]).unsigned_abs() as usize / 16;
                (d, *c, *asks)
            })
            .collect();
        scored.sort_unstable();
        sites.push((*old_call, scored));
    }
    let mut chosen: HashMap<usize, (Scored, String)> = HashMap::new();
    for (k, (_, scored)) in sites.iter().enumerate() {
        if let Some(first) = scored.first() {
            if first.0 <= 1 && (scored.len() == 1 || scored[1].0 >= first.0 + 5) {
                chosen.insert(k, (*first, "clear".into()));
            }
        }
    }
    let mut unclear = None;
    for (k, (old_call, scored)) in sites.iter().enumerate() {
        if chosen.contains_key(&k) {
            continue;
        }
        let taken: HashSet<usize> = chosen.values().map(|v| v.0 .1).collect();
        // a drawer the listed build has inside the entity render: the best candidate in it, when clearly so (0.6.5: the
        // scoreboard portraits' asks moved by 3, too far for 'clear', and the drawers moved apart from each other)
        if UI_IN_RENDER.contains(&k) {
            let inside: Vec<&Scored> =
                scored.iter().filter(|s| !taken.contains(&s.1) && render_fn.0 <= s.1 && s.1 < render_fn.1).collect();
            if let Some(first) = inside.first() {
                if first.0 <= 8 && inside.get(1).is_none_or(|s| s.0 >= first.0 + 5) {
                    chosen.insert(k, (**first, "in the entity render".into()));
                    continue;
                }
            }
        }
        let mut best: Option<(usize, Scored, bool)> = None;
        for s in scored {
            if taken.contains(&s.1) {
                continue;
            }
            let mismatch = chosen
                .iter()
                .map(|(j, v)| ((v.0 .1 as i64 - s.1 as i64) - (sites[*j].0 as i64 - *old_call as i64)).unsigned_abs() as usize)
                .min()
                .unwrap_or(usize::MAX);
            let total = s.0 + if mismatch < 0x100 { 0 } else { 5 };
            if best.as_ref().is_none_or(|b| total < b.0) {
                best = Some((total, *s, mismatch < 0x100));
            }
        }
        // at run time only a drawer next to one already found counts (find_build.py lets a human decide the rest)
        match best {
            Some((_, s, true)) => {
                chosen.insert(k, (s, "next to a found drawer".into()));
            }
            _ => {
                unclear = Some(format!("UI drawer {k}: no clear match (best spacing scores {:?})",
                                       scored.iter().take(2).map(|s| s.0).collect::<Vec<_>>()));
                break;
            }
        }
    }
    let (mut ui_anim_ret, mut ui_size_ret, mut ui_sheet_ret) = (Vec::new(), Vec::new(), Vec::new());
    match &unclear {
        Some(why) => notes.push(format!("{why}: no UI drawers - the UI draws the battle sheets, dense heroes at the plain \
                                         UI size")),
        None => {
            for k in 0..sites.len() {
                let ((d, c, w), how) = &chosen[&k];
                let (s, _, lens) = windows[c];
                ui_anim_ret.push(c + 5);
                ui_size_ret.extend(w.iter().zip(lens).map(|(a, n)| a + n));
                ui_sheet_ret.push(s + 5);
                notes.push(format!("UI drawer {k}: call {c:#x}, spacing {d}, {how}"));
            }
        }
    }
    let drawers = !ui_anim_ret.is_empty();
    let ui_sized_anim_ret: Vec<usize> = if drawers { UI_SIZED.iter().map(|k| ui_anim_ret[*k]).collect() } else { Vec::new() };
    let ui_sized_size_ret: Vec<usize> =
        if drawers { UI_SIZED.iter().flat_map(|k| ui_size_ret[4 * k..4 * k + 4].to_vec()).collect() } else { Vec::new() };
    // 6. league.dll's UI sheets (optional: not found, the UI keeps drawing from the battle sheets): each drawer's sheet
    // lookup (the one its size asks follow, step 5), the draw command made from a name - by its head, the one the BP
    // grid calls - and how the encyclopedia and the pick slot hand the name on after their sheet lookup: to the image
    // node's setter (to 0.7.1) or to the UV setter of a sprite command they build themselves - by the listed build's
    // heads, the UV setter else as the call right after both write a draw command's tag - or, calling neither, by
    // copying it into their image node themselves (0.7.2: the setter inlined; ui_inline)
    let (mut cmd_by_name, mut node_image, mut cmd_uv) = (0, 0, 0);
    let mut ui_inline = Vec::new();
    if drawers {
        let callees = |drawer: usize| -> HashSet<usize> {
            img.func_of(drawer).map(|f| img.calls_in(f.0, f.1)).unwrap_or_default().into_iter().collect()
        };
        let end_of = |k: usize| img.func_of(ui_sheet_ret[k]).map_or(ui_sheet_ret[k], |f| f.1);
        let after: Vec<HashSet<usize>> =
            (0..2).map(|k| img.calls_in(ui_sheet_ret[k], end_of(k)).into_iter().collect()).collect();
        let either: HashSet<usize> = after[0].union(&after[1]).copied().collect();
        let by_head = |what: &str, p: Option<Pattern>, near: &HashSet<usize>, notes: &mut Vec<String>| -> usize {
            let Some(p) = p else { return 0 };
            let mut found: Vec<usize> = img.find(&p).into_iter().filter(|f| near.contains(f)).collect();
            found.sort_unstable();
            found.dedup();
            one(what, &found).unwrap_or_else(|e| {
                notes.push(e);
                0
            })
        };
        cmd_by_name = by_head("the draw command by a sheet's name", Some(CMD_BY_NAME), &callees(ui_anim_ret[2]), &mut notes);
        if cmd_by_name == 0 {
            // its head changed (0.6.5 -> 0.7.0: one push more): the function both the BP grid and the scoreboard portraits
            // call with `mov rdi, r8; test r8, r8` (the name's length) in its first 0x60 bytes
            let mark: &[u8] = &[0x4c, 0x89, 0xc7, 0x4d, 0x85, 0xc0];
            let mut both: Vec<usize> = callees(ui_anim_ret[2])
                .intersection(&callees(ui_anim_ret[4]))
                .copied()
                .filter(|f| img.read(*f, 0x60).is_some_and(|h| h.windows(mark.len()).any(|w| w == mark)))
                .collect();
            both.sort_unstable();
            if let [f] = both[..] {
                cmd_by_name = f;
                notes.retain(|n| !n.starts_with("the draw command by a sheet's name"));
                notes.push(format!("the draw command by a sheet's name: {f:#x}, by its callers and its length check"));
            }
        }
        node_image = by_head("the image node's setter", NODE_IMAGE, &either, &mut notes);
        if node_image == 0 {
            // 0.8.0 -> 0.8.1: 13-byte prologue identical, compiler swapped rdi/rsi/rbx when reading &String ([rdx+8] / [rdx+0x10])
            let mut both: Vec<usize> = after[0]
                .intersection(&after[1])
                .copied()
                .filter(|f| img.read(*f, 0x30).is_some_and(is_node_image_head))
                .collect();
            both.sort_unstable();
            if let [f] = both[..] {
                node_image = f;
                notes.retain(|n| !n.starts_with("the image node's setter"));
                notes.push(format!("the image node's setter: {f:#x}, by its callers and &String reads"));
            }
        }
        cmd_uv = by_head("the UV setter", CMD_UV, &either, &mut notes);
        if cmd_uv == 0 {
            let tagged: Vec<HashSet<usize>> = (0..2).map(|k| tagged_calls(img, ui_sheet_ret[k], end_of(k))).collect();
            let mut both: Vec<usize> = tagged[0].intersection(&tagged[1]).copied().collect();
            both.sort_unstable();
            if let [f] = both[..] {
                cmd_uv = f;
                notes.retain(|n| !n.starts_with("the UV setter"));
                notes.push(format!("the UV setter: {f:#x}, the call after both write a draw command's tag"));
            }
        }
        let sinks: HashSet<usize> = [node_image, cmd_uv].into_iter().filter(|f| *f != 0).collect();
        for (k, a) in after.iter().enumerate() {
            if !a.is_disjoint(&sinks) {
                continue;
            }
            // no sink called: the drawer hands the name on itself. hd_engine renames it where it stands, which is only
            // right for the drawer's own String - it formats its names itself: the same function called twice before
            // its anim lookup (0.7.2's two: `format` for `…#sheet` and `…#anim`). Else it keeps the battle sheets.
            let call = ui_anim_ret[k] - 5;
            let before = img.calls_in(img.func_of(call).map_or(call, |f| f.0), call);
            if before.iter().any(|t| before.iter().filter(|u| *u == t).count() >= 2) {
                ui_inline.push(k);
                notes.push(format!("UI drawer {k}: hands the sheet's name on itself (no sink called after its sheet \
                                    lookup, it formats its names): renamed where it stands"));
            } else {
                ui_sheet_ret[k] = 0;
                notes.push(format!("UI drawer {k}: no sink called after its sheet lookup (image node setter \
                                    {node_image:#x}, UV setter {cmd_uv:#x}) and its names are not its own: it keeps the \
                                    battle sheets"));
            }
        }
    }
    if cmd_by_name == 0 {
        if drawers {
            notes.push("no UI sheets: the draw command made from a sheet's name is not known".into());
        }
        ui_sheet_ret.clear();
        ui_inline.clear();
    }
    // 7. the view node draw (league.dll's dense effects, optional): the function with its head the body draw calls
    let effect_draw = {
        let inside: HashSet<usize> = img.calls_in(body_fn.0, body_fn.1).into_iter().collect();
        let found: Vec<usize> = img.find(&EFFECT).into_iter().filter(|f| inside.contains(f)).collect();
        one("the view node draw", &found).unwrap_or_else(|e| {
            notes.push(format!("{e} (dense effects not shrunk)"));
            0
        })
    };
    // 8. the projectile pictures' renders (league.dll's dense projectile pictures, optional): each by its 128-byte head,
    // which only it has (2026-11-09: 64 bytes matched more than one), with a prologue the hooks can move
    //（2026-12-10：0.8.0 的 Animated render 开头是 5 个 push、sub rsp 0x40、mov rsi, rcx，不是那 12 字节，见 prologue_len）
    let proj = |what: &str, p: &Pattern, notes: &mut Vec<String>| -> usize {
        let found: Vec<usize> =
            img.find(p).into_iter().filter(|f| img.read(*f, 24).and_then(prologue_len).is_some()).collect();
        one(what, &found).unwrap_or_else(|e| {
            notes.push(format!("{e} (its dense effect sheets stay at 1x)"));
            0
        })
    };
    let proj_render = proj("the Animated projectiles' render", &PROJ_RENDER, &mut notes);
    let proj_render3 = proj("the ThreePhase projectiles' render", &PROJ_RENDER3, &mut notes);
    // the hooks replace a 12-byte prologue + `sub rsp`
    for (name, f) in [("anim", anim), ("sheet", sheet), ("body draw", body_draw)] {
        if img.read(f, PROLOGUE.len()) != Some(PROLOGUE) {
            return Err(format!("{name} {f:#x}: not the prologue the hooks replace"));
        }
    }
    Ok(Places {
        anim,
        sheet,
        hash,
        display_fn,
        display_slot,
        battle_anim_ret: vec![frame_call + 5],
        battle_size_ret,
        ui_anim_ret,
        ui_size_ret,
        ui_sized_anim_ret,
        ui_sized_size_ret,
        ui_sheet_ret,
        cmd_by_name,
        node_image,
        cmd_uv,
        ui_inline,
        body_draw,
        cmd_grow,
        effect_draw,
        proj_render,
        proj_render3,
        cmd_scale,
        cmd_restore,
        notes,
    })
}

/// The display-update handler (by its head) and the .rdata slot pointing at it.
pub fn display_in(img: &Image) -> Result<(usize, usize), String> {
    // the listed build's pair first, by the handler's head alone (no scan; its slot may already hold another hook, as
    // the fixed-address add-ons always assumed)
    if sigs::DISPLAY.at(img.text, sigs::OLD_DISPLAY_FN.wrapping_sub(img.text_rva)) {
        return Ok((sigs::OLD_DISPLAY_FN, sigs::OLD_DISPLAY_SLOT));
    }
    let f = one("the display handler", &img.find(&sigs::DISPLAY))?;
    let s = one("the display slot", &img.pointers_to(f))?;
    Ok((f, s))
}

/// SDK 界面表（`UiVtableV1`）里 `set_champion_icon` 那一格在表里的偏移（ABI 定的，0xb0）。
pub const ICON_SLOT: usize = std::mem::offset_of!(mod_api_stable::UiVtableV1, set_champion_icon);

/// 游戏给模组的界面表（SDK 的 `UiVtableV1`）里 `set_champion_icon` 那一格：(槽的 rva, 游戏那个函数的 rva)。
///
/// 表是 .rdata 里一块：头 8 字节是表的大小（0.8.0 是 0xb8，ABI 往后加格子会变大），后面每格一个函数指针（都在 .text 里，
/// 空着的格子是 0）。0.8.0 里这个形状的表有两张（0x4b4f380 是界面表，0x4b540b8 是别的），所以再看那一格指的函数：游戏的
/// 这个函数按英雄名字自己取 idle 动画表和图，直接 call 了 `anim`、`sheet` 两个查找（hd_engine 挂钩的那两个，rva）。
/// 那一格已经被别的 DLL 换掉时（指向 .text 外面）这张表认不出来，就是找不到。
pub fn champion_icon_in(img: &Image, anim: usize, sheet: usize) -> Result<(usize, usize), String> {
    let text = img.base + img.text_rva as u64..img.base + (img.text_rva + img.text.len()) as u64;
    let qword = |b: &[u8]| u64::from_le_bytes(b.try_into().unwrap());
    let mut found = Vec::new();
    for (k, c) in img.rdata.chunks_exact(8).enumerate() {
        let size = qword(c) as usize;
        if !(ICON_SLOT + 8..=0x400).contains(&size) || size % 8 != 0 {
            continue;
        }
        let Some(table) = img.rdata.get(8 * k..8 * k + size) else { continue };
        let slots: Vec<u64> = table[8..].chunks_exact(8).map(qword).collect();
        if !slots.iter().all(|p| *p == 0 || text.contains(p)) {
            continue;
        }
        let f = slots[(ICON_SLOT - 8) / 8];
        if f == 0 {
            continue;
        }
        let f = (f - img.base) as usize;
        let Some((start, end)) = img.func_of(f).filter(|r| r.0 == f) else { continue };
        let calls = img.calls_in(start, end);
        if calls.contains(&anim) && calls.contains(&sheet) {
            found.push((img.rdata_rva + 8 * k + ICON_SLOT, f));
        }
    }
    match found[..] {
        [hit] => Ok(hit),
        [] => Err("the SDK's set_champion_icon: no UI table whose icon slot calls both lookups".into()),
        _ => Err(format!("the SDK's set_champion_icon: {} UI tables ({:#x?})", found.len(), found)),
    }
}

/// 进程环境变量：`<exe 映像大小>:<函数 rva>:<槽 rva>`，第一个找到的 DLL 写，别的 DLL 读（槽一被换就搜不到原指针了）。
pub const ENV: &str = "LEAGUE_DISPLAY_PLACES";

/// 本进程里显示更新函数和槽的地址（绝对地址）：先看环境变量（别的 DLL 已经找过），再在映像里找，找到就写进环境变量。
/// 调用方必须在换槽之前调用。
pub fn display() -> Result<(usize, usize), String> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetModuleHandleW(name: *const u16) -> usize;
        }
        let module = unsafe { GetModuleHandleW(std::ptr::null()) };
        if module == 0 {
            return Err("no module handle".into());
        }
        // .text and .rdata only (the .pdata function table is for resolve)
        let img = unsafe { Image::from_module_light(module)? };
        let tag = img.text.len();
        if let Ok(v) = std::env::var(ENV) {
            let p: Vec<usize> = v.split(':').filter_map(|x| usize::from_str_radix(x.trim_start_matches("0x"), 16).ok()).collect();
            if let [size, f, s] = p[..] {
                if size == tag && sigs::DISPLAY.at(img.text, f.wrapping_sub(img.text_rva)) {
                    return Ok((module + f, module + s));
                }
            }
        }
        let (f, s) = display_in(&img)?;
        std::env::set_var(ENV, format!("{tag:x}:{f:x}:{s:x}"));
        Ok((module + f, module + s))
    }
    #[cfg(not(windows))]
    Err("not Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_skips_its_masked_bytes() {
        let p = Pattern { bytes: &[0xe8, 0, 0, 0, 0, 0x48], mask: &[1, 0, 0, 0, 0, 1] };
        let code = [0x90, 0xe8, 1, 2, 3, 4, 0x48, 0xe8, 9, 9, 9, 9, 0x49];
        assert!(p.at(&code, 1));
        assert!(!p.at(&code, 7));
    }

    #[test]
    fn indirect_calls_are_told_by_their_bytes() {
        assert_eq!(indirect_call(&[0xff, 0xd3], 0), Some(2));
        assert_eq!(indirect_call(&[0x41, 0xff, 0xd7], 0), Some(3));
        assert_eq!(indirect_call(&[0xff, 0x53, 0x28], 0), Some(3));
        assert_eq!(indirect_call(&[0xff, 0x54, 0x24], 0), None); // a SIB form: not one of the asks
        assert_eq!(indirect_call(&[0xe8, 0x00], 0), None);
    }

    #[test]
    fn the_scale_read_is_told_with_or_without_rex() {
        assert!(reads_scale(&[0xf3, 0x0f, 0x10, 0x8f, 0xb4, 0x01, 0x00, 0x00], 0x1b4)); // 0.6.4: movss xmm1, [rdi+0x1b4]
        assert!(reads_scale(&[0xf3, 0x41, 0x0f, 0x10, 0x8d, 0xb4, 0x01, 0x00, 0x00], 0x1b4)); // 0.6.5: [r13+0x1b4]
        assert!(!reads_scale(&[0xf3, 0x0f, 0x10, 0x8c, 0x24, 0xb4, 0x01, 0x00], 0x1b4)); // a SIB form
        assert!(!reads_scale(&[0xf3, 0x41, 0x0f, 0x10, 0x8d, 0xb8, 0x01, 0x00, 0x00], 0x1b4)); // another field
        assert!(!reads_scale(&[0xf3, 0x41, 0x0f, 0x10], 0x1b4));
        assert!(reads_scale(&[0xf3, 0x41, 0x0f, 0x10, 0x8c, 0x24, 0xb4, 0x01, 0x00, 0x00], 0x1b4)); // 0.7.0: [r12+0x1b4]
        assert!(!reads_scale(&[0xf3, 0x44, 0x0f, 0x10, 0x95, 0xb4, 0x01, 0x00, 0x00], 0x1b4)); // [rbp+0x1b4]: a local
        assert!(!reads_scale(&[0xf3, 0x41, 0x0f, 0x10, 0x8c, 0x04, 0xb4, 0x01, 0x00, 0x00], 0x1b4)); // [r12+rax+0x1b4]
        // 0.8.0_beta1: movss xmm1, [r15+0x274]; the 0.7 offset no longer
        assert!(reads_scale(&[0xf3, 0x41, 0x0f, 0x10, 0x8f, 0x74, 0x02, 0x00, 0x00], 0x274));
        assert!(!reads_scale(&[0xf3, 0x41, 0x0f, 0x10, 0x8f, 0x74, 0x02, 0x00, 0x00], 0x1b4));
    }

    #[test]
    fn size_asks_through_registers_are_told_by_their_bytes() {
        assert!(calls_reg(&[0xff, 0xd7]) && calls_reg(&[0x41, 0xff, 0xd5]) && calls_reg(&[0x41, 0xff, 0xd7, 0x90]));
        assert!(!calls_reg(&[0xff, 0xd4]) && !calls_reg(&[0xff, 0x53, 0x28]) && !calls_reg(&[0x41, 0xff]));
    }

    #[test]
    fn the_command_tags_are_the_first_two_after_the_scale() {
        // 0.7.0's entity render: movabs rax, 0x8000000000000012 ... movabs rax, 0x8000000000000013
        let mut w = vec![0x90; 8];
        w.extend_from_slice(&[0x48, 0xb8, 0x12, 0, 0, 0, 0, 0, 0, 0x80, 0x90, 0x48, 0xb8, 0x13, 0, 0, 0, 0, 0, 0, 0x80]);
        assert_eq!(command_tags(&w), Some((0x8000_0000_0000_0012, 0x8000_0000_0000_0013)));
        w[21] = 0x15; // not a pair
        assert_eq!(command_tags(&w), None);
        assert_eq!(command_tags(&[0x90; 30]), None);
    }

    #[test]
    fn the_icon_slot_is_the_one_whose_function_calls_both_lookups() {
        assert_eq!(ICON_SLOT, 0xb0);
        // .text：0x1000 起 4 个函数，每个 0x40 字节；0x1000 是 anim、0x1040 是 sheet，0x1080 调两个，0x10c0 只调 anim
        let (base, text_rva, rdata_rva) = (0x1_4000_0000u64, 0x1000usize, 0x9000usize);
        let mut text = vec![0xccu8; 0x100];
        let call = |text: &mut Vec<u8>, at: usize, to: usize| {
            text[at - text_rva] = 0xe8;
            let rel = (to as i64 - (at as i64 + 5)) as i32;
            text[at - text_rva + 1..at - text_rva + 5].copy_from_slice(&rel.to_le_bytes());
        };
        call(&mut text, 0x1090, 0x1000);
        call(&mut text, 0x10a0, 0x1040);
        call(&mut text, 0x10d0, 0x1000);
        // .rdata：两张 0xb8 的表，第一张的图标格指 0x10c0（只调 anim），第二张指 0x1080；再一张大小对但格子不在 .text
        let table = |icon: usize| {
            let mut t = 0xb8u64.to_le_bytes().to_vec();
            for k in 0..22 {
                let f = if k == (ICON_SLOT - 8) / 8 { icon } else { 0x1000 + 0x40 * (k % 4) };
                t.extend_from_slice(&(base + f as u64).to_le_bytes());
            }
            t
        };
        let mut rdata = vec![0u8; 0x10];
        rdata.extend(table(0x10c0));
        rdata.extend(table(0x1080));
        let mut bad = table(0x1080);
        bad[16..24].copy_from_slice(&0x7ff0_0000_0000u64.to_le_bytes());
        rdata.extend(bad);
        let funcs = vec![(0x1000, 0x1040), (0x1040, 0x1080), (0x1080, 0x10c0), (0x10c0, 0x1100)];
        let img = Image { base, text_rva, text: &text, rdata_rva, rdata: &rdata, funcs };
        let second = rdata_rva + 0x10 + 0xb8;
        assert_eq!(champion_icon_in(&img, 0x1000, 0x1040), Ok((second + ICON_SLOT, 0x1080)));
        // 没有哪一格的函数两个查找都调：找不到
        assert!(champion_icon_in(&img, 0x1000, 0x10c0).is_err());
    }
}

#[cfg(test)]
mod prologue_tests {
    use super::prologue_len;

    #[test]
    fn a_prologue_is_whole_instructions_covering_the_jump() {
        // 0.8.0 的 Animated 投射物 render：push r15 / r14 / rsi / rdi / rbx，sub rsp 0x40，mov rsi, rcx
        assert_eq!(prologue_len(&[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x40, 0x48, 0x89, 0xce, 0x49, 0x83]),
                   Some(14));
        // 那 8 个 push
        assert_eq!(prologue_len(&[0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec]),
                   Some(12));
        // 已经被换成 movabs rax, 跳板; jmp rax 的入口
        assert_eq!(prologue_len(&[0x48, 0xb8, 1, 2, 3, 4, 5, 6, 7, 8, 0xff, 0xe0, 0x90, 0x90]), None);
        // mov 的目标是内存（mov [rax], rcx）就不是能搬的头
        assert_eq!(prologue_len(&[0x41, 0x57, 0x48, 0x89, 0x08, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x40, 0x48, 0x89, 0xce]), None);
        // 不够长
        assert_eq!(prologue_len(&[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x40]), None);
    }

    #[test]
    fn node_image_head_matches_regardless_of_register_swap() {
        // 0.8.0 (0x33bddf0): mov r14, [rdx+8]; mov rsi, [rdx+0x10]
        let h080 = [
            0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x28, 0x4c, 0x89, 0xc7,
            0x48, 0x89, 0xcb, 0x4c, 0x8b, 0x72, 0x08, 0x48, 0x8b, 0x72, 0x10, 0x48, 0x85, 0xf6,
        ];
        // 0.8.1 (0x37b0ea0): mov r14, [rdx+8]; mov rbx, [rdx+0x10]
        let h081 = [
            0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x28, 0x4c, 0x89, 0xc6,
            0x48, 0x89, 0xcf, 0x4c, 0x8b, 0x72, 0x08, 0x48, 0x8b, 0x5a, 0x10, 0x48, 0x85, 0xdb,
        ];
        assert!(super::is_node_image_head(&h080));
        assert!(super::is_node_image_head(&h081));
        // missing [rdx+0x10] read: rejected
        assert!(!super::is_node_image_head(&h081[..23]));
    }
}
