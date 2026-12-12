#!/usr/bin/env python3
"""Bring a career save's copies of our heroes up to the installed mods (the user, 2026-11-01: 「你帮我迁移存档英雄数据吧」).

    python -I tools/save/refresh_save_heroes.py SAVE [OUT] [--mods DIR] [--prefix league_ --prefix tft_]

Without OUT it only reports which copies are stale.

Why. A TFM2 career save keeps its own copies of every champion definition: one list per ruleset (seven in the career
started 2026-10-29), each a u64 count, then per champion the u64 tag b"1HCM", a u64 length and the champion as compact
JSON (the game's serialisation: every field, defaults included, no view_* tables). The game fills them from the loaded
mods when the career starts and adds a champion that appears later, but never reads a changed one again. So a fix in
a .data_champion (or in an add-on's override of one) does not reach a running career, while add-on code does
(league_addons.dll is loaded at every start). Checked on the 2026-10-29 career on 11-01: its Galio, Rumble, Kled,
Wukong, Tahm Kench, Sylas, Azir, Cho'Gath and Aurelion Sol were the versions of 10-28/29, and ten TFT heroes had no
basic attack in three of the seven lists.

What. The installed definition of a champion is its mod's champion/<id>.data_champion, or the file an "override"
entry of any mod's mod.override_info remaps it to (the add-ons' copies), with every "merge" entry of a loaded mod that
targets that file folded into it the way the game does (objects key by key, anything else replaced by the source's;
the big-map mod league_bigmap, tools/kit/bigmap.py, since 2026-12-11 - a merge whose target is not there is skipped,
as the game skips it); the local mods folder only (the Workshop copies of our mods are older and lose to it), and of
it only the mods the game loads (config/game/mods.json's enabled_mods and what they depend on, 2026-11-29); two mods
overriding one champion: the one that depends on the other wins. For every champion whose id starts with a prefix, a copy that differs
from it (a value of the installed JSON the copy lacks or has otherwise, or a non-default value the copy has that the
installed JSON leaves out) becomes the installed JSON without view_projectiles / view_effects / view_buffs, with the
career's balance patches kept. Some rulesets are the career's unpatched start (checked on 11-01: their stat and growth
equal the 10-29 files for every hero), the others scale some stat / growth values (a hero's hp 1200 -> 1032). Such a
value becomes the installed one times the copy's over the unpatched ruleset's (Viego's hp went 980 -> 900 after the
career started: a patched 843 becomes 774). The game reorders the rulesets when it saves (11-01: the patched values
of Rumble and Aatrox moved between lists 3-6 across one save), so the unpatched one is not taken as the first list:
it is the list whose stat and growth equal the installed files for the most of our champions - after a refresh all
of them, and a patched list misses at least its patched champions (taking a patched Aatrox's 946 as the base would
make his unpatched 1100 into 1279). Everything else stays: other champions byte for byte, the rest of the body, the
header but for the gzip part's length and CRC32. OUT is read back and checked.

The game's other mentions of a champion are by id (athletes' proficiency, match history, news, each ruleset's table
of skill numbers): none points into a definition. Run it with the game closed and keep the original; the game also
keeps SAVE.bak (its previous save) and falls back to it when SAVE does not load. The save folder is synced by Steam
Cloud: if Steam reports a conflict at the next start, keep the local file.

Since 2026-12-12 league_addons.dll does this by itself at game start when a career's copies disagree with the big-map
mod being on or off (addons/save_sync: the same rules in Rust, checked byte for byte against this tool on the user's
career). Change the rules in both places.
"""
import argparse
import collections
import copy
import glob
import gzip
import json
import os
import re
import struct
import sys
import zlib

MODS = "D:/Steam/steamapps/common/Teamfight Manager2/mods"
TAG = b"1HCM"
VIEW = ("view_projectiles", "view_effects", "view_buffs")
PATCHED = ("stat", "growth")
START = re.compile(rb'\{"id":"([a-z][a-z0-9_]*)"')
# enum fields the game writes out at their first value, which our files leave out (checked on 11-01: the only one)
ENUM_DEFAULTS = {"attack_effect_type": "Target"}


