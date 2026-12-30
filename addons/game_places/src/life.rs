//! 游戏的「剩余复活 tick」在玩家身上的哪里（2026-12-02 从 league_akshan、league_karthus 等处共用解码合成）。
//!
//! 稳定接口里没有改复活时间的函数（`player_respawn_time` 只读）。游戏每个阵亡玩家身上有一个「剩余复活 tick」，每 tick 减 1，
//! 减到 0 时游戏自己在泉水重新生成英雄；阿克尚的复活、卡尔萨斯的复活加速、Vesper 的复活都是把它改小。运行时读游戏
//! `player_respawn_time` / `player_is_alive` 两个接口的机器码，找出「取玩家」用世界虚表的哪个槽、玩家身上存活标记和剩余 tick
//! 在哪（**动态寻址**：游戏更新后偏移变了也能找到），两个接口交叉核对；对不上就是 None，调用方什么都不写。
//!
//! 两种写法：
//! - 0.6.4 到 0.7.4（[`decode`]）：每个接口自己做完——`dec rdx`，从 [rcx] / [rcx+8] 取世界的数据和虚表，`call [r8+槽]` 取玩家，
//!   剩余时间是 `cmp byte [rax+标记], 0` + `je` 落到 `mov rax, [rax+值]`，存活是 `movzx eax, byte [rax+标记]`。
//! - 0.8.0_beta1 起（[`decode_split`]，2026-12-02 反汇编：接口 0x143a0b210 / 0x143a09870）：接口只是外壳——`dec rdx`、
//!   `call 取玩家`（0x3a70b60：从 [rcx] / [rcx+8] 取世界、`call [r8+0x158]`），再 `jmp` 到按玩家读字段的小函数：存活
//!   `movzx eax, byte [rdx+0x918]`（0x3a71a80），剩余时间 `cmp dword [rdx+0x918], 1` + `jne` 落到 `mov rax, [rdx+0x920]`
//!   （0x3a71dd0）。槽还是 0x158，标记 +0x918、值 +0x920（0.7.x 是 +0x8b8 / +0x8c0）。[`decode_at`] 两种都认。
//! - 0.8.0 正式版（2026-12-09）：外壳和取玩家的函数一个字节都没变（外壳 0x3c268b0 / 0x3c24f20，取玩家 0x3bbeff0），只是
//!   玩家身上的两个字段又往后挪了：标记 +0x9d8、值 +0x9e0（读的小函数 0x3bc0260 / 0x3bbff10）。照样从机器码里读出来，不用改。
//! - 0.8.1（2026-12-30）：又回到 0.7 的单函数写法（0x3e43cd0 / 0x3e41d10），世界虚表槽从 +0x158 移到 +0x160，玩家字段照旧
//!   +0x9d8 / +0x9e0；[`decode`] 直接认出。

/// 从游戏的两个只读接口的机器码里读出来的布局。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LifeLayout {
    /// 世界虚表里“按编号取玩家”的槽（字节偏移）。
    pub getp: usize,
    /// 玩家身上存活标记的偏移（0 = 阵亡，1 = 存活）。
    pub tag: usize,
    /// 紧跟着的值：存活时是英雄实体编号，阵亡时是剩余复活 tick。
    pub val: usize,
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Scan {
    getp: Option<usize>,
    tag_cmp: Option<usize>,
    val: Option<usize>,
    tag_movzx: Option<usize>,
    dec_rdx: bool,
    load_data: bool,
    load_vt: bool,
}

/// ModRM 的位移（mod 01 = disp8，mod 10 = disp32；rm = 100 要 SIB，不认）：(reg, disp, 指令里 ModRM 之后的长度)。
fn modrm_disp(code: &[u8], at: usize) -> Option<(u8, usize, usize)> {
    let m = *code.get(at)?;
    let (md, reg, rm) = (m >> 6, (m >> 3) & 7, m & 7);
    if rm == 4 {
        return None;
    }
    match md {
        1 => Some((reg, *code.get(at + 1)? as i8 as isize as usize, 2)),
        2 => {
            let b = code.get(at + 1..at + 5)?;
            Some((reg, i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as isize as usize, 5))
        }
        _ => None,
    }
}

