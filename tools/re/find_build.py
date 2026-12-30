#!/usr/bin/env python3
"""Find league.dll's places in a new game build and print the `Build` for addons/hd_engine/src/build.rs.

    python -I tools/re/find_build.py [--exe <TeamfightManager2.exe>] [--out build.rs.txt]

league.dll (PPU dense frames) and the whole-body add-ons (league_kayn_form, league_viego_soul, league_nidalee
view.rs) patch fixed places of the game EXE. A game update moves them (0.6.3 -> 0.6.4 moved all of them; the
structures they read stayed). This tool starts from the build build.rs lists - its fingerprints and the layout
of its call sites - and finds every place again in the new EXE, the way 0.6.4 was found by hand (2026-10-14):

1. the anim / sheet lookups: the 128-byte head of the old anim lookup with every call / rip-relative
   displacement wildcarded (33 monomorphized HashMap<String, _>::get share it), each calling the hash (the old
   hash's head, wildcarded) at the old offset;
2. which candidate is the anim lookup: the one called by a function laid out like the old battlefield frame
   lookup (the call, then the two size asks at the old distances, the same bytes); the sheet lookup is the other
   candidate that function calls;
3. the body draw: the caller of that frame lookup holding the four size asks of the old body draw at the old
   spacing (0.8.0: each within NEAR bytes); the entity render: the caller of the body draw that reads the
   scale right after (`movss xmm, [reg+0x1b4]`; 0.8.0's layout +0x274, display_layout);
   grow_one of the draw commands: called by the body draw, `mov qword [rsp+0x28], 0xd0` inside;
4. the display handler: the old handler's 48-byte head; its slot: the .rdata qword pointing at it;
5. the UI drawers (encyclopedia, pick slot, BP grid, pick moment, scoreboard portraits): every caller of the anim
   lookup with a sheet lookup after it, scored by how close the first four indirect calls after that sheet lookup (its
   size asks) sit to the old drawer's spacing - this step is a heuristic, the table it prints (best and second best)
   is for a human to confirm (`--drawer <k>=<call rva>` decides a drawer);
6. the UI sheets' places (src/ui.rs): each drawer's own sheet lookup, the draw command made from a name, the image
   node's setter and the UV setter (whichever the encyclopedia and the pick slot call); 7. the view node draw
   (src/view.rs effect_detour) among the body draw's callees; the two projectile renders (src/view.rs proj_detour) by
   their vtables: the type name `derive(Debug)` prints, its Debug::fmt, the `dyn ProjectileViewSystem` vtable holding
   that fmt, and in it the slot that draws a sprite (anim table + sheet) and returns a Vec (render_by_vtable);
8. the hooks' assumptions asserted on the new EXE (the prologue the hooks move - the 12 bytes of pushes, or whole
   instructions covering them, prologue_len -, the slot pointing at the handler, the scale read, 0xd0-byte commands).

0.6.5 -> 0.7.0 (2026-10-28) was the first update built by another compiler: no lookup head in common (step 1 then takes
the lookups by their shape), the body draw's size asks through other registers (step 3 by their spacing alone), the
scale read through r12 (a SIB form), the scale / restore command tags moved by one (read from the entity render), the
draw command made from a name pushing one register more (its prologue is decoded, not compared).

0.7.1 -> 0.7.2 (2026-11-11), the same compiler: the image node's setter was INLINED into the encyclopedia / face icons
and the pick slot (game-view/src/ui/champion_info_ui.rs, 0x2684090 / 0x267ed60): after their size asks they copy the
name they looked up straight into the node's Strings - no function is called with it, so step 6 finds no sink for them
and lists them in `ui_inline` (src/ui.rs renames the name where it stands). Their size asks sit closer together than
0.7.1's (the spacing scores 249 and 51: look-alikes first), so they are given: `--drawer 0=0x268415f --drawer
1=0x267ee32`. The first 0.7.2 table (league.dll 0.9.31, PR #744) took two other functions for them - 0x2939100 /
0x2935ba0, which build a sprite command and call the UV setter 0x1c9570, the only candidates that matched a sink at
all - and the game never drew a hero through those in the user's matches, while the real two drew from the battle
sheets (the BP screen lagged again). Lesson: a drawer is confirmed by the game's own log (league.log `lookup anim from
rva …` / `texture … asked from rva …` on the screens it draws), not by having a sink. Step 5 takes a drawer's size
asks as the first four indirect calls after its first sheet lookup.

0.7.2 -> 0.7.3 (2026-11-18), the same compiler: the encyclopedia / face icons and the pick slot are 0.7.1's code again
(0x21309f0 / 0x212bbd0: the sheet lookup right after the anim lookup, the four size asks at 0.7.1's spacing exactly, the
name handed to the image node's setter 0x2e89360). Step 5, scoring against 0.7.2's spacing, put a battlefield drawer first
for the encyclopedia (0x31946cb, game-view/src/view/entity/dual_blader.rs), so they are given: `--drawer 0=0x2130abc
--drawer 1=0x212bc95`. Step 6 looks for a sink the newest listed build does without (0.7.2 had no image node's setter) by
the head of the newest older build that lists one (0.7.1's 0x2729d90).

0.7.3 -> 0.7.4 (2026-11-25), the same compiler: every place found from 0.7.3's table as it stands, no --drawer (all five
UI drawers at 0.7.3's spacing exactly, score 0, nothing close), the image node's setter by 0.7.3's head (0x2e89360 ->
0x296b740). game_places with the signatures generated from 0.7.3 finds the same places at run time.

0.8.0_beta1 -> 0.8.0（2026-12-09，同一个编译器）：按 beta1 的表全找到了，不用 --drawer。图鉴、BP 格、定位时刻间距 0 分；
选人位 4 分、第二名 5 分分不开，但选中的 0x2e3b390 和图鉴一样「取动画 -> 取图 -> 设图片节点」、就在图鉴前面 0x5040 字节
（beta1 是 0x5200），第二名不设图片节点；计分板头像 2 分，照旧在实体渲染里。弹道的两个绘制按开头相似度 0.92 / 0.91（下一名
0.58 / 0.61），都读弹道表 +0x1c0。显示世界里实体表整个往后挪了 0x18（元素数 +0x190 -> +0x1a8），实体值没变：display_layout
现在按每格大小定布局、表的位置从显示函数里读（要同时看到取控制字节指针和掩码的两条 mov，见 game_places/src/hook.rs display_of）。

0.8.0 的弹道绘制（2026-12-10，用户：「金克丝 剑魔 什么的都变大了」「我说的技能特效变大」）：按开头相似度认出来的 Animated
弹道绘制 0x29baa60 是错的，它是 bomber_ult.rs 里一个长得一样的 render；真的在 0x268d510（302 字节：5 个 push、sub rsp
0x40、mov rsi, rcx，画图交给 animated.rs:114 的公用函数），老开头对不上，league.dll 0.9.142 到 0.9.152 在 0.8.0 下一张弹道图
都没缩。第 8 步现在按 vtable 认两个 render：类型名 "AnimatedProjectileSystem" / "ThreePhaseProjectileSystem" 被它的
Debug::fmt lea 到，fmt 在 dyn ProjectileViewSystem 表的第 4 槽，render 是表里那个开头能搬、自己或经一层调用查动画表和贴图、
写出空 Vec {0, 8, 0} 的槽（第 9 槽；ThreePhase 的正是一直在用的 0x2691f30）。开头匹配只作后备，两者不一致时打印出来。

Then a match in game confirms it: league.log `game build: <name>`, the "lookup anim from rva" / "texture width
asked from rva" lines of every screen. The structures (display world table, entity value fields, draw command
layout) are NOT re-derived here: check them as build.rs's header describes when the code around them changes.

Since 2026-10-20 league.dll and the add-ons first try the same steps at run time (addons/game_places, patterns from
tools/re/make_sigs.py); this tool is for when they fail - after updating build.rs, run make_sigs.py again.
Needs `pip install capstone pefile`. Reads the EXE only; writes nothing unless --out.
"""
import argparse
import bisect
import hashlib
import os
import re
import struct
import sys