def split(b):
    """(offset of the gzip part, the body): b"TFM2", version byte 5, u32 timestamp, u32 database version, u64 length
    of the gzip part (offset 13), u32 CRC32 of it (offset 21), preview metadata and logos, then one gzip member"""
    if b[:5] != b"TFM2\x05":
        sys.exit("not a TFM2 v5 file")
    glen = struct.unpack_from("<Q", b, 13)[0]
    off = len(b) - glen
    if not 25 <= off < len(b) or b[off:off + 3] != b"\x1f\x8b\x08":
        sys.exit("gzip part not where the header says")
    if zlib.crc32(b[off:]) != struct.unpack_from("<I", b, 21)[0]:
        sys.exit("CRC32 of the gzip part does not match the header")
    d = zlib.decompressobj(31)
    body = d.decompress(b[off:]) + d.flush()
    if d.unused_data or not d.eof:
        sys.exit("gzip part has trailing data / is cut")
    return off, body


def entries(body):
    """[(start of the tag, end, id)] for every tagged, length-prefixed champion JSON whose length ends on its brace"""
    out = []
    for m in START.finditer(body):
        p = m.start()
        if p < 16 or body[p - 16:p - 8] != TAG + b"\0" * 4:
            continue
        ln = struct.unpack_from("<Q", body, p - 8)[0]
        if not 2 <= ln <= 1 << 26 or p + ln > len(body) or body[p + ln - 1:p + ln] != b"}":
            continue
        try:
            d = json.loads(body[p:p + ln])
        except ValueError:
            continue
        if isinstance(d, dict) and d.get("id") == m.group(1).decode():
            out.append((p - 16, p + ln, d["id"]))
    return out


def lists(body):
    """[[entries]] for runs of entries that follow each other byte for byte, each run's u64 count checked"""
    runs = []
    for e in entries(body):
        if runs and e[0] == runs[-1][-1][1]:
            runs[-1].append(e)
        else:
            runs.append([e])
    for r in runs:
        n = struct.unpack_from("<Q", body, r[0][0] - 8)[0]
        if n != len(r):
            sys.exit(f"list at {r[0][0] - 8}: count field {n} != {len(r)} parsed entries")
    return runs


def mod_infos(mods):
    """{mod 文件夹名: (mod_id, 它依赖的 mod_id)}：本地 mods 里每个有 mod.mod_info 的文件夹"""
    out = {}
    for p in glob.glob(f"{mods}/*/mod.mod_info"):
        try:
            d = json.loads(open(p, encoding="utf-8-sig").read())
        except ValueError:
            continue
        out[os.path.basename(os.path.dirname(p))] = (d.get("mod_id"), [x.get("mod_id") for x in d.get("dependencies", [])])
    return out


def loaded_folders(mods, infos):
    """游戏真会加载的本地 mod 文件夹：mods 旁边 config/game/mods.json 的 enabled_mods，加上它们（一层层）依赖的（主包 league
    自己不在列表里，是附加包把它带进来的）。没有那个文件（拿副本测试的时候）就是 None：每个文件夹都算。"""
    cfg = os.path.join(os.path.dirname(os.path.abspath(mods)), "config", "game", "mods.json")
    try:
        todo = list(json.loads(open(cfg, encoding="utf-8-sig").read())["enabled_mods"])
    except (OSError, ValueError, KeyError, TypeError):
        return None
    folder_of = {mid: f for f, (mid, _) in infos.items()}
    seen = set()
    while todo:
        m = todo.pop()
        if m not in seen:
            seen.add(m)
            todo += infos.get(folder_of.get(m), (None, []))[1]
    return {folder_of[m] for m in seen if m in folder_of}


def depends_on(infos, a, b):
    """文件夹 a 的 mod 是不是（一层层地）依赖文件夹 b 的 mod"""
    folder_of = {mid: f for f, (mid, _) in infos.items()}
    want, seen, todo = infos.get(b, (None, []))[0], set(), list(infos.get(a, (None, []))[1])
    while todo:
        m = todo.pop()
        if m == want:
            return True
        if m not in seen:
            seen.add(m)
            todo += infos.get(folder_of.get(m), (None, []))[1]
    return False


def merged(target, source):
    """游戏套用 "merge" 条的规则：两边都是对象就逐键合并（源里多的键加进去），别的（列表、数、字串、null）整个换成源的。"""
    if isinstance(target, dict) and isinstance(source, dict):
        out = dict(target)
        for k, v in source.items():
            out[k] = merged(target[k], v) if k in target else copy.deepcopy(v)
        return out
    return copy.deepcopy(source)


