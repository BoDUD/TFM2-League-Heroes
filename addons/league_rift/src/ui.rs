//! 读游戏这一帧排好的渲染命令（league_dragons 的 src/world.rs 那一套，只留小地图要用的）：宿主的状态 +0x80 是正在攒的
//! 这一帧（渲染钩子之外是 0），帧 +0x78 是「渲染层名字 -> 命令表」的哈希表（hashbrown），一条命令 0xd0 字节。
//!
//! 全用 `ReadProcessMemory` 读自己的进程：地址不对只是读不到，不会崩；每一步都验（表头像不像哈希表、名字对不对、条数
//! 合不合理），认不出来就返回卡在哪一步，调用的地方什么都不改。0.8.0 上 league_dragons 的 `PORTRAIT on` 就是这样读到
//! 界面那张 `"UI"` 的。

use mod_api_stable::*;

/// 宿主状态 -> 正在攒的这一帧。
pub const STATE_FRAME: usize = 0x80;
/// 帧 -> `HashMap<String, Vec<命令>>`（控制字节指针、掩码、还能放几个、元素数）。
const FRAME_LISTS: usize = 0x78;
/// 一格：名字 String {容量, 指针, 长度}、命令表 Vec {容量, 指针, 长度}。
const BUCKET: usize = 0x30;
/// 一条命令。
pub const CMD: usize = 0xd0;
/// 一张命令表最多认这么多条（再多就不是命令表了）。
const MOST: usize = 1 << 20;

/// 读内存（游戏进程里是 `ReadProcessMemory`，测试里是一块假的）。
pub trait Peek {
    fn read(&self, addr: usize, buf: &mut [u8]) -> bool;
}

/// 自己的进程。
pub struct Process;

#[cfg(windows)]
impl Peek for Process {
    fn read(&self, addr: usize, buf: &mut [u8]) -> bool {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn ReadProcessMemory(process: isize, base: *const std::ffi::c_void, buf: *mut std::ffi::c_void, size: usize,
                                 read: *mut usize) -> i32;
        }
        if buf.is_empty() {
            return true;
        }
        let mut got = 0usize;
        let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), addr as *const _, buf.as_mut_ptr() as *mut _, buf.len(), &mut got) };
        ok != 0 && got == buf.len()
    }
}

#[cfg(not(windows))]
impl Peek for Process {
    fn read(&self, _addr: usize, _buf: &mut [u8]) -> bool {
        false
    }
}

pub fn plausible(p: usize) -> bool {
    (0x10000..0x7fff_ffff_ffff).contains(&p)
}

pub fn bytes(p: &dyn Peek, addr: usize, n: usize) -> Option<Vec<u8>> {
    if !plausible(addr) || n > 64 << 20 {
        return None;
    }
    let mut v = vec![0u8; n];
    p.read(addr, &mut v).then_some(v)
}