try:
    import capstone
    import pefile
except ImportError:
    sys.exit("needs: pip install capstone pefile")

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BUILD_RS = os.path.join(ROOT, "addons", "hd_engine", "src", "build.rs")
GAME = r"D:/steam/steamapps/common/Teamfight Manager2/TeamfightManager2.exe"
PROLOGUE = bytes([0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53])
UI_NAMES = ["encyclopedia / face icons", "pick slot", "BP grid", "pick moment", "scoreboard portraits"]
X86 = capstone.x86


# ---- the build build.rs lists ----------------------------------------------------------------------------------

def old_build(path=BUILD_RS):
    src = open(path, encoding="utf-8").read()
    body = src[src.index("pub static BUILDS"):]
    # the first build listed (the newest; the list may go on with older ones: `}, Build {`)
    ends = [i for i in (body.find("}, Build {"), body.find("}];")) if i >= 0]
    body = body[:min(ends)]

    def num(field):
        m = re.search(rf"\b{field}: (0x[0-9a-f]+|0),", body)
        if m is None and field == "cmd_uv":
            return 0  # builds listed before 0.7.2 may lack it
        return int(m.group(1), 16)

    def nums(field):
        m = re.search(rf"\b{field}: &\[([^\]]*)\]", body)
        return [int(x, 16) for x in re.findall(r"0x[0-9a-f]+", m.group(1))]

    sigs = []
    for m in re.finditer(r"\((0x[0-9a-f]+),\s*&\[([^\]]*)\]\)", body[body.index("sigs: &["):]):
        sigs.append((int(m.group(1), 16), bytes(int(x, 16) for x in re.findall(r"0x([0-9a-f]{2})", m.group(2)))))
    b = {k: num(k) for k in ("anim", "sheet", "hash", "display_fn", "display_slot", "body_draw", "cmd_grow",
                               "cmd_by_name", "node_image", "cmd_uv", "effect_draw")}
    # the projectile pictures' renders (2026-11-09, the effects PPU): 0 in a build listed before them
    for k in ("proj_render", "proj_render3"):
        m = re.search(rf"\b{k}: (0x[0-9a-f]+|0),", body)
        b[k] = int(m.group(1), 16) if m and m.group(1) != "0" else 0
    b.update({k: nums(k) for k in ("battle_anim_ret", "battle_size_ret", "ui_anim_ret", "ui_size_ret")})
    b["name"] = re.search(r'name: "([^"]*)"', body).group(1)
    b["sigs"] = dict(sigs)
    # a sink the newest build does without - 0.7.2 inlined the image node's setter into the encyclopedia and the pick
    # slot, 0.7.3 calls it again (0x2e89360): its head from the newest older build that lists one, for step 6
    b["older"] = {}
    rest = src[src.index("pub static BUILDS"):]
    rest = rest[:rest.index("}];")].split("}, Build {")[1:]
    for field in ("node_image", "cmd_uv"):
        if b[field]:
            continue
        for chunk in rest:
            m = re.search(rf"\b{field}: (0x[0-9a-f]+),", chunk)
            h = m and re.search(rf"\({m.group(1)},\s*&\[([^\]]*)\]\)", chunk[chunk.index("sigs: &["):])
            if h:
                head = bytes(int(x, 16) for x in re.findall(r"0x([0-9a-f]{2})", h.group(1)))
                b["older"][field] = (int(m.group(1), 16), head, re.search(r'name: "([^"]*)"', chunk).group(1))
                break
    return b


# ---- the EXE -----------------------------------------------------------------------------------------------------