def installed(mods):
    """{id: (file, JSON)}: each loaded mod's champion files, an override remapping of one replacing it, a merge entry
    aimed at that file folded into it. Only the mods the game loads count (loaded_folders: a disabled mod's files are
    not in the game). Two mods overriding one champion: the one depending on the other wins. A merge whose target
    file is not there (its pack not installed or not loaded) is skipped, as the game skips it."""
    infos = mod_infos(mods)
    loaded = loaded_folders(mods, infos)

    def on(path):
        return loaded is None or os.path.relpath(path, mods).replace("\\", "/").split("/")[0] in loaded

    def present(asset, exts):
        """the loaded mods' files behind an asset key (asset/<mod>/<path>)"""
        found = [h for ext in exts for h in glob.glob(os.path.join(mods, *asset.split("/")[1:]) + ext)]
        return [h for h in found if on(h)]

    files = {}
    for p in glob.glob(f"{mods}/*/champion/*.data_champion"):
        if on(p):
            files.setdefault(os.path.basename(p).split(".")[0], []).append(p)
    over = collections.defaultdict(list)
    merges = collections.defaultdict(list)                  # 目标文件 -> [(override_info, 源文件)]
    for info in glob.glob(f"{mods}/*/mod.override_info"):
        if not on(info):
            continue
        for asset, v in json.loads(open(info, encoding="utf-8-sig").read()).items():
            if v.get("type") == "merge":
                target = present(asset, (".data_champion",))
                if not target:
                    continue                                 # 目标不在：游戏跳过这条
                src = present(v["remapping"], (".json", ".data_champion"))
                if len(target) != 1 or len(src) != 1:
                    sys.exit(f"{info}: {asset} <- {v['remapping']}: target {target}, source {src}")
                merges[os.path.normcase(target[0])].append((info, src[0]))
                continue
            if v.get("type") != "override" or "/champion/" not in asset:
                continue
            hits = glob.glob(os.path.join(mods, *v["remapping"].split("/")[1:]) + ".data_champion")
            if len(hits) != 1:
                sys.exit(f"{info}: {asset} remaps to {v['remapping']}, found {hits}")
            over[asset.rsplit("/", 1)[1]].append(hits[0])
    out = {}
    for cid in set(files) | set(over):
        pick = over.get(cid) or files.get(cid)
        if len(pick) > 1 and cid in over:
            owner = {p: os.path.relpath(p, mods).replace("\\", "/").split("/")[0] for p in pick}
            top = [p for p in pick if all(q == p or depends_on(infos, owner[p], owner[q]) for q in pick)]
            pick = top if len(top) == 1 else pick
        if len(pick) != 1:
            sys.exit(f"{cid}: {len(pick)} candidate definitions: {pick}")
        f = pick[0]
        hero = json.loads(open(f, "rb").read().decode("utf-8-sig"))
        folded = merges.get(os.path.normcase(f), [])
        if len(folded) > 1:
            sys.exit(f"{cid}: {len(folded)} merges into {f}: {folded}")
        for _, src in folded:
            hero = merged(hero, json.loads(open(src, "rb").read().decode("utf-8-sig")))
            f = src
        out[cid] = (f, hero)
    return out


def is_default(v, key=None):
    return key in ENUM_DEFAULTS and v == ENUM_DEFAULTS[key] or v in (0, False, "", None, [], {}) or \
        isinstance(v, dict) and all(is_default(x, k) for k, x in v.items())


def differs(new, copy):
    """does the copy (the game's full serialisation) say anything the new compact JSON does not?"""
    if isinstance(new, dict) and isinstance(copy, dict):
        return any(k not in copy or differs(v, copy[k]) for k, v in new.items()) or \
            any(not is_default(v, k) for k, v in copy.items() if k not in new)
    if isinstance(new, list) and isinstance(copy, list):
        return len(new) != len(copy) or any(differs(a, b) for a, b in zip(new, copy))
    return new != copy


def patched(now, first, copy):
    """the installed section with each value the career patched (copy != the unpatched ruleset) scaled the same way"""
    out = dict(now)
    for k, c in copy.items():
        c0 = first.get(k, 0)
        if c == c0 or not isinstance(c, int) or not isinstance(c0, int):
            continue
        f = now.get(k, 0)
        out[k] = round(f * c / c0) if c0 else f + c - c0
    return out


def base_list(runs, body, defs, prefixes):
    """(index, matches, champions): the unpatched ruleset - the list whose stat and growth equal the installed
    definitions' for the most of our champions (a tie: the first of them)"""
    best, champions = (0, -1), 0
    for li, run in enumerate(runs):
        n = champions = 0
        for s, e, cid in run:
            if not cid.startswith(prefixes) or cid not in defs:
                continue
            champions += 1
            copy, defn = json.loads(body[s + 16:e]), defs[cid][1]
            if all(isinstance(copy.get(sec), dict) and
                   all(copy[sec].get(k, 0) == v for k, v in (defn.get(sec) or {}).items()) for sec in PATCHED):
                n += 1
        if n > best[1]:
            best = (li, n)
    return best[0], max(best[1], 0), champions