/// 扫一个函数开头的字节，认出：`dec rdx`、从 [rcx] / [rcx+8] 取世界数据和虚表、`call [reg+X]`（取玩家的槽）、
/// `cmp byte [reg+T],0` + `je` 落到 `mov r64,[reg+V]`（存活标记和值），`movzx r32, byte [reg+T]`（存活标记）。
fn scan(code: &[u8]) -> Scan {
    let mut s = Scan::default();
    let mut i = 0;
    while i + 3 < code.len() {
        let rex = (0x40..=0x4f).contains(&code[i]);
        let (w, op) = if rex { (code[i] & 8 != 0, i + 1) } else { (false, i) };
        let b = code[op];
        if rex && code[i] == 0x48 && b == 0xff && code.get(op + 1) == Some(&0xca) {
            s.dec_rdx = true;
        }
        if w && b == 0x8b {
            if let Some(&m) = code.get(op + 1) {
                // mov r64,[rcx] (mod 00, rm 001) / mov r64,[rcx+8] (mod 01, rm 001, disp8 8)
                if m >> 6 == 0 && m & 7 == 1 {
                    s.load_data = true;
                }
                if m >> 6 == 1 && m & 7 == 1 && code.get(op + 2) == Some(&8) {
                    s.load_vt = true;
                }
            }
        }
        if b == 0xff {
            if let Some((2, disp, _)) = modrm_disp(code, op + 1) {
                s.getp.get_or_insert(disp);
            }
        }
        if b == 0x80 && s.tag_cmp.is_none() {
            if let Some((7, disp, n)) = modrm_disp(code, op + 1) {
                let imm = op + 1 + n;
                if code.get(imm) == Some(&0) && code.get(imm + 1) == Some(&0x74) {
                    let target = imm + 3 + code[imm + 2] as usize;
                    // the je lands on mov r64,[reg+V]
                    if let Some(&r) = code.get(target) {
                        if (0x48..=0x4f).contains(&r) && code.get(target + 1) == Some(&0x8b) {
                            if let Some((_, v, _)) = modrm_disp(code, target + 2) {
                                s.tag_cmp = Some(disp);
                                s.val = Some(v);
                            }
                        }
                    }
                }
            }
        }
        if b == 0x0f && code.get(op + 1) == Some(&0xb6) && s.tag_movzx.is_none() {
            if let Some((_, disp, _)) = modrm_disp(code, op + 2) {
                s.tag_movzx = Some(disp);
            }
        }
        i += 1;
    }
    s
}

/// 布局的数要像样。
fn sane(l: LifeLayout) -> Option<LifeLayout> {
    (l.val == l.tag + 8 && l.getp % 8 == 0 && l.getp < 0x800 && l.tag < 0x10000).then_some(l)
}

/// 0.6.4 到 0.7.4：两个接口（剩余复活时间、是否存活）各自的机器码 -> 布局；交叉核对不过就 None。
pub fn decode(respawn_time: &[u8], is_alive: &[u8]) -> Option<LifeLayout> {
    let a = scan(respawn_time);
    let b = scan(is_alive);
    let (getp, tag, val) = (a.getp?, a.tag_cmp?, a.val?);
    let ok = a.dec_rdx && a.load_data && a.load_vt && b.dec_rdx && b.getp == Some(getp) && b.tag_movzx == Some(tag);
    if !ok {
        return None;
    }
    sane(LifeLayout { getp, tag, val })
}

/// 0.8.0 的剩余时间读法：`cmp dword [reg+T], 1`（`83 /7 ib`）+ `jne` 落到 `mov r64, [reg+V]` -> (T, V)。
fn respawn_reader(code: &[u8]) -> Option<(usize, usize)> {
    for i in 0..code.len() {
        if code[i] != 0x83 {
            continue;
        }
        let Some((7, tag, n)) = modrm_disp(code, i + 1) else { continue };
        let imm = i + 1 + n;
        if code.get(imm) != Some(&1) || code.get(imm + 1) != Some(&0x75) {
            continue;
        }
        let target = imm + 3 + *code.get(imm + 2)? as usize;
        let r = *code.get(target)?;
        if (0x48..=0x4f).contains(&r) && code.get(target + 1) == Some(&0x8b) {
            if let Some((_, val, _)) = modrm_disp(code, target + 2) {
                return Some((tag, val));
            }
        }
    }
    None
}

/// 0.8.0_beta1 起：取玩家的小函数（`get_player`）、按玩家读剩余时间的（`respawn_of`）、读存活的（`alive_of`）-> 布局。
pub fn decode_split(get_player: &[u8], respawn_of: &[u8], alive_of: &[u8]) -> Option<LifeLayout> {
    let g = scan(get_player);
    if !(g.load_data && g.load_vt) {
        return None;
    }
    let getp = g.getp?;
    let (tag, val) = respawn_reader(respawn_of)?;
    if scan(alive_of).tag_movzx != Some(tag) {
        return None;
    }
    sane(LifeLayout { getp, tag, val })
}

