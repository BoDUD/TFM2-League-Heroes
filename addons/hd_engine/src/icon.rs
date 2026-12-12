//! 别的模组借游戏 SDK 截我们英雄的头像（2026-12-12，用户：「我们的英雄现在和大地图战前配置这里不兼容 你看露出来的
//! 不是头部 而是身体」，看了对照图以后：「我们做兼容吧」）。
//!
//! Rin 的召唤师峡谷大地图（创意工坊 3846260610）「战前配置」面板的阵容头像是 SDK 的 `set_champion_icon`
//! （`UiVtableV1` +0xb0）截的：48 x 48，倍数 4。游戏截头像的算法（0.8.0 的 EXE 里 0x2e3b390）：取英雄 idle 第一帧，
//! 窗口宽高 = 要的宽高 ÷ 倍数（游戏像素），窗口中心 = 帧中心 + 脸的偏移（champion_view 的 face）÷ 倍数。face 是按游戏
//! 自己用的 2 倍量的，传 4 倍时中心只挪了一半，往帧中心掉：原版英雄大头小人，掉一半还在脸上（头顶切掉一点）；我们的
//! 英雄四五头身，掉一半就到了胸口。face 不能改：游戏自己的头像都按 2 倍截，改了那些就歪了。
//!
//! 所以换掉界面表里那一格：要的是登记过的英雄（我们各个包的，主和客交来的都算）、倍数大于 2 时，改按 2 倍截——头和
//! 肩膀，和游戏自己的头像一样；帧窄得在 2 倍下填不满对方要的框时放大到正好填满，但不超过对方要的倍数。别的英雄、
//! 2 倍及以下的原样交给游戏。只换表里的格子，不改游戏的代码；在我们后面换这一格的 DLL 调用换之前的（我们的），接得上。
//! 在我们前面就被换掉的话认不出这张表（game_places::champion_icon_in），不换，日志写明。只有主（host）换，一个进程一次。

/// 游戏自己截头像用的倍数：champion_view 的 face 是按它量的。
pub const GAME_SCALE: f32 = 2.0;

