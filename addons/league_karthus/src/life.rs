//! 游戏的剩余复活 tick（照 league_akshan 的动态寻址，两边一起改）：稳定接口里没有改复活时间的函数（`player_respawn_time`
//! 只读）。游戏每个阵亡玩家身上有一个「剩余复活 tick」，每 tick 减 1，减到 0 时游戏自己在泉水重新生成英雄。运行时读游戏的
//! `player_respawn_time` / `player_is_alive` 两个函数的机器码，找出「取玩家」的虚表槽、存活标记和剩余 tick 的偏移
//! （`game_places::life`，**动态寻址**：游戏更新后偏移变了也能找到），交叉核对两个函数一致；写之前还要求「阵亡、读到的值等于游戏
//! 接口读到的值、≥ 1」，只往小改、绝不写 0（0 减 1 会变成永远不复活）。任何一步对不上就不写，只记日志：最坏只是不生效。
//! 只读的模拟（游戏给画面、回放的那几份）不写。

use std::sync::Mutex;

use mod_api_stable::*;

use super::wlog;

// ===================== 动态寻址：游戏的剩余复活 tick =====================

// 从游戏两个只读接口的机器码读布局：game_places::life（0.7 以前和 0.8.0 起的两种写法都认，三处共用）。
pub use game_places::life::LifeLayout;

/// 解码结果按两个函数的地址缓存（地址变了 = 换了游戏，重新解码）；None = 对不上，不写。
static LAYOUT: Mutex<Option<(usize, usize, Option<LifeLayout>)>> = Mutex::new(None);

const _: () = assert!(std::mem::size_of::<StableSim<'static>>() == std::mem::size_of::<*mut SimCtxV1>());

/// StableSim 里唯一的字段就是 SimCtxV1 指针（大小核对过）。
fn raw_ctx(sim: &StableSim<'_>) -> *mut SimCtxV1 {
    unsafe { *(sim as *const StableSim<'_> as *const *mut SimCtxV1) }
}

fn layout(sim: &StableSim<'_>) -> Option<LifeLayout> {
    let ctx = raw_ctx(sim);
    if ctx.is_null() {
        return None;
    }
    let vt = unsafe { (*ctx).sim };
    if vt.is_null() {
        return None;
    }
    let rt = unsafe { (*vt).player_respawn_time }? as usize;
    let al = unsafe { (*vt).player_is_alive }? as usize;
    let mut cache = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((a, b, l)) = *cache {
        if a == rt && b == al {
            return l;
        }
    }
    let l = unsafe { game_places::life::decode_at(rt, al) };
    match l {
        Some(l) => wlog(format!(
            "LAYOUT found: get_player slot +0x{:x}, life tag +0x{:x}, remaining ticks +0x{:x} (respawn_time 0x{rt:x}, is_alive 0x{al:x})",
            l.getp, l.tag, l.val
        )),
        None => wlog(format!(
            "LAYOUT NOT FOUND in respawn_time 0x{rt:x} / is_alive 0x{al:x}: the game changed, the respawn is not cut (nothing is written)"
        )),
    }
    *cache = Some((rt, al, l));
    l
}

type GetPlayer = unsafe extern "C" fn(*mut std::ffi::c_void, usize) -> *mut u8;

/// 把一个阵亡玩家的剩余复活 tick 改小到 `ticks`（至少 1）。所有核对都过了才写，写完用游戏接口读回核对。
pub fn shorten_respawn(sim: &StableSim<'_>, player: usize, ticks: u64) -> Result<(u64, u64), &'static str> {
    let l = layout(sim).ok_or("no layout")?;
    let p = sim.get_player(player).ok_or("no such player")?;
    if p.is_alive() {
        return Err("alive");
    }
    let api = p.respawn_time() as u64;
    let ctx = raw_ctx(sim);
    unsafe {
        let st = (*ctx).state as *const usize;
        if st.is_null() {
            return Err("no state");
        }
        if *(st as *const u8).add(0x18) != 0 {
            return Err("read-only simulation");
        }
        let (world, wvt) = (*st, *st.add(1));
        if world == 0 || wvt == 0 {
            return Err("no world");
        }
        let slot = *((wvt + l.getp) as *const usize);
        if slot == 0 {
            return Err("no get_player");
        }
        let getp: GetPlayer = std::mem::transmute(slot);
        let pp = getp(world as *mut std::ffi::c_void, player);
        if pp.is_null() {
            return Err("player not found");
        }
        let tag = std::ptr::read_unaligned(pp.add(l.tag) as *const u64);
        let cur = std::ptr::read_unaligned(pp.add(l.val) as *const u64);
        if tag != 0 {
            return Err("not dead in memory");
        }
        if cur != api || cur == 0 {
            return Err("memory and the game disagree");
        }
        let new = cur.min(ticks.max(1));
        if new < cur {
            std::ptr::write_unaligned(pp.add(l.val) as *mut u64, new);
        }
        if p.respawn_time() as u64 != new {
            return Err("read back differs");
        }
        Ok((cur, new))
    }
}