/// 0.8.0 的接口外壳：`dec rdx` 之后第一条 `call rel32` 和它之后第一条 `jmp rel32` 的目标（相对外壳开头的字节数）。
pub fn shell(code: &[u8]) -> Option<(isize, isize)> {
    let rel = |at: usize| code.get(at..at + 4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as isize);
    let dec = code.windows(3).position(|w| w == [0x48, 0xff, 0xca])? + 3;
    let call = dec + code.get(dec..)?.iter().position(|b| *b == 0xe8)?;
    let to = call as isize + 5 + rel(call + 1)?;
    let jmp = call + 5 + code.get(call + 5..)?.iter().position(|b| *b == 0xe9)?;
    Some((to, jmp as isize + 5 + rel(jmp + 1)?))
}

/// 跟过 jmp 跳板（E9 rel32 / EB rel8），最多 3 次。
///
/// # Safety
/// `f` must point into mapped code.
pub unsafe fn follow(mut f: *const u8) -> *const u8 {
    for _ in 0..3 {
        match *f {
            0xe9 => {
                let r = i32::from_le_bytes(std::ptr::read_unaligned(f.add(1) as *const [u8; 4]));
                f = f.offset(5 + r as isize);
            }
            0xeb => f = f.offset(2 + *(f.add(1) as *const i8) as isize),
            _ => break,
        }
    }
    f
}

/// 每个函数读这么多字节。
pub const SCAN_LEN: usize = 0x60;