/// 别的模组按 `asked` 倍要一个 `w` x `h` 的头像时，我们的英雄该按几倍截（None：照它要的）。`frame` 是游戏截的那一帧
/// （idle 第一帧）的宽高，游戏像素。大于 2 倍的改成 2 倍；帧比 2 倍的窗口窄 / 矮（填不满框）时放大到正好填满，
/// 不超过它要的倍数。
pub fn scale_for(asked: f32, w: f32, h: f32, frame: Option<(f32, f32)>) -> Option<f32> {
    if !(asked.is_finite() && w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 || asked <= GAME_SCALE + 1e-3 {
        return None; // 不合法的交给游戏去拒，2 倍及以下的不动
    }
    let fill = frame.filter(|&(fw, fh)| fw > 0.0 && fh > 0.0).map_or(GAME_SCALE, |(fw, fh)| (w / fw).max(h / fh));
    let to = fill.max(GAME_SCALE).min(asked);
    (asked - to > 1e-3).then_some(to)
}

#[cfg(windows)]
pub use hook::install_once;

#[cfg(windows)]
mod hook {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Mutex, Once};

    use super::{scale_for, GAME_SCALE};
    use crate::build::Build;
    use crate::{hd, wlog};

    /// SDK 的 `set_champion_icon`（mod-api-stable 的 host.rs）。
    type IconFn = unsafe extern "C" fn(
        state: *mut c_void,
        path: *const u8,
        path_len: usize,
        champion: *const u8,
        champion_len: usize,
        w: f32,
        h: f32,
        scale: f32,
    ) -> bool;

    /// 换之前那一格里的函数（游戏的）
    static ORIG: AtomicUsize = AtomicUsize::new(0);
    static ONCE: Once = Once::new();
    /// 改过倍数、写过日志的英雄（每个写一行）
    static SEEN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

    #[link(name = "kernel32")]
    extern "system" {
        fn VirtualProtect(addr: *mut c_void, size: usize, new: u32, old: *mut u32) -> i32;
    }

    /// 主装完资源查找的钩子以后调（lib.rs install）：找到界面表里头像那一格，换成 [`icon`]。
    pub fn install_once(b: &'static Build) {
        ONCE.call_once(|| {
            let t0 = std::time::Instant::now();
            let module = crate::module_base();
            let found = unsafe { game_places::Image::from_module(module) }
                .and_then(|img| game_places::champion_icon_in(&img, b.anim, b.sheet));
            let (slot, func) = match found {
                Ok(p) => p,
                Err(e) => {
                    wlog(format!("champion icons for other mods: left to the game ({e})"));
                    return;
                }
            };
            let at = module + slot;
            // 找的时候这一格指着游戏的函数；换之前再看一眼
            let now = unsafe { (*(at as *const AtomicUsize)).load(Ordering::Acquire) };
            if now != module + func {
                wlog(format!("champion icons for other mods: the slot {slot:#x} changed to {now:#x} meanwhile - left alone"));
                return;
            }
            ORIG.store(now, Ordering::Release);
            match unsafe { write_slot(at, icon as IconFn as usize) } {
                Ok(()) => wlog(format!(
                    "champion icons for other mods: the SDK's set_champion_icon {func:#x} (slot {slot:#x}) wrapped in \
                     {:.0} ms - our heroes asked for at more than {GAME_SCALE}x are cropped at {GAME_SCALE}x, the \
                     scale their face points are measured for",
                    t0.elapsed().as_secs_f64() * 1000.0
                )),
                Err(e) => wlog(format!("champion icons for other mods: the slot {slot:#x} not written ({e})")),
            }
        });
    }

    unsafe fn write_slot(slot: usize, value: usize) -> Result<(), String> {
        let mut old = 0u32;
        if VirtualProtect(slot as *mut c_void, 8, 0x04, &mut old) == 0 {
            return Err("VirtualProtect failed".into());
        }
        (*(slot as *const AtomicUsize)).store(value, Ordering::Release);
        let mut tmp = 0u32;
        VirtualProtect(slot as *mut c_void, 8, old, &mut tmp);
        Ok(())
    }

    /// 界面表里头像那一格换成的函数：我们的英雄改倍数（[`ours`]），然后照常调用换之前的那个。
    unsafe extern "C" fn icon(
        state: *mut c_void,
        path: *const u8,
        path_len: usize,
        champion: *const u8,
        champion_len: usize,
        w: f32,
        h: f32,
        scale: f32,
    ) -> bool {
        let orig = ORIG.load(Ordering::Acquire);
        if orig == 0 {
            return false;
        }
        let to = std::panic::catch_unwind(|| ours(champion, champion_len, w, h, scale)).ok().flatten();
        let orig: IconFn = std::mem::transmute(orig);
        orig(state, path, path_len, champion, champion_len, w, h, to.unwrap_or(scale))
    }

    /// `champion` 是登记过的英雄时它该按几倍截（[`scale_for`]），不改就是 None。
    fn ours(champion: *const u8, len: usize, w: f32, h: f32, asked: f32) -> Option<f32> {
        if champion.is_null() || len == 0 || len > 256 {
            return None;
        }
        let id = std::str::from_utf8(unsafe { std::slice::from_raw_parts(champion, len) }).ok()?;
        let hero = hd::heroes().get(id)?;
        // 游戏截的帧：查找交给它的 idle 是 hd_ 帧 ÷ shown（src/lookup.rs）
        let frame = hero.idle.map(|(fw, fh)| (fw / hero.shown(), fh / hero.shown()));
        let to = scale_for(asked, w, h, frame)?;
        if let Ok(mut seen) = SEEN.lock() {
            if !seen.contains(&hero.id) {
                seen.push(hero.id);
                let idle = frame.map_or("no hd_idle".to_string(), |(fw, fh)| format!("idle {fw:.1} x {fh:.1}"));
                wlog(format!("{id}: champion icon {w} x {h} asked for at {asked}x by another mod - cropped at {to}x ({idle})"));
            }
        }
        Some(to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(got: Option<f32>, want: f32) -> bool {
        got.is_some_and(|g| (g - want).abs() < 1e-4)
    }

    #[test]
    fn rins_roster_faces_are_cropped_at_the_games_scale() {
        // 战前配置：48 x 48，4 倍。亚托克斯 idle 26 x 58（游戏像素）：2 倍的 24 x 24 窗口填得满
        assert_eq!(scale_for(4.0, 48.0, 48.0, Some((26.0, 58.0))), Some(2.0));
        assert_eq!(scale_for(4.0, 48.0, 48.0, None), Some(2.0));
        // 亚菲利欧 idle 19.2 宽：2 倍的窗口比它宽，放大到 2.5 倍正好填满 48
        assert!(near(scale_for(4.0, 48.0, 48.0, Some((19.2, 63.6))), 2.5));
        assert!(near(scale_for(3.0, 48.0, 48.0, Some((19.2, 63.6))), 2.5));
        // 窄到要超过 4 倍才填得满：就按它要的 4 倍
        assert_eq!(scale_for(4.0, 48.0, 48.0, Some((9.6, 40.0))), None);
    }

    #[test]
    fn the_games_scale_and_below_and_bad_asks_are_left_alone() {
        for asked in [2.0, 1.5, 1.0, 0.5, 0.0, -4.0, f32::NAN, f32::INFINITY] {
            assert_eq!(scale_for(asked, 48.0, 48.0, Some((26.0, 58.0))), None, "{asked}");
        }
        assert_eq!(scale_for(4.0, 0.0, 48.0, Some((26.0, 58.0))), None);
        assert_eq!(scale_for(4.0, 48.0, f32::NAN, Some((26.0, 58.0))), None);
        // 帧的宽高读坏了：当没有，按 2 倍
        assert_eq!(scale_for(4.0, 48.0, 48.0, Some((0.0, 58.0))), Some(2.0));
    }
}