class Exe:
    def __init__(self, path):
        self.data = open(path, "rb").read()
        pe = pefile.PE(data=self.data, fast_load=True)
        self.base = pe.OPTIONAL_HEADER.ImageBase
        self.secs = {s.Name.rstrip(b"\0").decode(): (s.VirtualAddress, s.Misc_VirtualSize, s.PointerToRawData,
                                                      s.SizeOfRawData) for s in pe.sections}
        va, vs, ro, rs = self.secs[".text"]
        self.text_rva, self.text = va, self.data[ro:ro + min(vs, rs)]
        self.md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
        self.md.detail = True
        va, vs, ro, rs = self.secs[".pdata"]
        raw = self.data[ro:ro + vs]
        self.funcs = sorted((b, e) for b, e, _ in struct.iter_unpack("<III", raw[:len(raw) // 12 * 12]) if b)
        self._calls = None

    def read(self, rva, n):
        for va, vs, ro, rs in self.secs.values():
            if va <= rva < va + max(vs, rs):
                return self.data[ro + rva - va:ro + rva - va + n]
        return None

    def ins(self, rva):
        return next(self.md.disasm(self.read(rva, 16), rva, 1))

    def func_of(self, rva):
        i = bisect.bisect_right(self.funcs, (rva, 1 << 40)) - 1
        return self.funcs[i] if i >= 0 and self.funcs[i][0] <= rva < self.funcs[i][1] else None

    def find(self, pattern):
        return [self.text_rva + m.start() for m in re.finditer(pattern, self.text, re.DOTALL)]

    def calls_to(self, target):
        if self._calls is None:
            self._calls = {}
            t = self.text
            for m in re.finditer(b"\xe8", t):
                i = m.start()
                if i + 5 <= len(t):
                    tgt = self.text_rva + i + 5 + struct.unpack_from("<i", t, i + 1)[0]
                    self._calls.setdefault(tgt, []).append(self.text_rva + i)
        return self._calls.get(target, [])

    def call_target(self, rva):
        b = self.read(rva, 5)
        return rva + 5 + struct.unpack_from("<i", b, 1)[0] if b and b[0] == 0xE8 else None


def wildcard(code, rva):
    """A regex for `code` (read at `rva` in some build) with calls / jumps out of it and rip displacements wildcarded."""
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
    md.detail = True
    mask = [False] * len(code)
    for i in md.disasm(code, rva):
        o = i.address - rva
        for op in i.operands:
            if op.type == X86.X86_OP_MEM and op.mem.base == X86.X86_REG_RIP:
                for k in range(i.disp_offset, i.disp_offset + 4):  # rip-relative is disp32 (capstone's size lies)
                    mask[o + k] = True
        if (i.group(capstone.CS_GRP_JUMP) or i.group(capstone.CS_GRP_CALL)) and i.operands \
                and i.operands[0].type == X86.X86_OP_IMM and not rva <= i.operands[0].imm < rva + len(code):
            for k in range(i.imm_offset, i.imm_offset + i.imm_size):
                mask[o + k] = True
    return b"".join(b"." if m else re.escape(bytes([c])) for c, m in zip(code, mask))


def one(what, cands):
    if len(cands) != 1:
        sys.exit(f"{what}: {len(cands)} candidates {[hex(c) if isinstance(c, int) else c for c in cands[:12]]}")
    return cands[0]


def call_targets(e, f, n):
    """The `call rel32` targets in the first `n` bytes of `f`, in order (a byte scan: only for short heads)."""
    out, a = [], f
    while a < f + n:
        t = e.call_target(a)
        if t is not None and e.func_of(t) and e.func_of(t)[0] == t:
            out.append(t)
            a += 5
        else:
            a += 1
    return out


def shaped_lookups(e, hashes):
    """The HashMap<String, _>::get heads by their shape alone (0.7.0, a newer compiler: the listed head's bytes are
    gone): the 12-byte prologue and `sub rsp, imm32`, a call building the key, then a call of one of `hashes`, both in
    the first 0x90 bytes."""
    out = []
    for f, _ in e.funcs:
        if e.read(f, 15) != PROLOGUE + b"\x48\x81\xec":
            continue
        calls = call_targets(e, f, 0x90)
        if len(calls) >= 2 and calls[1] in hashes:
            out.append(f)
    return out


# how far each of the body draw's size asks may sit from where the old spacing puts it (0.8.0_beta1: one byte)
NEAR = 3
# the entity's draw scale in each display layout (game_places/src/hook.rs SCALE)
SCALE_AT = {"0.7": 0x1B4, "0.8.0": 0x274}


def display_layout(e, f):
    """The display handler's layout and where its entity table is (game_places/src/hook.rs display_of): `cmp qword
    [r8+items], 0` and the entry size of `imul r, r, size` followed by a `-size` displacement (the key compare).
    0.7: +0x150 / 0x1d0, or neither found. 0.8.0: entries of 0x298 bytes, and the same code reads the table's control
    bytes and mask 0x18 / 0x10 before its item count (`mov r64, [r8+items-0x18]` / `[r8+items-0x10]`): beta1 +0x190,
    the release +0x1a8. Returns (layout, item count offset)."""
    code = e.read(f, 0x200)
    items = elem = None
    for i in range(len(code) - 8):
        if items is None and code[i:i + 3] == bytes([0x49, 0x83, 0xB8]) and code[i + 7] == 0:
            items = struct.unpack_from("<I", code, i + 3)[0]
        if elem is None and 0x48 <= code[i] <= 0x4F and code[i + 1] == 0x69 and code[i + 2] >> 6 == 3:
            imm = struct.unpack_from("<I", code, i + 3)[0]
            if 0 < imm < 0x10000 and struct.pack("<i", -imm) in code[i + 7:i + 7 + 20]:
                elem = imm

    def loads(at):
        # mov r64, [r8+disp32]: REX.W with B (r8), 8b, ModRM mod 10 rm 000
        return any(code[i] & 0xFB == 0x49 and code[i + 1] == 0x8B and code[i + 2] & 0xC7 == 0x80
                   and struct.unpack_from("<I", code, i + 3)[0] == at for i in range(len(code) - 7))
    if elem == 0x298 and items is not None and items >= 0x18 and loads(items - 0x18) and loads(items - 0x10):
        return "0.8.0", items
    if items in (0x150, None) and elem in (0x1D0, None):
        return "0.7", 0x150
    sys.exit(f"the display handler {f:#x}: unknown layout (items +{items}, entries of {elem} bytes)")


def is_call_reg(e, rva):
    """`call r64` (ff d0..d7 but d4, or 41 ff d0..d7) at `rva`: a size ask through a register holding a vtable entry."""
    b = e.read(rva, 3) or b""
    return (len(b) >= 2 and b[0] == 0xFF and 0xD0 <= b[1] <= 0xD7 and b[1] != 0xD4) or \
        (len(b) == 3 and b[0] == 0x41 and b[1] == 0xFF and 0xD0 <= b[2] <= 0xD7)


def prologue_len(code):
    """The length of a push / `sub rsp` prologue at the start of `code` once it covers the 12 bytes a hook overwrites
    (push r64: 50..57 or 41 50..57; sub rsp, imm8 / imm32: 48 83 ec ib / 48 81 ec id; movabs r64, imm64: 48 / 49
    b8..bf, 0.7.2's UV setter; mov r64, r64 between registers: 48 / 49 / 4c / 4d 89 with modrm's mod bits 11 - 0.8.0's
    Animated projectile render: 5 pushes, sub rsp 0x40, mov rsi, rcx = 14 bytes), else None - src/ui.rs and
    src/lookup.rs run those whole instructions from their trampolines (game_places::prologue_len, the same rule)."""
    i = 0
    while i < 12:
        b = code[i:i + 3]
        if len(b) >= 1 and 0x50 <= b[0] <= 0x57:
            i += 1
        elif len(b) >= 2 and b[0] == 0x41 and 0x50 <= b[1] <= 0x57:
            i += 2
        elif b == b"\x48\x83\xec":
            i += 4
        elif b == b"\x48\x81\xec":
            i += 7
        elif len(b) >= 2 and b[0] in (0x48, 0x49) and 0xB8 <= b[1] <= 0xBF:
            i += 10
        elif len(b) == 3 and b[0] in (0x48, 0x49, 0x4c, 0x4d) and b[1] == 0x89 and b[2] >= 0xC0:
            i += 3
        else:
            return None
    return i if i <= len(code) else None


def indirect_len(code, i):
    """`call r64` / `call [r64+disp8]` (ff d0..d7, ff 50..57 but 54, the same after 41) at code[i]: its length, else
    None - the byte rule game_places' indirect_call uses at run time (no disassembler there)."""
    b = code[i:i + 3]
    if len(b) >= 2 and b[0] == 0xFF and 0xD0 <= b[1] <= 0xD7:
        return 2
    if len(b) == 3 and b[0] == 0xFF and 0x50 <= b[1] <= 0x57 and b[1] != 0x54:
        return 3
    if len(b) == 3 and b[0] == 0x41 and b[1] == 0xFF and 0xD0 <= b[2] <= 0xD7:
        return 3
    if len(b) == 3 and b[0] == 0x41 and b[1] == 0xFF and 0x50 <= b[2] <= 0x57 and b[2] != 0x54:
        return 4
    return None


def drawer_window(e, c, sheet):
    """A caller of the anim lookup at `c` -> (its first call of the sheet lookup after it in the same function, the first
    four indirect calls after that as [(rva, length)]: a UI drawer's size asks), else None (game_places drawer_window)."""
    f = e.func_of(c)
    end = min(f[1], c + 0x800) if f else c + 0x800
    s = next((a for a in range(c + 5, end) if e.call_target(a) == sheet), None)
    if s is None:
        return None
    code = e.read(s + 5, 0x400) or b""
    asks, i = [], 0
    while i < len(code) and len(asks) < 4:
        n = indirect_len(code, i)
        if n:
            asks.append((s + 5 + i, n))
            i += n
        else:
            i += 1
    return (s, asks) if len(asks) == 4 else None


def tagged_calls(e, s, end):
    """The first direct call within 0x40 bytes after each `movabs r64, 0x80000000000000xx` (a draw command's tag) in
    [s, end): the function a drawer hands the command it just built to (0.7.2's UV setter; game_places tagged_calls)."""
    out = set()
    code = e.read(s, end - s) or b""
    for i in range(len(code) - 9):
        if code[i] in (0x48, 0x49) and 0xB8 <= code[i + 1] <= 0xBF and code[i + 3:i + 10] == b"\0\0\0\0\0\0\x80":
            for j in range(i + 10, min(i + 0x40, len(code) - 4)):
                t = e.call_target(s + j)
                if t is not None and e.func_of(t) and e.func_of(t)[0] == t:
                    out.add(t)
                    break
    return out


# ---- the search --------------------------------------------------------------------------------------------------

def search(e, b, forced=None):
    forced = forced or {}
    sig = b["sigs"]
    found, notes = {}, []
    # 1. hash and lookups: the listed build's lookup head first, else the lookups' shape (0.6.5 -> 0.7.0)
    hashes = set(e.find(wildcard(sig[b["hash"]], b["hash"])))
    anim_sig = sig[b["anim"]]
    hash_call = next(i.address - b["anim"] for i in e.md.disasm(anim_sig, b["anim"])
                     if i.mnemonic == "call" and i.operands[0].imm == b["hash"])
    lookups = [f for f in e.find(wildcard(anim_sig, b["anim"])) if e.call_target(f + hash_call) in hashes]
    if lookups:
        found["hash"] = one("hash called by the lookups", sorted({e.call_target(f + hash_call) for f in lookups}))
    else:
        lookups = shaped_lookups(e, hashes)
        notes.append(f"the listed build's lookup head is not in this EXE: {len(lookups)} lookups found by their shape")
    # 2. the battlefield frame lookup -> anim and sheet
    old_call = b["battle_anim_ret"][0] - 5
    asks = [(r, sig[r - n]) for r in b["battle_size_ret"][:2] for n in (2, 3) if r - n in sig]
    hits = []
    for f in lookups:
        for c in e.calls_to(f):
            if all(e.read(c + (r - len(x)) - old_call, len(x)) == x for r, x in asks):
                hits.append((f, c))
    anim, frame_call = one("the battlefield frame lookup's call", hits)
    found["anim"] = anim
    if "hash" not in found:
        found["hash"] = call_targets(e, anim, 0x90)[1]
        lookups = [f for f in lookups if call_targets(e, f, 0x90)[1] == found["hash"]]
    notes.append(f"{len(lookups)} HashMap<String, _>::get candidates, all calling the hash {found['hash']:#x}")
    frame_fn = e.func_of(frame_call)
    sheet_calls = []
    for i in e.md.disasm(e.read(frame_fn[0], frame_fn[1] - frame_fn[0]), frame_fn[0]):
        if i.mnemonic == "call" and i.operands[0].type == X86.X86_OP_IMM and i.operands[0].imm in lookups \
                and i.operands[0].imm != anim:
            sheet_calls.append(i.operands[0].imm)
    found["sheet"] = one("the sheet lookup in the frame lookup", sorted(set(sheet_calls)))
    found["battle_anim_ret"] = [frame_call + 5]
    found["battle_frame"] = frame_fn[0]
    battle_asks = [frame_call + (r - len(x)) - old_call for r, x in asks]
    # 3. the body draw, the entity render, grow_one
    body_asks_old = [(r, next(sig[r - n] for n in (2, 3) if r - n in sig)) for r in b["battle_size_ret"][2:]]
    first = body_asks_old[0][0] - len(body_asks_old[0][1])
    bodies = []
    offs = [(r - len(x)) - first for r, x in body_asks_old]
    for c in e.calls_to(frame_fn[0]):
        f = e.func_of(c)
        code = e.read(f[0], f[1] - f[0])
        for m in re.finditer(re.escape(body_asks_old[0][1]), code):
            p = f[0] + m.start()
            if all(e.read(p + (r - len(x)) - first, len(x)) == x for r, x in body_asks_old):
                bodies.append((f[0], p))
    if not bodies:
        # 0.7.0: the same spacing, other registers (call r13 -> call r15)
        for c in e.calls_to(frame_fn[0]):
            f = e.func_of(c)
            bodies += [(f[0], [p + o for o in offs]) for p in range(f[0], f[1] - offs[-1])
                       if all(is_call_reg(e, p + o) for o in offs)]
        if bodies:
            notes.append("the body draw's size asks matched by their spacing alone (their registers changed)")
        else:
            # 0.8.0_beta1: the third and fourth ask one byte further on (0/31/52/66 against 0.7.4's 0/31/51/65): each ask
            # within NEAR bytes of where the spacing puts it
            for c in e.calls_to(frame_fn[0]):
                f = e.func_of(c)
                for p in range(f[0], f[1] - offs[-1]):
                    if not is_call_reg(e, p):
                        continue
                    at = [p]
                    for o in offs[1:]:
                        # (the `ff d6` inside a `41 ff d6` is no call of its own)
                        near = [q for q in range(p + o - NEAR, p + o + NEAR + 1) if q > at[-1] and is_call_reg(e, q)
                                and not (e.read(q - 1, 1) == b"\x41" and is_call_reg(e, q - 1))]
                        if len(near) != 1:
                            break
                        at.append(near[0])
                    if len(at) == len(offs):
                        bodies.append((f[0], at))
            notes.append(f"the body draw's size asks matched by their spacing within {NEAR} bytes each "
                         f"({[[a - b[1][0] for a in b[1]] for b in bodies]} against {offs})")
    else:
        bodies = [(f, [p + o for o in offs]) for f, p in bodies]
    body, body_asks = one("the body draw (four size asks at the old spacing)",
                          sorted({(f, tuple(a)) for f, a in bodies}))
    found["body_draw"] = body
    battle_asks += list(body_asks)
    # the entity render: the caller of the body draw that reads its scale soon after - not a local of its frame. The
    # scale's offset is the layout's: +0x1b4 to 0.7.4 (0.7.0: [r12+0x1b4], a SIB form), +0x274 from 0.8.0 (the display
    # handler's table tells the two apart: display_layout)
    layout, items = display_layout(e, one("the display handler", e.find(wildcard(sig[b["display_fn"]], b["display_fn"]))))
    scale = SCALE_AT[layout]
    renders = []
    for c in e.calls_to(body):
        for i in e.md.disasm(e.read(c, 0x200), c):
            if i.mnemonic == "movss" and i.operands[1].type == X86.X86_OP_MEM and i.operands[1].mem.disp == scale                     and i.operands[1].mem.base not in (X86.X86_REG_RSP, X86.X86_REG_RBP, X86.X86_REG_RIP):
                renders.append((c, i.address))
                break
    found["render_call"], found["render_scale"] = one(f"the entity render (movss [reg+{scale:#x}] after the body draw)",
                                                       renders)
    found["layout"] = layout
    notes.append(f"display layout {layout} (scale at +{scale:#x}; the entity table's item count at +{items:#x})")
    # the scale and restore commands it wraps the body draw's commands in: their tags are the first two niche values it
    # writes after that read (0.6.5: 0x8000000000000011 / ...12; 0.7.0 ...12 / ...13 - a variant was added before them)
    tags = []
    for i in e.md.disasm(e.read(found["render_scale"], 0x200), found["render_scale"]):
        if i.mnemonic == "movabs" and i.operands[1].type == X86.X86_OP_IMM and \
                0x8000000000000000 <= i.operands[1].imm & 0xFFFFFFFFFFFFFFFF <= 0x80000000000000FF:
            tags.append((i.address, i.operands[1].imm & 0xFFFFFFFFFFFFFFFF))
    if len(tags) < 2 or tags[1][1] != tags[0][1] + 1:
        sys.exit(f"the entity render's scale / restore command tags: not found after {found['render_scale']:#x} ({tags})")
    found["cmd_tags"] = tags[:2]
    grows = set()
    for i in e.md.disasm(e.read(body, e.func_of(body)[1] - body), body):
        if i.mnemonic == "call" and i.operands[0].type == X86.X86_OP_IMM:
            g = i.operands[0].imm
            head = e.read(g, 0x40) or b""
            if b"\x48\xc7\x44\x24\x28\xd0\x00\x00\x00" in head:
                grows.add(g)
    found["cmd_grow"] = one("grow_one of the 0xd0-byte draw commands", sorted(grows))
    # 4. the display handler and its slot
    found["display_fn"] = one("the display handler", e.find(wildcard(sig[b["display_fn"]], b["display_fn"])))
    va, vs, ro, rs = e.secs[".rdata"]
    rdata = e.data[ro:ro + vs]
    want = struct.pack("<Q", e.base + found["display_fn"])
    found["display_slot"] = one("the display slot", [va + m.start() for m in re.finditer(re.escape(want), rdata)
                                                     if m.start() % 8 == 0])
    # 5. the UI drawers by the spacing of their size asks (return addresses relative to the anim call's): a drawer looks
    # the hero's sheet up after its anim lookup and asks the sheet's width / height right after (UV = frame / size), so
    # its asks are the first four indirect calls after its first sheet lookup (drawer_window; 0.7.2 moved the
    # encyclopedia's and the pick slot's sheet lookup after the frame choice, so asks counted from the anim call alone
    # took other calls). Spacing alone can pick a look-alike (0.6.4: a champion effect drawer, 0x1fc5510, has the old
    # pick slot's exact spacing), so a drawer not clearly ahead of the rest is also asked to sit where the old one sat
    # next to a drawer already found (0.6.4's pick slot: 0x3bd7 before the encyclopedia's call, 0.6.3's 0x3be5 - the
    # same code unit); `forced` (--drawer) decides a drawer outright.
    windows = {c: w for c in e.calls_to(anim) if (w := drawer_window(e, c, found["sheet"]))}
    sites = []
    for k, ret in enumerate(b["ui_anim_ret"]):
        old = [r - ret for r in b["ui_size_ret"][4 * k:4 * k + 4]]
        scored = []
        for c, (_, asks) in windows.items():
            w = [a + n - (c + 5) for a, n in asks]
            d = sum(abs((w[j] - w[0]) - (old[j] - old[0])) for j in range(4)) + abs(w[0] - old[0]) // 16
            scored.append((d, c, [a for a, _ in asks]))
        scored.sort()
        sites.append((ret - 5, scored))
    chosen = {}
    for k, c in forced.items():
        if c not in windows:
            sys.exit(f"--drawer {k}={c:#x}: not a call of the anim lookup with a sheet lookup and four size asks after it")
        chosen[k] = (next(s for s in sites[k][1] if s[1] == c), "given (--drawer)")
    for k, (_, scored) in enumerate(sites):
        if k not in chosen and scored[0][0] <= 1 and (len(scored) == 1 or scored[1][0] >= scored[0][0] + 5) \
                and scored[0][1] not in {v[0][1] for v in chosen.values()}:
            chosen[k] = (scored[0], "clear")
    for k, (old_call, scored) in enumerate(sites):
        if k in chosen:
            continue
        taken = {v[0][1] for v in chosen.values()}
        best = None
        for d, c, w in scored:
            if c in taken:
                continue
            mismatch = min((abs((c - v[0][1]) - (old_call - sites[j][0])) for j, v in chosen.items()), default=1 << 40)
            total = d + (0 if mismatch < 0x100 else 5)
            if best is None or total < best[0]:
                best = (total, (d, c, w), f"next to a found drawer (off by {mismatch:#x})" if mismatch < 0x100
                        else "spacing only")
        chosen[k] = (best[1], best[2])
    ui, ui_rows = [], []
    for k in range(len(sites)):
        (d, c, w), how = chosen[k]
        ui.append((c, w))
        others = [s for s in sites[k][1] if s[1] != c][:1]
        second = f"; next best spacing {others[0][0]} at {others[0][1]:#x}" if others else ""
        name = UI_NAMES[k] if k < len(UI_NAMES) else str(k)
        ui_rows.append(f"  {name:26s} call {c:#x} in {e.func_of(c)[0]:#x}: spacing {d}, {how}{second}")
    found["ui"] = ui
    found["battle_asks"] = battle_asks
    # 6. src/ui.rs (the UI sheets): each drawer's own call of the sheet lookup (the one its size asks follow), and the
    # functions they hand the sheet's name to - the draw command made from a name (called by the BP grid and the
    # scoreboard portraits after their sheet lookup; `mov rdi, r8; test r8, r8` in its head: 0.6.5 to 0.7.2), and for
    # the encyclopedia and the pick slot the image node's setter (to 0.7.1; the listed build's head) or a UV setter (the
    # listed build's head, else the call right after each writes a draw command's tag). One of the two that calls
    # neither hands the name on itself (0.7.2: the node's setter inlined) - `ui_inline`, when it formats its names
    # itself (the same function called twice before its anim lookup: the name is its own String, safe to rename)
    sheet_calls, after = [], []
    for c, w in ui:
        s = windows[c][0]
        sheet_calls.append(s)
        f = e.func_of(c)
        after.append({i.operands[0].imm for i in e.md.disasm(e.read(s + 5, f[1] - s - 5), s + 5)
                      if i.mnemonic == "call" and i.operands[0].type == X86.X86_OP_IMM})
    found["ui_sheet_calls"] = sheet_calls
    mark = b"\x4c\x89\xc7\x4d\x85\xc0"
    found["cmd_by_name"] = one("the draw command made from a sheet's name",
                               sorted(t for t in after[2] & after[4] if mark in (e.read(t, 0x60) or b"")))

    def by_head(field):
        if b[field] and b[field] in sig:
            rva, head = b[field], sig[b[field]]
        elif field in b["older"]:
            rva, head, name = b["older"][field]
            notes.append(f"{field}: the listed build has none - looked for by the head of {name}'s {rva:#x}")
        else:
            return []
        return sorted((after[0] | after[1]) & set(e.find(wildcard(head, rva))))

    node = by_head("node_image")
    if not node:
        # 0.8.1: the setter's registers shifted (mov rsi, r8; mov rdi, rcx vs 0.8.0's rdi/rbx): look for a common
        # callee of both drawers with a movable prologue that loads the &String {ptr, len} from [rdx+8] and [rdx+0x10]
        def takes_str_rdx(f):
            code = e.read(f, 0x30) or b""
            if prologue_len(code) is None:
                return False
            offs = {op.mem.disp for i in e.md.disasm(code, f) if i.mnemonic == "mov" for op in i.operands
                    if op.type == X86.X86_OP_MEM and op.mem.base == X86.X86_REG_RDX}
            return 8 in offs and 0x10 in offs
        node = sorted(t for t in after[0] & after[1] if takes_str_rdx(t))
        if node:
            notes.append(f"node_image found by shape among drawers 0 & 1's shared callees: {', '.join(f'{x:#x}' for x in node)}")
    found["node_image"] = one("the image node's setter", node) if node else 0
    uv = by_head("cmd_uv")
    how_uv = "the listed head"
    if not uv:
        tagged = [tagged_calls(e, s + 5, e.func_of(c)[1]) for (c, _), s in zip(ui[:2], sheet_calls[:2])]
        uv, how_uv = sorted(tagged[0] & tagged[1]), "the call after both write a draw command's tag"
    found["cmd_uv"] = one(f"the UV setter ({how_uv})", uv) if uv else 0
    found["ui_inline"] = []
    for k in (0, 1):
        if ({found["node_image"], found["cmd_uv"]} - {0}) & after[k]:
            continue
        c = ui[k][0]
        before = call_targets(e, e.func_of(c)[0], c - e.func_of(c)[0])
        if not any(before.count(t) >= 2 for t in before):
            sys.exit(f"UI drawer {k} ({UI_NAMES[k]}): calls neither the image node's setter {found['node_image']:#x} "
                     f"nor the UV setter {found['cmd_uv']:#x} after its sheet lookup, and does not format its names "
                     f"itself - where does it hand the name on?")
        found["ui_inline"].append(k)
        notes.append(f"UI drawer {k} ({UI_NAMES[k]}) hands the sheet's name on itself (no sink called after its sheet "
                     f"lookup; it formats its names): ui_inline")
    for k in ("cmd_by_name", "node_image", "cmd_uv"):
        if found[k] and prologue_len(e.read(found[k], 24)) is None:
            sys.exit(f"{k} {found[k]:#x}: not a push / sub rsp / movabs prologue src/ui.rs can run from its trampoline")
    # 7. the view node draw (src/view.rs effect_detour): a function with the listed head (prologue, sub rsp, lea rbp -
    # 38 in 0.7.0) that the body draw calls (it and the world's effects do; 0.7.0 0x245f150), else not known (0: dense
    # effects drawn PPU times big)
    eff = []
    if b.get("effect_draw") in sig:
        called = {i.operands[0].imm for i in e.md.disasm(e.read(body, e.func_of(body)[1] - body), body)
                  if i.mnemonic == "call" and i.operands[0].type == X86.X86_OP_IMM}
        eff = [f for f in e.find(wildcard(sig[b["effect_draw"]], b["effect_draw"])) if f in called]
    if not eff and b.get("effect_draw") in sig:
        # 0.8.0_beta1: the same head but for its stack size (sub rsp 0x358 -> 0x348): a callee of the body draw with the
        # listed head, `sub rsp`'s imm32 wildcarded, that looks the anim table and the sheet up, writes a sprite command
        # and is called from outside the body draw too (the world's effects)
        head = bytearray(wildcard(sig[b["effect_draw"]], b["effect_draw"]))
        loose = sig[b["effect_draw"]][:15]
        for f in sorted(called):
            code = e.read(f, 24) or b""
            if code[:15] != loose or code[19:24] != sig[b["effect_draw"]][19:24]:
                continue
            fn = e.func_of(f)
            if not fn or fn[0] != f:
                continue
            ts = [i.operands[0].imm for i in e.md.disasm(e.read(f, fn[1] - f), f)
                  if i.mnemonic == "call" and i.operands[0].type == X86.X86_OP_IMM]
            sprite = struct.pack("<Q", 0x8000000000000003) in e.read(f, fn[1] - f)
            outside = [c for c in e.calls_to(f) if e.func_of(c)[0] != body]
            if found["anim"] in ts and found["sheet"] in ts and sprite and outside:
                eff.append(f)
        del head
        if len(eff) == 1:
            notes.append(f"the view node draw found by its head without the stack size: {eff[0]:#x}")
    found["effect_draw"] = eff[0] if len(eff) == 1 else 0
    if not found["effect_draw"]:
        notes.append(f"the view node draw: {len(eff)} candidates called by the body draw - effect_draw 0 (not hooked)")
    # 8. the Animated and ThreePhase projectiles' renders (src/view.rs proj_detour), each by its vtable (render_by_vtable):
    # `derive(Debug)` names the type ("AnimatedProjectileSystem" / "ThreePhaseProjectileSystem" in .rdata), its Debug::fmt
    # `lea`s that name, the `dyn ProjectileViewSystem` vtable holds the fmt (slot 4 in 0.8.0) and the render in another
    # slot: the one whose head a hook can move, that looks the anim table and the sheet up (itself or through one callee)
    # and writes the empty Vec {0, 8, 0} it returns for a projectile that is gone. 2026-12-10: the head match used before
    # (the listed 128-byte head, else its likeness among the 8-push functions looking both up) took bomber_ult.rs's
    # look-alike render for 0.8.0's Animated one (0x29baa60: the old head byte for byte but for `cmp [r8+0x1d8]`), while
    # the real one (0x268d510, 302 bytes: 5 pushes, sub rsp 0x40, the drawing in animated.rs:114's shared function) had
    # lost that head - league.dll 0.9.142 - 0.9.152 shrank no projectile picture on 0.8.0. The head match stays as the
    # fallback (CONFIRM BY EYE), and a disagreement between the two is printed.
    for k, what, type_name in (("proj_render", "the Animated projectiles' render", "AnimatedProjectileSystem"),
                               ("proj_render3", "the ThreePhase projectiles' render", "ThreePhaseProjectileSystem")):
        by_vt, vt_notes = render_by_vtable(e, type_name, found["anim"], found["sheet"])
        hits = [f for f in e.find(wildcard(sig[b[k]], b[k])) if prologue_len(e.read(f, 24) or b"") is not None] \
            if b.get(k) in sig else []
        likeness = None
        if not hits and b.get(k) in sig:
            likeness = closest_head(e, sig[b[k]], b[k], found)
            if likeness:
                hits = [likeness[0]]
        if len(by_vt) == 1:
            found[k] = by_vt[0]
            agree = "" if not hits or hits == by_vt else \
                f" (the listed head finds {', '.join(f'{h:#x}' for h in hits)} instead: the vtable decides)"
            notes.append(f"{what} by its vtable: {by_vt[0]:#x}{agree}")
        else:
            notes.extend(vt_notes)
            found[k] = hits[0] if len(hits) == 1 else 0
            if found[k] and likeness:
                notes.append(f"{what} by its head's likeness only ({len(by_vt)} vtable candidates, CONFIRM BY EYE): "
                             f"{found[k]:#x} score {likeness[1]:.2f}, next best {likeness[2]:.2f}")
            elif found[k]:
                notes.append(f"{what} by its listed head only ({len(by_vt)} vtable candidates, CONFIRM BY EYE): {found[k]:#x}")
            else:
                notes.append(f"{what}: {len(by_vt)} vtable candidates, {len(hits)} by its head - {k} 0 (not hooked)")
    return found, notes, ui_rows


def closest_head(e, old, old_rva, found):
    """The function whose head is most like `old` (instruction texts, difflib), among those starting with the same 8
    pushes and `sub rsp` that call the anim lookup and the sheet lookup once each: (rva, score, next best score) when the
    best scores 0.6 or more and leads the next by 0.1, else None."""
    import difflib
    want = [f"{i.mnemonic} {i.op_str}" for i in e.md.disasm(old, old_rva)]
    scored = []
    for f in e.find(re.escape(old[:15])):
        fn = e.func_of(f)
        if not fn or fn[0] != f:
            continue
        ts = [i.operands[0].imm for i in e.md.disasm(e.read(f, fn[1] - f), f)
              if i.mnemonic == "call" and i.operands[0].type == X86.X86_OP_IMM]
        if ts.count(found["anim"]) != 1 or ts.count(found["sheet"]) != 1:
            continue
        got = [f"{i.mnemonic} {i.op_str}" for i in e.md.disasm(e.read(f, len(old)), f)]
        scored.append((difflib.SequenceMatcher(None, want, got).ratio(), f))
    scored.sort(reverse=True)
    if scored and scored[0][0] >= 0.6 and (len(scored) == 1 or scored[0][0] - scored[1][0] >= 0.1):
        return scored[0][1], scored[0][0], scored[1][0] if len(scored) > 1 else 0.0
    return None


# mov qword ptr [reg+8], 8 (REX 48 / 49, c7, modrm 40..47, disp8 8, imm32 8): the empty Vec {0, 8, 0} a projectile
# render writes when its projectile is gone (8 = the dangling pointer of an empty Vec of 8-aligned elements)
EMPTY_VEC = re.compile(rb"[\x48\x49]\xc7[\x40-\x47]\x08\x08\x00\x00\x00")


def lea_sites(e, targets):
    """Every `lea r64, [rip + disp32]` in .text whose target is one of `targets` (rvas): target -> [instruction rvas]."""
    t = e.text
    out = {}
    for m in re.finditer(rb"[\x48\x4c]\x8d[\x05\x0d\x15\x1d\x25\x2d\x35\x3d]", t):
        o = m.start()
        if o + 7 > len(t):
            continue
        tgt = e.text_rva + o + 7 + struct.unpack_from("<i", t, o + 3)[0]
        if tgt in targets:
            out.setdefault(tgt, []).append(e.text_rva + o)
    return out


def render_by_vtable(e, type_name, anim, sheet):
    """The projectile system's `ProjectileViewSystem::render` by its vtable: `derive(Debug)` prints `type_name`, so its
    Debug::fmt `lea`s that string (in .rdata); the `dyn ProjectileViewSystem` vtable (drop, size, align, then the methods)
    holds the fmt in one slot and the render in another. The fmt's start is its pdata entry, or (a fmt with no entry: a
    `lea` and a jump to write_str) the nearest address up to 0x400 bytes before the `lea` that some .rdata qword points at;
    every .rdata qword pointing at the fmt is a slot, the Rust vtable header (drop in .text, size < 0x10000, align a power
    of two) is looked for up to 12 slots before it, and the table runs on while its qwords point into .text (methods) or
    .rdata (a supertrait's table), 16 slots at most. A method is the render when a hook can move its head (prologue_len),
    it calls the anim lookup and the sheet lookup (itself or through one direct callee) and writes an empty Vec
    (EMPTY_VEC). -> ([render rvas], notes); one rva when the rule is sharp (0.8.0: Animated 0x268d510 in slot 9 of
    0x4af0fd8, ThreePhase 0x2691f30 in slot 9 of 0x4af1140, the Sprite / TrailSprite systems draw no anim table)."""
    notes = []
    va, vs, ro, rs = e.secs[".rdata"]
    rdata = e.data[ro:ro + min(vs, rs)]
    tva, tvs, _, trs = e.secs[".text"]

    def in_text(a):
        return tva <= a < tva + max(tvs, trs)

    def in_rdata(a):
        return va <= a < va + max(vs, rs)

    names = {va + m.start() for m in re.finditer(re.escape(type_name.encode()), rdata)}
    sites = [s for v in lea_sites(e, names).values() for s in v]
    notes.append(f"{type_name}: {len(names)} strings in .rdata, lea'd at {', '.join(f'{s:#x}' for s in sites) or '-'}")
    n = len(rdata) // 8
    qwords = [(va + 8 * k, q - e.base) for k, (q,) in enumerate(struct.iter_unpack("<Q", rdata[:n * 8]))
              if e.base <= q < e.base + len(e.data)]
    fmts = set()
    for site in sites:
        fn = e.func_of(site)
        if fn:
            fmts.add(fn[0])
        else:
            below = [a for _, a in qwords if site - 0x400 <= a <= site]
            if below:
                fmts.add(max(below))
    slots_of_fmt = [(L, a) for L, a in qwords if a in fmts]
    notes.append(f"  Debug::fmt at {', '.join(f'{f:#x}' for f in sorted(fmts)) or '-'}, pointed at from "
                 f"{', '.join(f'{L:#x}' for L, _ in slots_of_fmt) or '-'}")
    renders, seen = [], set()
    for L, _ in slots_of_fmt:
        for k in range(0, 12):
            vt = L - 8 * k
            d, sz, al = struct.unpack_from("<QQQ", e.data, ro + vt - va)
            df = e.func_of(d - e.base) if e.base <= d < e.base + len(e.data) else None
            if not (df and df[0] == d - e.base and sz < 0x10000 and al in (1, 2, 4, 8, 16)):
                continue
            if vt in seen:
                break
            seen.add(vt)
            methods = []
            j = 3
            while j < 16:
                q = struct.unpack_from("<Q", e.data, ro + vt + 8 * j - va)[0] - e.base
                if in_text(q):
                    methods.append((j, q))
                elif not in_rdata(q):
                    break
                j += 1
            notes.append(f"  vtable {vt:#x} (fmt in slot {k}, size {sz:#x}): methods "
                         f"{', '.join(f'{j}:{a:#x}' for j, a in methods)}")
            for j, a in methods:
                fn = e.func_of(a)
                head = e.read(a, 24)
                if not (fn and fn[0] == a) or head is None or prologue_len(head) is None:
                    continue
                code = e.read(a, fn[1] - a)
                direct = {i.operands[0].imm for i in e.md.disasm(code, a)
                          if i.mnemonic == "call" and i.operands[0].type == X86.X86_OP_IMM}
                reach = set(direct)
                for c in direct:
                    cf = e.func_of(c)
                    if cf and cf[0] == c:
                        reach.update(i.operands[0].imm for i in e.md.disasm(e.read(c, cf[1] - c), c)
                                     if i.mnemonic == "call" and i.operands[0].type == X86.X86_OP_IMM)
                empty = EMPTY_VEC.search(code) is not None
                ok = anim in reach and sheet in reach and empty
                notes.append(f"    slot {j} {a:#x} ({fn[1] - fn[0]} bytes, head {prologue_len(head)}): anim "
                             f"{anim in reach}, sheet {sheet in reach}, empty Vec {empty}{' -> the render' if ok else ''}")
                if ok:
                    renders.append(a)
            break
    return renders, notes


def check(e, f):
    for k in ("anim", "sheet", "body_draw"):
        assert e.read(f[k], 12) == PROLOGUE and e.read(f[k] + 12, 3) == b"\x48\x81\xec", f"{k}: not the 12-byte prologue"
    for k in ("proj_render", "proj_render3"):
        assert not f[k] or prologue_len(e.read(f[k], 24)) is not None, f"{k}: not a prologue the hook can move"
    assert struct.unpack("<Q", e.read(f["display_slot"], 8))[0] == e.base + f["display_fn"]
    assert e.call_target(f["render_call"]) == f["body_draw"]
    assert e.read(f["cmd_grow"] + 0x21, 9) == bytes.fromhex("48c7442428d0000000")


def rust(e, f):
    def hexes(bs, per=16, ind=8):
        return "\n".join(" " * ind + ", ".join(f"0x{c:02x}" for c in bs[k:k + per]) + "," for k in range(0, len(bs), per))

    def short(bs):
        return ", ".join(f"0x{c:02x}" for c in bs)

    def at(rva):
        return f"({rva:#x}, &[{short(e.read(rva, e.ins(rva).size))}])"

    sha = hashlib.sha256(e.data).hexdigest()
    ui_ret = [c + 5 for c, _ in f["ui"]]
    ui_size = [a + e.ins(a).size for _, w in f["ui"] for a in w]
    asks = f["battle_asks"]

    def rets(v, ind):
        return (",\n" + " " * ind).join(", ".join(f"{r:#x}" for r in v[k:k + 8]) for k in range(0, len(v), 8))

    sized = [1, 2, 3]  # the pick slot, the BP grid, the pick moment draw the whole body
    out = ["pub static BUILDS: &[Build] = &[Build {",
           f'    name: "<version> (Steam, EXE sha256 {sha[:8]}...)",',
           f"    anim: {f['anim']:#x},", f"    sheet: {f['sheet']:#x},", f"    hash: {f['hash']:#x},",
           f"    display_fn: {f['display_fn']:#x},", f"    display_slot: {f['display_slot']:#x},",
           f"    battle_anim_ret: &[{f['battle_anim_ret'][0]:#x}],",
           "    battle_size_ret: &[" + ", ".join(f"{a + e.ins(a).size:#x}" for a in asks) + "],",
           "    ui_anim_ret: &[" + ", ".join(f"{r:#x}" for r in ui_ret) + "],",
           "    ui_size_ret: &[" + rets(ui_size, 19) + "],",
           "    ui_sized_anim_ret: &[" + ", ".join(f"{ui_ret[k]:#x}" for k in sized) + "],",
           "    ui_sized_size_ret: &[" + rets([r for k in sized for r in ui_size[4 * k:4 * k + 4]], 25) + "],",
           "    ui_sheet_ret: &[" + ", ".join(f"{s + 5:#x}" for s in f["ui_sheet_calls"]) + "],",
           f"    cmd_by_name: {f['cmd_by_name']:#x},", f"    node_image: {f['node_image']:#x},",
           f"    cmd_uv: {f['cmd_uv']:#x},",
           "    ui_inline: &[" + ", ".join(str(k) for k in f["ui_inline"]) + "],",
           f"    body_draw: {f['body_draw']:#x},", f"    cmd_grow: {f['cmd_grow']:#x},",
           f"    effect_draw: {f['effect_draw']:#x},",
           f"    proj_render: {f['proj_render']:#x},", f"    proj_render3: {f['proj_render3']:#x},",
           f"    cmd_scale: {f['cmd_tags'][0][1]:#x},", f"    cmd_restore: {f['cmd_tags'][1][1]:#x},", "    sigs: &[",
           "    // the anim-table lookup", f"    ({f['anim']:#x}, &[\n{hexes(e.read(f['anim'], 128))}\n    ]),",
           "    // the sheet (texture) lookup", f"    ({f['sheet']:#x}, &[\n{hexes(e.read(f['sheet'], 128))}\n    ]),",
           "    // the battlefield body draw", f"    ({f['body_draw']:#x}, &[\n{hexes(e.read(f['body_draw'], 24))}\n    ]),",
           "    // the draw commands' grow_one (new capacity max(4, 2 x cap), 0xd0 bytes, align 8)",
           f"    ({f['cmd_grow']:#x}, &[\n{hexes(e.read(f['cmd_grow'], 48))}\n    ]),"]
    if f["effect_draw"]:
        out += ["    // the view node draw", f"    ({f['effect_draw']:#x}, &[\n{hexes(e.read(f['effect_draw'], 24))}\n    ]),"]
    for k, what in (("proj_render", "the Animated projectiles' render (its 128-byte head; found by its vtable, step 8)"),
                    ("proj_render3", "the ThreePhase projectiles' render (its 128-byte head; found by its vtable)")):
        if f[k]:
            out += [f"    // {what}", f"    ({f[k]:#x}, &[\n{hexes(e.read(f[k], 128))}\n    ]),"]
    out += [f"    // the entity render's call of the body draw, its read of the scale (+{SCALE_AT[f['layout']]:#x} round the body draw's commands)",
            "    // and the tags of the scale / restore commands it wraps them in",
            f"    {at(f['render_call'])},", f"    {at(f['render_scale'])},",
            f"    {at(f['cmd_tags'][0][0])}, {at(f['cmd_tags'][1][0])},",
            "    // the UI's calls of the anim lookup (encyclopedia, pick slot, BP grid, pick moment, scoreboard portraits) and",
            "    // their size asks"]
    for k, (c, w) in enumerate(f["ui"]):
        out.append(f"    {at(c)}, // {UI_NAMES[k] if k < len(UI_NAMES) else k}")
        out.append("    " + ", ".join(at(a) for a in w) + ",")
    out += ["    // the same drawers' own calls of the sheet lookup (src/ui.rs)",
            "    " + ", ".join(at(s) for s in f["ui_sheet_calls"]) + ",",
            "    // the draw command made from a sheet's name (src/ui.rs hooks its prologue)",
            f"    ({f['cmd_by_name']:#x}, &[\n{hexes(e.read(f['cmd_by_name'], 48))}\n    ]),"]
    if f["node_image"]:
        out += ["    // the image node's setter (src/ui.rs hooks its prologue)",
                f"    ({f['node_image']:#x}, &[\n{hexes(e.read(f['node_image'], 48))}\n    ]),"]
    if f["cmd_uv"]:
        out += ["    // the UV setter of a draw command the encyclopedia / pick slot built (src/ui.rs hooks its prologue)",
                f"    ({f['cmd_uv']:#x}, &[\n{hexes(e.read(f['cmd_uv'], 48))}\n    ]),"]
    out += ["    // the anim tables' hash", f"    ({f['hash']:#x}, &[\n{hexes(e.read(f['hash'], 48))}\n    ]),",
            "    // the display-update handler",
            f"    ({f['display_fn']:#x}, &[\n{hexes(e.read(f['display_fn'], 48))}\n    ]),",
            "    // the battlefield frame lookup's call of the anim lookup, and its size asks (width, height)",
            f"    {at(f['battle_anim_ret'][0] - 5)},", f"    {at(asks[0])},", f"    {at(asks[1])},",
            "    // the body draw's size asks", "    " + ", ".join(at(a) for a in asks[2:]) + ",", "    ],", "}];"]
    return "\n".join(out)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--exe", default=GAME)
    ap.add_argument("--build-rs", default=BUILD_RS, help="the build.rs whose build is the starting point")
    ap.add_argument("--out")
    ap.add_argument("--drawer", action="append", default=[], metavar="K=RVA",
                    help="UI drawer K (0 encyclopedia / faces, 1 pick slot, 2 BP grid, 3 pick moment, 4 scoreboard) is "
                         "the anim lookup call at RVA (when step 5's table is not clear)")
    a = ap.parse_args()
    b = old_build(a.build_rs)
    e = Exe(a.exe)
    if all(e.read(r, len(x)) == x for r, x in b["sigs"].items()):
        print(f"this EXE is the build build.rs lists ({b['name']}): nothing to find")
        return
    forced = {int(k): int(v, 16) for k, v in (d.split("=") for d in a.drawer)}
    found, notes, ui_rows = search(e, b, forced)
    check(e, found)
    for n in notes:
        print(n)
    print(f"anim {found['anim']:#x}, sheet {found['sheet']:#x}, hash {found['hash']:#x}, battlefield frame lookup "
          f"{found['battle_frame']:#x}, body draw {found['body_draw']:#x}, entity render call "
          f"{found['render_call']:#x} / scale {found['render_scale']:#x}, grow_one {found['cmd_grow']:#x}, display "
          f"{found['display_fn']:#x} / slot {found['display_slot']:#x}")
    print(f"scale / restore command tags {found['cmd_tags'][0][1]:#x} / {found['cmd_tags'][1][1]:#x}; UI sheet sinks: draw "
          f"command {found['cmd_by_name']:#x}, image node {found['node_image']:#x}, UV setter {found['cmd_uv']:#x}; "
          f"view node draw {found['effect_draw']:#x}")
    print("UI drawers (confirm by eye: the lower the score the closer to the old layout):")
    print("\n".join(ui_rows))
    print(f"whole-body add-ons (view.rs): FN_RVA {found['display_fn']:#x}, SLOT_RVA {found['display_slot']:#x}")
    text = rust(e, found)
    if a.out:
        open(a.out, "w", encoding="utf-8").write(text + "\n")
        print("Build ->", a.out)
    else:
        print(text)


if __name__ == "__main__":
    main()