def refreshed(defn, first, copy):
    # "id" 放在最前面：游戏存的每份副本都是这样，entries() 也是靠它找副本的。mod 自己的文件键的顺序不一定这样
    # （2026-12-02：Nilu 的王者整合包 0.5.129 里 nl_xiaoqiao 第一个键是 "skill"，照原样写进去以后找不回这份副本，
    # 读回核对就拒绝写存档）。
    new = {"id": defn["id"]} if "id" in defn else {}
    new.update((k, v) for k, v in defn.items() if k not in VIEW and k != "id")
    for sec in PATCHED:
        if isinstance(copy.get(sec), dict) and isinstance(first.get(sec), dict):
            new[sec] = patched(new.get(sec, {}), first[sec], copy[sec])
    return new


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("save")
    ap.add_argument("out", nargs="?")
    ap.add_argument("--mods", default=MODS)
    ap.add_argument("--prefix", action="append", default=None, help="champion id prefixes (default league_, tft_, ragnarok_)")
    a = ap.parse_args()
    prefixes = tuple(a.prefix or ("league_", "tft_", "ragnarok_"))
    b = open(a.save, "rb").read()
    off, body = split(b)
    runs = lists(body)
    if not runs:
        sys.exit("no champion definition lists in the body")
    defs = installed(a.mods)
    bi, matched, champions = base_list(runs, body, defs, prefixes)
    first = {e[2]: json.loads(body[e[0] + 16:e[1]]) for e in runs[bi]}
    repl, report, missing = {}, collections.defaultdict(list), set()
    for li, run in enumerate(runs):
        for s, e, cid in run:
            if not cid.startswith(prefixes):
                continue
            if cid not in defs:
                missing.add(cid)
                continue
            copy = json.loads(body[s + 16:e])
            new = refreshed(defs[cid][1], first.get(cid, copy), copy)
            if differs(new, copy):
                repl[s] = (e, json.dumps(new, separators=(",", ":"), ensure_ascii=True).encode())
                report[cid].append(li)
    print(f"{a.save}: {len(runs)} lists of {[len(r) for r in runs]} champions; {len(repl)} stale copies of "
          f"{len(report)} champions")
    print(f"  unpatched ruleset: list {bi} (stat and growth equal the installed files for {matched} of {champions} "
          f"of ours)")
    for cid in sorted(report):
        print(f"  {cid}: lists {report[cid]}  <- {os.path.relpath(defs[cid][0], a.mods)}")
    if missing:
        print(f"  not installed (left as they are): {' '.join(sorted(missing))}")
    if not a.out or not repl:
        return
    parts, prev = [], 0
    for s in sorted(repl):
        e, js = repl[s]
        parts += [body[prev:s], TAG + b"\0" * 4, struct.pack("<Q", len(js)), js]
        prev = e
    parts.append(body[prev:])
    new_body = b"".join(parts)
    gz = gzip.compress(new_body, compresslevel=6, mtime=0)
    out = b[:13] + struct.pack("<QI", len(gz), zlib.crc32(gz)) + b[25:off] + gz
    with open(a.out, "wb") as f:
        f.write(out)
    # read back: the same lists, the replaced copies as written, everything else byte for byte
    rb = open(a.out, "rb").read()
    roff, rbody = split(rb)
    if rb[:13] != b[:13] or rb[25:roff] != b[25:off] or rbody != new_body:
        sys.exit(f"{a.out}: read-back differs")
    rruns = lists(rbody)
    if [[x[2] for x in r] for r in rruns] != [[x[2] for x in r] for r in runs]:
        sys.exit(f"{a.out}: the lists' champions changed")
    olds = [x for r in runs for x in r]
    for (s, e, cid), (rs, re_, _) in zip(olds, [x for r in rruns for x in r]):
        if s in repl:
            if rbody[rs + 16:re_] != repl[s][1]:
                sys.exit(f"{a.out}: {cid} at {s} not as written")
        elif rbody[rs:re_] != body[s:e]:
            sys.exit(f"{a.out}: {cid} at {s} changed")
    print(f"{a.save} -> {a.out}: {len(repl)} copies rewritten; body {len(body)} -> {len(rbody)}, file {len(b)} -> "
          f"{len(rb)}; read back and checked")


if __name__ == "__main__":
    main()