/// 游戏的 `player_respawn_time`、`player_is_alive` 两个接口（进程里的地址）-> 布局：先按 0.7 以前的写法认，认不出再按
/// 0.8.0 的外壳（两个外壳调同一个取玩家的函数）认。
///
/// # Safety
/// Both must be the host's functions (mapped code).
pub unsafe fn decode_at(respawn_time: usize, is_alive: usize) -> Option<LifeLayout> {
    let code = |p: *const u8| std::slice::from_raw_parts(p, SCAN_LEN);
    let (frt, fal) = (follow(respawn_time as *const u8), follow(is_alive as *const u8));
    if let Some(l) = decode(code(frt), code(fal)) {
        return Some(l);
    }
    let (call_rt, jmp_rt) = shell(code(frt))?;
    let (call_al, jmp_al) = shell(code(fal))?;
    let helper = frt.offset(call_rt);
    if helper != fal.offset(call_al) {
        return None;
    }
    decode_split(code(follow(helper)), code(follow(frt.offset(jmp_rt))), code(follow(fal.offset(jmp_al))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        let mut v: Vec<u8> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect();
        v.resize(SCAN_LEN, 0xcc);
        v
    }

    // TeamfightManager2.exe 0.6.4 (87,228,416 bytes, 2026-10-14): player_respawn_time 0x142e23260, player_is_alive 0x142e214b0
    const RESPAWN_TIME: &str = "554883ec30488d6c243048c745f8feffffff4885d2742348ffca488b014c8b41084889c141ff9058010000904885c0740980b89808000000740831c04883c4305dc3488b80a00800004883c4305dc3";
    const IS_ALIVE: &str = "554883ec30488d6c243048c745f8feffffff4885d2742748ffca488b014c8b41084889c141ff9058010000904885c0740d0fb680980800004883c4305dc3";

    // 0.6.5 (87,009,792 bytes, 2026-10-21): player_respawn_time 0x142d693d0, player_is_alive 0x142d67640 - the same code,
    // the player's life fields 0x20 further on
    const RESPAWN_TIME_065: &str = "554883ec30488d6c243048c745f8feffffff4885d2742348ffca488b014c8b41084889c141ff9058010000904885c0740980b8b808000000740831c04883c4305dc3488b80c00800004883c4305dc3";
    const IS_ALIVE_065: &str = "554883ec30488d6c243048c745f8feffffff4885d2742748ffca488b014c8b41084889c141ff9058010000904885c0740d0fb680b80800004883c4305dc3";

    // 0.7.1 (94,043,136 bytes, 2026-11-04): player_respawn_time 0x143498fe0, player_is_alive 0x143497240 - 0.6.5's code
    // and fields again (the 0.7.0 compiler's build). 0.7.2 at 0x143555970 / 0x143553a90, 0.7.3 at 0x1435192a0 /
    // 0x1435173c0, 0.7.4 at 0x143511110 / 0x14350f230: these bytes again (each found once in .text)
    const RESPAWN_TIME_071: &str = "554883ec30488d6c243048c745f8feffffff4885d2742348ffca488b014c8b41084889c141ff9058010000904885c0740980b8b808000000740831c04883c4305dc3488b80c00800004883c4305dc3";
    const IS_ALIVE_071: &str = "554883ec30488d6c243048c745f8feffffff4885d2742748ffca488b014c8b41084889c141ff9058010000904885c0740d0fb680b80800004883c4305dc331c04883c4305dc3";

    // 0.8.0_beta1 (101,949,952 bytes, 2026-12-02): the two shells (player_respawn_time 0x143a0b210, player_is_alive
    // 0x143a09870), the get_player helper both call (0x143a70b60) and the field readers they jump to (0x143a71dd0 /
    // 0x143a71a80)
    const SHELL_RT_080: &str = "564883ec204885d274204889ce48ffcae83b5906004885c074104889f14889c24883c4205ee9966b060031c04883c4205ec3";
    const SHELL_AL_080: &str = "564883ec204885d274204889ce48ffcae8db7206004885c074104889f14889c24883c4205ee9e681060031c04883c4205ec3";
    const GET_PLAYER_080: &str = "554883ec30488d6c243048c745f8feffffff488b014c8b41084889c141ff9058010000904883c4305dc3";
    const RESPAWN_OF_080: &str = "4885d2740983ba1809000001750331c0c3488b8220090000c3";
    const ALIVE_OF_080: &str = "4885d274080fb68218090000c331c0c3";
    // 0.8.0 (103,913,984 bytes, 2026-12-09): the shells (player_respawn_time 0x143c268b0, player_is_alive 0x143c24f20),
    // get_player 0x143bbeff0 (beta1's bytes), the readers 0x143bc0260 / 0x143bbff10
    const SHELL_RT_080R: &str = "564883ec204885d274204889ce48ffcae82b87f9ff4885c074104889f14889c24883c4205ee98699f9ff31c04883c4205ec3";
    const SHELL_AL_080R: &str = "564883ec204885d274204889ce48ffcae8bba0f9ff4885c074104889f14889c24883c4205ee9c6aff9ff31c04883c4205ec3";
    const RESPAWN_OF_080R: &str = "4885d2740983bad809000001750331c0c3488b82e0090000c3";
    const ALIVE_OF_080R: &str = "4885d274080fb682d8090000c331c0c3";

    // 0.8.1 (106,362,880 bytes, 2026-12-30): back to inline getters (player_respawn_time 0x143e43cd0, player_is_alive
    // 0x143e41d10), get_player slot moved +0x158 -> +0x160, life fields stayed +0x9d8 / +0x9e0
    const RESPAWN_TIME_081: &str = "554883ec30488d6c243048c745f8feffffff4885d2742348ffca488b014c8b41084889c141ff9060010000904885c0740980b8d809000000740831c04883c4305dc3488b80e00900004883c4305dc3";
    const IS_ALIVE_081: &str = "554883ec30488d6c243048c745f8feffffff4885d2742748ffca488b014c8b41084889c141ff9060010000904885c0740d0fb680d80900004883c4305dc331c04883c4305dc3";

    #[test]
    fn decodes_the_games_getters() {
        assert_eq!(decode(&hex(RESPAWN_TIME), &hex(IS_ALIVE)), Some(LifeLayout { getp: 0x158, tag: 0x898, val: 0x8a0 }));
        assert_eq!(decode(&hex(RESPAWN_TIME_065), &hex(IS_ALIVE_065)), Some(LifeLayout { getp: 0x158, tag: 0x8b8, val: 0x8c0 }));
        assert_eq!(decode(&hex(RESPAWN_TIME_071), &hex(IS_ALIVE_071)), Some(LifeLayout { getp: 0x158, tag: 0x8b8, val: 0x8c0 }));
        assert_eq!(decode(&hex(RESPAWN_TIME_081), &hex(IS_ALIVE_081)), Some(LifeLayout { getp: 0x160, tag: 0x9d8, val: 0x9e0 }));
        // one build's getter with the other's: refused, nothing written
        assert!(decode(&hex(RESPAWN_TIME_065), &hex(IS_ALIVE)).is_none());
        assert!(decode(&hex(RESPAWN_TIME_081), &hex(IS_ALIVE_071)).is_none());
    }

    #[test]
    fn refuses_mismatched_code() {
        // is_alive reading another field
        let other = IS_ALIVE.replace("0fb6809808", "0fb680a008");
        assert!(decode(&hex(RESPAWN_TIME), &hex(&other)).is_none());
        // a different getter slot in one of them
        let slot = IS_ALIVE.replace("41ff9058010000", "41ff9060010000");
        assert!(decode(&hex(RESPAWN_TIME), &hex(&slot)).is_none());
        // nothing recognisable
        assert!(decode(&hex("c3"), &hex("c3")).is_none());
    }

    #[test]
    fn decodes_with_other_registers_and_disp8() {
        // cmp byte [rdx+0x40],0 ; je -> mov rcx,[rdx+0x48]; is_alive movzx eax, byte [rdx+0x40]
        let rt = "4885d2741e48ffca488b014c8b41084889c141ff5040904885c0740a807a4000740331c0c3488b4a48c3";
        let al = "4885d2741e48ffca488b014c8b41084889c141ff5040904885c074040fb64240c3";
        assert_eq!(decode(&hex(rt), &hex(al)), Some(LifeLayout { getp: 0x40, tag: 0x40, val: 0x48 }));
    }

    #[test]
    fn the_0_8_0_shells_are_followed() {
        // the old reading sees nothing in the shells
        assert_eq!(decode(&hex(SHELL_RT_080), &hex(SHELL_AL_080)), None);
        // the shells call the same helper (0x3a70b60) and jump to their readers
        let (rt, al) = (shell(&hex(SHELL_RT_080)).unwrap(), shell(&hex(SHELL_AL_080)).unwrap());
        assert_eq!((0x3a0b210 + rt.0, 0x3a0b210 + rt.1), (0x3a70b60, 0x3a71dd0));
        assert_eq!((0x3a09870 + al.0, 0x3a09870 + al.1), (0x3a70b60, 0x3a71a80));
        assert_eq!(decode_split(&hex(GET_PLAYER_080), &hex(RESPAWN_OF_080), &hex(ALIVE_OF_080)),
                   Some(LifeLayout { getp: 0x158, tag: 0x918, val: 0x920 }));
    }

    #[test]
    fn the_0_8_0_release_fields_are_read_where_they_moved() {
        assert_eq!(decode(&hex(SHELL_RT_080R), &hex(SHELL_AL_080R)), None);
        let (rt, al) = (shell(&hex(SHELL_RT_080R)).unwrap(), shell(&hex(SHELL_AL_080R)).unwrap());
        assert_eq!((0x3c268b0 + rt.0, 0x3c268b0 + rt.1), (0x3bbeff0, 0x3bc0260));
        assert_eq!((0x3c24f20 + al.0, 0x3c24f20 + al.1), (0x3bbeff0, 0x3bbff10));
        assert_eq!(decode_split(&hex(GET_PLAYER_080), &hex(RESPAWN_OF_080R), &hex(ALIVE_OF_080R)),
                   Some(LifeLayout { getp: 0x158, tag: 0x9d8, val: 0x9e0 }));
        // beta1 的读法配正式版的另一个：对不上，不认
        assert_eq!(decode_split(&hex(GET_PLAYER_080), &hex(RESPAWN_OF_080), &hex(ALIVE_OF_080R)), None);
    }

    #[test]
    fn the_0_8_0_reading_refuses_what_does_not_agree() {
        // the alive reader on another field
        assert_eq!(decode_split(&hex(GET_PLAYER_080), &hex(RESPAWN_OF_080), &hex(&ALIVE_OF_080.replace("18090000", "10090000"))), None);
        // the value not right after the tag
        assert_eq!(decode_split(&hex(GET_PLAYER_080), &hex(&RESPAWN_OF_080.replace("20090000", "28090000")), &hex(ALIVE_OF_080)), None);
        // a helper that does not take the world from [rcx] / [rcx+8]
        assert_eq!(decode_split(&hex(&GET_PLAYER_080.replace("488b014c8b4108", "488b024c8b4210")), &hex(RESPAWN_OF_080), &hex(ALIVE_OF_080)), None);
        // the respawn reader testing for another value than alive (1)
        assert_eq!(decode_split(&hex(GET_PLAYER_080), &hex(&RESPAWN_OF_080.replace("18090000017503", "18090000027503")), &hex(ALIVE_OF_080)), None);
        assert_eq!(shell(&hex("c3")), None);
    }
}