pub fn u64_in(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

pub fn f32_in(b: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// 帧里名字是 `want` 的那张渲染层的命令表：(第一条的地址, 条数)。认不出来：卡在哪。
pub fn map_list(p: &dyn Peek, frame: usize, want: &str) -> Result<(usize, usize), String> {
    let head = bytes(p, frame + FRAME_LISTS, 0x20).ok_or("the frame's table of render maps cannot be read")?;
    let (ctrl, mask, items) = (u64_in(&head, 0) as usize, u64_in(&head, 8) as usize, u64_in(&head, 0x18) as usize);
    if !plausible(ctrl) || mask >= 1 << 12 || (mask + 1) & mask != 0 || items == 0 || items > mask + 1 {
        return Err(format!("the frame's table of render maps looks wrong (ctrl {ctrl:#x}, mask {mask:#x}, {items} items)"));
    }
    let flags = bytes(p, ctrl, mask + 1).ok_or("the table's control bytes cannot be read")?;
    let mut names = Vec::new();
    for (i, f) in flags.iter().enumerate() {
        if f & 0x80 != 0 {
            continue;
        }
        let Some(b) = ctrl.checked_sub((i + 1) * BUCKET).and_then(|at| bytes(p, at, BUCKET)) else { continue };
        let (key, key_len) = (u64_in(&b, 8) as usize, u64_in(&b, 0x10) as usize);
        let (cap, list, n) = (u64_in(&b, 0x18) as usize, u64_in(&b, 0x20) as usize, u64_in(&b, 0x28) as usize);
        let Some(name) = (key_len <= 32).then(|| bytes(p, key, key_len)).flatten() else { continue };
        if name == want.as_bytes() {
            if n > cap || n > MOST || (n > 0 && !plausible(list)) {
                return Err(format!("the \"{want}\" map's command list looks wrong ({n} of {cap} at {list:#x})"));
            }
            return Ok((list, n));
        }
        names.push(String::from_utf8_lossy(&name).into_owned());
    }
    Err(format!("no \"{want}\" map among this frame's {} render maps {names:?}", names.len()))
}

/// 宿主的状态（每个接口函数的第一个参数）：`StableClient` 里就一个指向 `ClientCtxV1` 的指针。
pub fn host_state(ctx: &StableClient<'_>) -> Option<usize> {
    const _: () = assert!(std::mem::size_of::<StableClient<'static>>() == std::mem::size_of::<usize>());
    let raw = unsafe { *(ctx as *const StableClient<'_> as *const *const ClientCtxV1) };
    if raw.is_null() {
        return None;
    }
    let c = unsafe { &*raw };
    let end = std::mem::offset_of!(ClientCtxV1, state) + std::mem::size_of::<usize>();
    (c.size >= end).then_some(c.state as usize).filter(|s| plausible(*s))
}

/// 这一帧界面那张 `want` 的命令表。
pub fn list_now(ctx: &StableClient<'_>, p: &dyn Peek, want: &str) -> Result<(usize, usize), String> {
    let state = host_state(ctx).ok_or("the host's state is not where it was")?;
    let frame = bytes(p, state + STATE_FRAME, 8)
        .map(|b| u64_in(&b, 0) as usize)
        .filter(|f| plausible(*f))
        .ok_or("no frame in the host's state")?;
    map_list(p, frame, want)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// 测试用的假内存：几块，各有起点。
    #[derive(Default)]
    pub struct Fake {
        pub blocks: BTreeMap<usize, Vec<u8>>,
    }

    impl Peek for Fake {
        fn read(&self, addr: usize, buf: &mut [u8]) -> bool {
            let Some((start, b)) = self.blocks.range(..=addr).next_back() else { return false };
            let off = addr - start;
            if off + buf.len() > b.len() {
                return false;
            }
            buf.copy_from_slice(&b[off..off + buf.len()]);
            true
        }
    }

    pub fn put64(b: &mut [u8], at: usize, v: u64) {
        b[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }

    /// 一帧：只有一张渲染层 `name`，命令表在 `list`、`n` 条。返回帧的地址。
    pub fn frame_with(m: &mut Fake, name: &str, list: usize, n: usize) -> usize {
        const FRAME: usize = 0x10_0000;
        const CTRL: usize = 0x20_0000 + 4 * BUCKET;
        const KEY: usize = 0x30_0000;
        let mut f = vec![0u8; 0x100];
        put64(&mut f, FRAME_LISTS, CTRL as u64);
        put64(&mut f, FRAME_LISTS + 8, 3);
        put64(&mut f, FRAME_LISTS + 0x18, 1);
        m.blocks.insert(FRAME, f);
        // 4 个控制字节：第 1 格（下标 1）有东西
        let mut ctrl_and_buckets = vec![0u8; 4 * BUCKET + 4];
        ctrl_and_buckets[4 * BUCKET..].copy_from_slice(&[0x80, 0x12, 0x80, 0x80]);
        let at = 4 * BUCKET - 2 * BUCKET;
        put64(&mut ctrl_and_buckets, at, name.len() as u64);
        put64(&mut ctrl_and_buckets, at + 8, KEY as u64);
        put64(&mut ctrl_and_buckets, at + 0x10, name.len() as u64);
        put64(&mut ctrl_and_buckets, at + 0x18, n as u64);
        put64(&mut ctrl_and_buckets, at + 0x20, list as u64);
        put64(&mut ctrl_and_buckets, at + 0x28, n as u64);
        m.blocks.insert(CTRL - 4 * BUCKET, ctrl_and_buckets);
        m.blocks.insert(KEY, name.as_bytes().to_vec());
        FRAME
    }

    #[test]
    fn the_ui_map_is_found_by_its_name() {
        let mut m = Fake::default();
        let frame = frame_with(&mut m, "UI", 0x40_0000, 7);
        assert_eq!(map_list(&m, frame, "UI"), Ok((0x40_0000, 7)));
        let err = map_list(&m, frame, "Game").unwrap_err();
        assert!(err.contains("no \"Game\" map") && err.contains("\"UI\""), "{err}");
    }

    #[test]
    fn a_wrong_table_is_refused() {
        let mut m = Fake::default();
        let frame = frame_with(&mut m, "UI", 0x40_0000, 7);
        let f = m.blocks.get_mut(&frame).unwrap();
        put64(f, FRAME_LISTS + 8, 5); // 掩码不是 2^k - 1
        assert!(map_list(&m, frame, "UI").unwrap_err().contains("looks wrong"));
    }
}
