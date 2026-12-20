#!/usr/bin/env python3
"""大地图技能 1.3 倍：一个可选的数据 mod（league_bigmap），开着它，我们英雄的技能距离在 Rin 的召唤师峡谷上和英雄联盟一样。

用户 2026-11-29：「感觉这个技能扩大1.3倍效果好比之前小的好太多了」「我是想发布工坊啊 所以不想用那个CMD版本了」
「做可选的大地图 mod」「做完后先不发布 我review完了再说」。之前是 D:/TFM2-Workshop/rift_skill/rift_skill.py 那个切换脚本
（直接改游戏里的文件、刷存档、写标记文件），这里的改写规则就是从它搬过来的，乘出来的每个数都一样。

为什么是 1.3：英雄按英雄联盟原数值 ×100 换算（中单普攻 550 -> 55000）。Rin 的大地图边长 1937454，是英雄联盟峡谷的 1.3 倍，
原版小地图只有 0.65 倍。

mod 里有什么：
- merge/<包>/<英雄>.json：英雄数据的大地图版，完整一份，和原文件只差在下面这些数。三个技能（skill、skill2、ult）的施放距离、弹道飞多远多快、宽度、
  范围半径、冲刺 / 位移 / 击退 / 拉人的距离和速度乘 1.3（速度跟着乘，时间不变）；按「整张图」写的数（>= 90 万）按两张图的
  边长之比放大；普攻里和技能一模一样的整段（守望块）跟着乘；被动参数里分成距离 / 速度的那些乘（bigmap_params.json 的 scale）。
  普攻、移速、伤害、时间、buff 不动。
  故意不用 .data_champion 后缀：游戏把每个 mod 文件夹里所有 .data_champion 文件都登记成英雄（不管 override_info 怎么写，
  同名的后登记的顶掉先登记的），0.1.x 就是这样把没装、没开的包（比如渊契）的英雄副本漏成一堆没名字的黑英雄的。
  .json 是引擎自己认的普通资源类型，不登记英雄，没人去读它，合并时游戏从磁盘读它的字节。
- 每个带附加包被动（有 passive_ref）的地方，params 里多一个 "rift_skill": 130（百分比）。附加包代码（game_places::skill_scale）
  看到它，才把代码里写死的技能距离也乘 1.3：这一局用的英雄数据是哪一版，代码就跟哪一版（开着 mod 打旧生涯也对得上）。
  被动参数只能是整数：游戏按 i64 读，11-29 第一版的 "rift_skill": 1.3 让 216 个英雄文件和刷过的存档都读不进去。
  build 和 check 都查每个被动参数是不是整数。
- fx/<包>/<图集>#sheet.png、#anim.fanim：表示技能范围的特效图的 1.3 倍版（D:/TFM2-Workshop/rift_skill/big_fx，fx_big.py 做的，
  每张都核对过做它时用的原图和这次要盖的是同一张）。
- mod.override_info：每个英雄一条 "type": "merge"，源是上面那份 .json，目标是游戏里真正用的那个英雄资源——附加包盖过的英雄是
  asset/league_addons/override/<英雄>（合集那份；主包那份加载时被它顶掉，而且合集改过结构的那 9 个英雄主包那份多出来的键合并
  不掉），其它英雄是 asset/<包>/champion/<英雄>。游戏加载完所有 mod 后一次性套用 override_info（和 mod 的顺序无关）：合并就是把
  源 JSON 深合并进目标（两边都是对象就逐键合并，别的整个换成源的）再重新解析；目标不存在（那个包没装、没开）这一条就跳过，
  日志里一行 warn，什么都不会多出来。所以装了哪些包就只放大哪些包的英雄。特效图还是 "type": "override" 的换路径：游戏只查
  源在不在，包没装时那条换路径挂着，没人用。
- mod.mod_info：数据 mod（没有代码），依赖 base、league、league_addons；tft、ragnarok、abysspact 可装可不装。

已经开着的生涯：存档里每个英雄有一份副本，游戏不会再读改过的英雄文件（tools/save/refresh_save_heroes.py 的说明）。开着这个
mod 新开生涯才是大地图版；本机的生涯用 refresh_save_heroes.py 刷一遍。

    python -I tools/kit/bigmap.py build OUT --pack league=DIR --pack league_addons=DIR [--pack tft=DIR] [--pack ragnarok=DIR]
                                         [--pack abysspact=DIR] [--fx D:/TFM2-Workshop/rift_skill/big_fx] [--version 0.2.0]
        DIR 是装好的（或者打包出来的）那个 mod 的文件夹：mods/league、assemble.py 拼的合集、mods/tft……
    python -I tools/kit/bigmap.py check       仓库里我们每个英雄的被动参数都分过类（CI 跑这个）
    python -I tools/kit/bigmap.py selftest    改写规则自查
"""
import argparse
import collections
import copy
import hashlib
import io
import json
import os
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
ID = "league_bigmap"
NAME = "League Heroes: Big Map Skills x1.3"
PARAMS_FILE = HERE / "bigmap_params.json"
DEFAULT_FX = Path("D:/TFM2-Workshop/rift_skill/big_fx")
PACKS = ("league", "league_addons", "tft", "ragnarok", "abysspact")
SLOTS = ("skill", "skill2", "ult")
K = 1.3
MAP_WIDE = 900_000                 # 原版地图边长 96 万：这么大的数是「整张图」
MAP_RATIO = 1_937_454 / 960_000    # 大地图边长 / 原版边长
MARKER = "rift_skill"              # 被动参数里的标记：附加包代码看到它才把写死的距离也乘
MARKER_VALUE = round(K * 100)      # 百分比的整数：被动参数只能是整数（游戏按 i64 读）
MERGE_DIR = "merge"                # 英雄大地图版在 mod 里的文件夹；后缀见文件头：不能是 .data_champion
SOURCE_EXT = ".json"
SHARED_MIN = 300                   # 普攻里和技能一模一样的整段，至少这么长（紧凑 JSON 字符数）才算「同一段技能机制」
# 某些英雄（如普朗克）的技能守望块只挂在普攻里（未复制到 ult/skill 槽，避免重复放大文件体积），按外层 SwitchByBuff 标志识别并一起乘 1.3
ATTACK_SKILL_WATCH = {
    "league_gangplank": {"league_gangplank_init"},
}

# 每种效果节点里要乘的数（其余一律不动：伤害、时间、tick、y_offset 这些）
SCALE_KEYS = {
    "LinearProjectile": ("range", "speed"),
    "BackToCasterLinearProjectile": ("range", "speed"),
    "TargetProjectile": ("speed",),
    "TargetSplashProjectile": ("range", "speed"),
    "ParabolicProjectile": ("range",),
    "LineRangeProjectile": ("width", "length"),
    "RandomTarget": ("range",),
    "MoveToTarget": ("range", "speed"),
    "MoveTo": ("range", "speed"),
    "RushTime": ("range", "speed"),
    "RushMoveToBack": ("speed",),
    "Grab": ("speed",),
    "Knockback": ("speed",),
    "MoveBack": ("speed",),
    "Pull": ("speed",),
}
# 任何节点的 shape 里：圆的半径、扇形的半径（DirDot.range 是角度，不乘）、矩形的宽高；RangeEffect 往前偏移的距离
SHAPE_KEYS = {"Circle": ("radius",), "DirDot": ("radius",), "Rect": ("width", "height")}
APPLY_KEYS = {"Forward": ("offset",)}
ACTION_KEYS = ("range", "growth_range")
ALLOWED_LEAVES = {"range", "growth_range", "speed", "width", "length", "radius", "height", "offset"}

# The wall burst is part of Qiyana's terrain effect, not a unit-hit spark.
# Keep the two R visuals together when building from the actual packaged art.
QIYANA_R_SHEET = "league_qiyana_big"
QIYANA_R_TAGS = ("r_wave", "r_burst", "r_wall_wave", "r_wall_boom", "r_river_boom", "r_brush_boom", "q_grass_zone")
SINGED_POISON_SHEET = "league_singed_big"


def qiyana_r_art(league):
    """Return freshly packed frames, scaling only R's wind and terrain detonation visuals."""
    from PIL import Image

    name = league / "effects" / QIYANA_R_SHEET
    source = Path(str(name) + "#sheet.png")
    metadata = Path(str(name) + "#anim.fanim")
    if not source.is_file() or not metadata.is_file():
        return {}
    doc = load(metadata)
    atlas = Image.open(source).convert("RGBA")
    pictures = {}
    for tag, track in doc["anims"].items():
        scale = K if tag.removeprefix("hd_").removeprefix("lo_") in QIYANA_R_TAGS else 1
        for frame in track["frames"]:
            x, y, w, h = (round(frame["data"][axis]) for axis in "xywh")
            key = (x, y, w, h, scale)
            if key not in pictures:
                original = atlas.crop((x, y, x + w, y + h))
                pictures[key] = original if scale == 1 else original.resize((round(w * scale), round(h * scale)), Image.Resampling.NEAREST)
            frame["data"] = key
    x = y = gap = 3
    row = used = 0
    packed = {}
    for key, art in sorted(pictures.items(), key=lambda item: (-item[1].height, -item[1].width, item[0])):
        if x + art.width + gap > 2048:
            x, y, row = gap, y + row + gap, 0
        packed[key] = dict(x=x, y=y, w=art.width, h=art.height)
        x += art.width + gap
        row, used = max(row, art.height), max(used, x)
    if used > 2048 or y + row + gap > 2048:
        raise ValueError(f"{name} exceeds a 2048 px effect sheet")
    output = Image.new("RGBA", (used, y + row + gap))
    for key, box in packed.items():
        output.paste(pictures[key], (box["x"], box["y"]))
    for track in doc["anims"].values():
        for frame in track["frames"]:
            frame["data"] = packed[frame["data"]]
    png = io.BytesIO()
    output.save(png, "PNG", optimize=True)
    return {"#sheet.png": png.getvalue(), "#anim.fanim": json.dumps(doc, separators=(",", ":")).encode()}


def singed_poison_art(league):
    """Use the painted 1.3x trail with the matching League animation tracks."""
    suffixes = ("#sheet.png", "#anim.fanim")
    small = league / "effects"
    if not all((small / (SINGED_POISON_SHEET + suffix)).is_file() for suffix in suffixes):
        return {}
    big = ROOT / "assets" / "source" / "singed" / "bigmap"
    name = SINGED_POISON_SHEET + "#anim.fanim"

    def timings(doc):
        return {tag: [frame["duration"] for frame in track["frames"]]
                for tag, track in doc["anims"].items()}

    # Older League packs still use their matching art from the external manifest.
    if timings(load(small / name)) != timings(load(big / name)):
        return {}
    return {suffix: (big / (SINGED_POISON_SHEET + suffix)).read_bytes() for suffix in suffixes}


CURATED_EFFECTS = ROOT / "assets" / "source" / "bigmap" / "effects"


def effect_art_id(folder, name):
    """Identify a sheet by its frames, independent of the atlas packer's placement."""
    from PIL import Image

    path = folder / (name + "#sheet.png")
    timing = folder / (name + "#anim.fanim")
    if not path.is_file() or not timing.is_file():
        return None
    doc = load(timing)
    stamp = hashlib.sha256()
    with Image.open(path) as source:
        atlas = source.convert("RGBA")
        for tag in sorted(doc["anims"]):
            for frame in doc["anims"][tag]["frames"]:
                data = frame["data"]
                x, y, w, h = (round(data.pop(axis)) for axis in "xywh")
                stamp.update(f"{w}x{h}\n".encode())
                stamp.update(atlas.crop((x, y, x + w, y + h)).tobytes())
    stamp.update(json.dumps(doc, sort_keys=True, separators=(",", ":")).encode())
    return stamp.hexdigest()


def curated_effects(packs):
    """Use the rebuilt large-map sheets when the normal pack has the matching art."""
    manifest = load(CURATED_EFFECTS / "manifest.json")
    out = {}
    for pack, sheets in manifest.items():
        if pack not in packs:
            continue
        for name, expected in sheets.items():
            if effect_art_id(packs[pack] / "effects", name) == expected:
                out[pack, name] = {
                    ext: (CURATED_EFFECTS / pack / (name + ext)).read_bytes()
                    for ext in ("#sheet.png", "#anim.fanim")
                }
    return out


def is_num(v):
    return isinstance(v, (int, float)) and not isinstance(v, bool)


def scaled(v):
    """一个距离或速度在大地图版里的值。"""
    if v <= 0:
        return v
    f = MAP_RATIO if v >= MAP_WIDE else K
    if isinstance(v, int):
        return int(v * f + 0.5)
    return round(v * f, 3)


def _scale_node(node, hits):
    if isinstance(node, list):
        for x in node:
            _scale_node(x, hits)
        return
    if not isinstance(node, dict):
        return
    t = node.get("type") if isinstance(node.get("type"), str) else None
    for key in SCALE_KEYS.get(t, ()):
        if is_num(node.get(key)):
            node[key] = scaled(node[key])
            hits[f"{t}.{key}"] += 1
    shape = node.get("shape")
    if isinstance(shape, dict):
        for kind, keys in SHAPE_KEYS.items():
            inner = shape.get(kind)
            if isinstance(inner, dict):
                for key in keys:
                    if is_num(inner.get(key)):
                        inner[key] = scaled(inner[key])
                        hits[f"shape.{kind}.{key}"] += 1
    apply = node.get("apply_type")
    if isinstance(apply, dict):
        for kind, keys in APPLY_KEYS.items():
            inner = apply.get(kind)
            if isinstance(inner, dict):
                for key in keys:
                    if is_num(inner.get(key)):
                        inner[key] = scaled(inner[key])
                        hits[f"apply_type.{kind}.{key}"] += 1
    for k, v in node.items():
        if k not in ("shape", "apply_type") and isinstance(v, (dict, list)):
            _scale_node(v, hits)


_TABLE = None


def param_table():
    """{附加包名: {"scale": 要乘的被动参数, "keep": 不乘的}}：逐个附加包对着代码分出来的（2026-11-27，见文件里的说明）。"""
    global _TABLE
    if _TABLE is None:
        raw = json.loads(PARAMS_FILE.read_text(encoding="utf-8"))
        _TABLE = {ns: {"scale": set(v.get("scale", [])), "keep": set(v.get("keep", []))}
                  for ns, v in raw.items() if not ns.startswith("_")}
    return _TABLE


def passive_places(hero):
    """英雄里每个带 passive_ref 的被动：(在英雄里的路径, 那个 dict)。主被动 passive 之外还有 passive_skill2、passive_ult 这种。"""
    out = []

    def walk(n, path):
        if isinstance(n, dict):
            if isinstance(n.get("passive_ref"), str):
                out.append((path, n))
            for k, v in n.items():
                walk(v, path + (k,))
        elif isinstance(n, list):
            for i, v in enumerate(n):
                walk(v, path + (i,))

    walk(hero, ())
    return out


def scale_keys_of(passive):
    ns = passive["passive_ref"].split(":")[0]
    return param_table().get(ns, {}).get("scale", set())


def _canon(node):
    return json.dumps(node, sort_keys=True, ensure_ascii=False, separators=(",", ":"))


def shared_attack_paths(hero):
    """普攻效果树里和某个技能里一模一样的整段（守望、轮询这种谁先出手谁装上的块）的路径。
    技能里那份会乘 1.3，普攻里这份不跟着乘的话，同一个英雄这条命用哪份全看先出的是普攻还是技能。"""
    skill = set()

    def collect(n):
        if isinstance(n, dict):
            s = _canon(n)
            if len(s) > SHARED_MIN:
                skill.add(s)
            for v in n.values():
                collect(v)
        elif isinstance(n, list):
            for v in n:
                collect(v)

    for slot in SLOTS:
        if isinstance(hero.get(slot), dict):
            collect(hero[slot].get("effect"))
    watch_buffs = ATTACK_SKILL_WATCH.get(hero.get("id"), ())
    out = []

    def walk(n, path):
        if isinstance(n, dict):
            matched = _canon(n) in skill or (
                n.get("type") == "SwitchByBuff" and n.get("buff_name") in watch_buffs
            )
            if matched:
                probe = copy.deepcopy(n)
                c = collections.Counter()
                _scale_node(probe, c)
                if c:
                    out.append(path)
                    return
            for k, v in n.items():
                walk(v, path + (k,))
        elif isinstance(n, list):
            for i, v in enumerate(n):
                walk(v, path + (i,))

    a = hero.get("attack")
    if (skill or watch_buffs) and isinstance(a, dict):
        walk(a.get("effect"), ("attack", "effect"))
    return out


def _get(root, path):
    for k in path:
        root = root[k]
    return root


def to_big(hero):
    """一个英雄的大地图版（不改传进来的那份）和这次乘了哪些数。"""
    big = copy.deepcopy(hero)
    hits = collections.Counter()
    shared = shared_attack_paths(hero)
    for slot in SLOTS:
        a = big.get(slot)
        if not isinstance(a, dict):
            continue
        for key in ACTION_KEYS:
            if is_num(a.get(key)):
                a[key] = scaled(a[key])
                hits[f"action.{key}"] += 1
        _scale_node(a.get("effect"), hits)
    for path in shared:
        c = collections.Counter()
        _scale_node(_get(big, path), c)
        hits["attack.shared_with_skill"] += sum(c.values())
    for _, pas in passive_places(big):
        params = pas.get("params")
        if isinstance(params, dict):
            for key in sorted(scale_keys_of(pas)):
                if is_num(params.get(key)):
                    params[key] = scaled(params[key])
                    hits["passive.params"] += 1
        else:
            pas["params"] = params = {}
        params[MARKER] = MARKER_VALUE
        hits["marker"] += 1
    return big, hits


def non_int_params(hero):
    """被动参数里不是整数的（路径和值）：游戏按 i64 读 passive.params，一个小数就让整个英雄文件、连同存档里的副本都读不进去。"""
    out = []
    for path, pas in passive_places(hero):
        for k, v in (pas.get("params") or {}).items():
            if not isinstance(v, int) or isinstance(v, bool):
                out.append(f"{'/'.join(map(str, path + ('params', k)))} = {v!r}")
    return out


def check_big(small, big):
    """大地图版和原文件只能差在：技能里的距离 / 速度、表里分成 scale 的被动参数（每个都正好是 scaled(原数)），和每个被动
    多出来的标记；被动参数一个个都还得是整数。返回不对的地方。"""
    bad = [f"{x}: passive params must be integers (the game reads them as i64)" for x in non_int_params(big)]
    unmarked = copy.deepcopy(big)
    small_places = dict(passive_places(small))
    for path, pas in passive_places(unmarked):
        params = pas.get("params")
        if not isinstance(params, dict) or params.get(MARKER) != MARKER_VALUE:
            bad.append(f"{'/'.join(map(str, path))}: no {MARKER} marker")
            continue
        del params[MARKER]
        if not params and "params" not in small_places.get(path, {}):
            del pas["params"]
    scale_at = {path: scale_keys_of(p) for path, p in passive_places(small)}
    shared = shared_attack_paths(small)

    def cmp(a, b, path):
        if isinstance(a, dict) and isinstance(b, dict):
            if list(a) != list(b):
                bad.append(f"{'/'.join(map(str, path))}: keys differ")
                return
            for k in a:
                cmp(a[k], b[k], path + (k,))
        elif isinstance(a, list) and isinstance(b, list):
            if len(a) != len(b):
                bad.append(f"{'/'.join(map(str, path))}: list length differs")
                return
            for i, (x, y) in enumerate(zip(a, b)):
                cmp(x, y, path + (i,))
        elif a != b or type(a) is not type(b):
            in_skill = path and (path[0] in SLOTS or any(path[:len(s)] == s for s in shared)) \
                and path[-1] in ALLOWED_LEAVES
            in_params = len(path) >= 2 and path[-2] == "params" and path[-1] in scale_at.get(path[:-2], set())
            ok = (in_skill or in_params) and is_num(a) and is_num(b) and b == scaled(a)
            if not ok:
                bad.append(f"{'/'.join(map(str, path))}: {a!r} -> {b!r}")

    cmp(small, unmarked, ())
    return bad


def big_bytes(raw):
    """原文件的字节 -> (大地图版写进 mod 的字节, 原来的 JSON, 大地图版的 JSON, 乘了哪些数)。"""
    small = json.loads(raw.decode("utf-8-sig"))
    big, hits = to_big(small)
    return json.dumps(big, ensure_ascii=False, separators=(",", ":")).encode("utf-8") + b"\n", small, big, hits


def sha(b):
    return hashlib.sha256(b).hexdigest()


def load(p):
    return json.loads(Path(p).read_text(encoding="utf-8-sig"))


# ---------------------------------------------------------------- build

def pack_heroes(name, d):
    """一个包里的英雄：{asset 路径: (文件, 换成的 asset 路径或 None)}。合集的是它 mod.override_info 盖掉的那些英雄副本。"""
    out = {}
    if name == "league_addons":
        for key, v in load(d / "mod.override_info").items():
            if v.get("type") != "override" or "/champion/" not in key:
                continue
            target = v["remapping"]                       # asset/league_addons/override/<英雄>
            f = d / Path(*target.split("/")[2:]).with_suffix(".data_champion")
            if not f.is_file():
                sys.exit(f"{name}: {key} -> {target}, but {f} is missing")
            out[key] = (f, target)
        return out
    for f in sorted((d / "champion").glob("*.data_champion")):
        out[f"asset/{name}/champion/{f.stem}"] = (f, None)
    return out


def hero_entries(key, target, source):
    """一个英雄在 mod.override_info 里的那条：把大地图版合并进游戏真正用的那个英雄资源。合集盖过的英雄只合并进合集那份
    （主包那份加载时被它顶掉；合集改过结构的 9 个英雄，主包那份多出来的键合并不掉）；别的英雄合并进包里那份。
    目标不在（包没装、没开）游戏就跳过这条，不会多出英雄。"""
    return {target or key: {"remapping": source, "type": "merge"}}


def fx_entries(fx_dir, packs):
    """big_fx 里做好的大图集，只要这次给了的包：[(包, 图集名, manifest 那条)]。"""
    man = load(fx_dir / "manifest.json")
    out = []
    for stem, rep in sorted(man.items()):
        if "big_sha" not in rep or "error" in rep:
            continue
        pack, sub, name = stem.split("/")
        if pack in packs and sub == "effects":
            out.append((pack, name, rep))
    return out


def build(a):
    packs = {}
    for spec in a.pack:
        name, _, d = spec.partition("=")
        if name not in PACKS or not d:
            sys.exit(f"--pack {spec}: want NAME=DIR with NAME one of {', '.join(PACKS)}")
        packs[name] = Path(d)
    for need in ("league", "league_addons"):
        if need not in packs:
            sys.exit(f"--pack {need}=DIR is needed (the mod depends on it)")
    out = Path(a.out)
    if out.exists():
        sys.exit(f"{out} already exists")
    tmp = out.with_name(out.name + ".building")
    if tmp.exists():
        shutil.rmtree(tmp)
    override, total, n_heroes, problems = {}, collections.Counter(), 0, []
    # 英雄：league 包的，合集盖掉的换成合集那份（加载时就是那份），再加别的包的
    heroes = {}
    for name in ("league", "league_addons", "tft", "ragnarok", "abysspact"):
        if name in packs:
            for key, (f, target) in pack_heroes(name, packs[name]).items():
                heroes[key] = (name, f, target)
    for key, (src, f, target) in sorted(heroes.items()):
        pack, hero_id = key.split("/")[1], key.rsplit("/", 1)[1]
        raw = f.read_bytes()
        big_raw, small, big, hits = big_bytes(raw)
        bad = check_big(small, big)
        if bad:
            problems.append(f"{key} ({f}): " + "; ".join(bad[:5]))
            continue
        rel = f"{MERGE_DIR}/{pack}/{hero_id}"
        dst = tmp / (rel + SOURCE_EXT)
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_bytes(big_raw)
        override.update(hero_entries(key, target, f"asset/{ID}/{rel}"))
        total.update(hits)
        n_heroes += 1
    if problems:
        shutil.rmtree(tmp, ignore_errors=True)
        sys.exit("hero files that do not scale cleanly (nothing written):\n  " + "\n  ".join(problems[:20]))
    # 特效图：做大图时用的原图要和这次要盖的一样，不一样就是后来又改过（重做 big_fx）
    fx_dir = Path(a.fx)
    stale, n_fx = [], 0
    authored = curated_effects(packs)
    authored.update({
        ("league", QIYANA_R_SHEET): qiyana_r_art(packs["league"]),
        ("league", SINGED_POISON_SHEET): singed_poison_art(packs["league"]),
    })
    for (pack, name), art in authored.items():
        for suffix, data in art.items():
            dst = tmp / "fx" / pack / (name + suffix)
            dst.parent.mkdir(parents=True, exist_ok=True)
            dst.write_bytes(data)
            tag = suffix.split(".")[0]
            override[f"asset/{pack}/effects/{name}{tag}"] = {
                "remapping": f"asset/{ID}/fx/{pack}/{name}{tag}", "type": "override",
            }
        n_fx += bool(art)
    for pack, name, rep in fx_entries(fx_dir, packs):
        if authored.get((pack, name)):
            continue
        parts = {}
        for x in ("#sheet.png", "#anim.fanim"):
            small_f = packs[pack] / "effects" / (name + x)
            big_f = fx_dir / pack / "effects" / (name + x)
            if not small_f.is_file():
                break
            parts[x] = (small_f, big_f)
        if len(parts) != 2:
            continue                                       # 这个包这次没有这张图
        if any(sha(s.read_bytes()) != rep["src_sha"][x] for x, (s, _) in parts.items()):
            stale.append(f"{pack}/{name}")
            continue
        for x, (_, big_f) in parts.items():
            data = big_f.read_bytes()
            if sha(data) != rep["big_sha"][x]:
                sys.exit(f"{big_f}: not the big sheet the manifest records")
            dst = tmp / "fx" / pack / (name + x)
            dst.parent.mkdir(parents=True, exist_ok=True)
            dst.write_bytes(data)
            tag = x.split(".")[0]                          # #sheet / #anim
            override[f"asset/{pack}/effects/{name}{tag}"] = {"remapping": f"asset/{ID}/fx/{pack}/{name}{tag}",
                                                            "type": "override"}
        n_fx += 1
    if stale and not a.allow_stale:
        shutil.rmtree(tmp, ignore_errors=True)
        sys.exit(f"{len(stale)} effect sheets changed since their big version was made (rebuild them with "
                 f"D:/TFM2-Workshop/rift_skill/fx_big.py build, or pass --allow-stale to leave them at 1x):\n  "
                 + "\n  ".join(stale[:30]))
    with open(tmp / "mod.override_info", "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(dict(sorted(override.items())), ensure_ascii=False, indent=2) + "\n")
    deps = [{"mod_id": "base", "version": ">=0.4.11"}]
    for name in ("league", "league_addons"):
        v = load(packs[name] / "mod.mod_info").get("version", "0.0.0")
        deps.append({"mod_id": name, "version": f">={v}"})
    info = {
        "author": "BoDUD",
        "dependencies": deps,
        "description": ("For Rin's big Summoner's Rift map: our heroes' skill ranges, areas, projectiles and dashes x1.3, "
                        "and the pictures that show a skill's range 1.3x bigger. Needs League of Legends Heroes and its "
                        "Add-ons; TFT, Ragnarok and Abyss Pact heroes get it too when those packs are installed, packs "
                        "you do not have are left alone. Takes effect in a new career (a running career keeps its "
                        "heroes). 在 Rin 的召唤师峡谷大地图上用：我们英雄的技能距离、范围、弹道和冲刺 x1.3，表示技能范围的特效图"
                        "也放大 1.3 倍。需要英雄联盟英雄包和附加包；装了云顶、终末、渊契包的话它们的英雄也一起放大，没装的包不受"
                        "影响。新开的生涯才生效（开着的生涯还是原来的英雄）。"),
        "mod_id": ID,
        "name": NAME,
        "version": a.version,
    }
    with open(tmp / "mod.mod_info", "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(info, ensure_ascii=False, indent=2) + "\n")
    os.replace(tmp, out)
    print(f"{out}: {n_heroes} heroes ({', '.join(f'{p} {sum(1 for k in heroes if heroes[k][0] == p)}' for p in packs)}), "
          f"{n_fx} effect sheets, {n_heroes} merges + {len(override) - n_heroes} remaps"
          + (f"; {len(stale)} stale sheets left at 1x: {', '.join(stale[:8])}" if stale else ""))
    print("  scaled: " + ", ".join(f"{k} {n}" for k, n in total.most_common()))


# ---------------------------------------------------------------- check (CI)

def repo_hero_files():
    for pack in ("league", "tft", "ragnarok", "abysspact"):
        yield from sorted((ROOT / pack / "champion").glob("*.data_champion"))
    yield from sorted((ROOT / "addons").glob("league_*/override/*.data_champion"))


def check(_a):
    table = param_table()
    both = [(ns, k) for ns, v in table.items() for k in v["scale"] & v["keep"]]
    missing = collections.defaultdict(dict)
    floats = []
    n = 0
    for f in repo_hero_files():
        hero = json.loads(f.read_bytes().decode("utf-8-sig"))
        floats += [f"{f.relative_to(ROOT).as_posix()}: {x}" for x in non_int_params(hero)]
        for _, pas in passive_places(hero):
            ns = pas["passive_ref"].split(":")[0]
            known = table.get(ns, {"scale": set(), "keep": set()})
            for k, v in (pas.get("params") or {}).items():
                n += 1
                if k == MARKER:
                    missing[ns][k] = f"{v} (the marker belongs only in the built mod, not in the repo's hero files)"
                elif k not in known["scale"] and k not in known["keep"]:
                    missing[ns][k] = v
    if floats:
        sys.exit("passive params that are not integers (the game reads passive.params as i64: the hero and every save "
                 "copy of it stop loading):\n  " + "\n  ".join(floats[:20]))
    if both:
        sys.exit("bigmap_params.json: keys in both scale and keep: " + ", ".join(f"{ns}.{k}" for ns, k in both))
    if missing:
        lines = [f"{ns}: " + ", ".join(f"{k}={v}" for k, v in sorted(kv.items())) for ns, kv in sorted(missing.items())]
        sys.exit("passive params not classified for the big-map mod - put each key into tools/kit/bigmap_params.json, "
                 "under \"scale\" if it is a skill distance or speed (it gets x1.3 with the skills), else under \"keep\":\n  "
                 + "\n  ".join(lines))
    print(f"bigmap: {n} passive params of our heroes, every one classified ({sum(len(v['scale']) for v in table.values())} "
          f"scaled)")


# ---------------------------------------------------------------- selftest

def selftest(_a=None):
    global _TABLE
    saved, _TABLE = _TABLE, {"league_test": {"scale": {"q_len", "q_w"}, "keep": {"q_dmg", "q_t"}},
                             "league_test_e": {"scale": {"e_reach"}, "keep": set()}}
    try:
        tree = {
            "id": "league_test",
            "attack": {"range": 55000, "effect": {"type": "LinearProjectile", "range": 60000, "speed": 3000}},
            "skill": {"range": 60000, "duration": 30, "effect": {"type": "Combine", "effects": [
                {"type": "LinearProjectile", "range": 64000, "speed": 9200, "y_offset": -9500,
                 "shape": {"Circle": {"radius": 9500}}, "effect": {"type": "Attack", "damage": 80}},
                {"type": "RangeEffect", "shape": {"DirDot": {"radius": 55000, "range": 450}},
                 "apply_type": {"Forward": {"offset": 12000}}},
                {"type": "RandomTarget", "range": 960000},
                {"type": "MoveToTarget", "range": 45000, "speed": 4000},
                {"type": "Delayed", "tick": 30, "effect": {"type": "Knockback", "speed": 2000, "tick": 10}},
                {"type": "AddBuff", "buff_state": {"radius_mult": 30, "move_speed_mult": -20,
                                                   "duration": {"Time": {"tick": 60}}}},
            ]}},
            "ult": {"range": 0, "effect": {"type": "LineRangeProjectile", "width": 15400, "length": 28600, "delay": 10}},
            "passive": {"passive_ref": "league_test:p", "params": {"q_len": 95000, "q_w": 6000, "q_dmg": 105, "q_t": 60}},
            "passive_skill2": {"passive_ref": "league_test_e:e"},
        }
        big, hits = to_big(tree)
        e = big["skill"]["effect"]["effects"]
        assert big["attack"] == tree["attack"], "普攻不该动"
        assert big["skill"]["range"] == 78000 and big["skill"]["duration"] == 30
        assert e[0]["range"] == 83200 and e[0]["speed"] == 11960 and e[0]["y_offset"] == -9500
        assert e[0]["shape"]["Circle"]["radius"] == 12350 and e[0]["effect"]["damage"] == 80
        assert e[1]["shape"]["DirDot"] == {"radius": 71500, "range": 450}
        assert e[1]["apply_type"]["Forward"]["offset"] == 15600
        assert e[2]["range"] == 1937454, e[2]                       # 整张图 -> 整张大地图
        assert e[3] == {"type": "MoveToTarget", "range": 58500, "speed": 5200}
        assert e[4]["tick"] == 30 and e[4]["effect"] == {"type": "Knockback", "speed": 2600, "tick": 10}
        assert e[5] == tree["skill"]["effect"]["effects"][5], "buff 不该动"
        assert big["ult"]["range"] == 0 and big["ult"]["effect"]["width"] == 20020 and big["ult"]["effect"]["delay"] == 10
        assert big["passive"]["params"] == {"q_len": 123500, "q_w": 7800, "q_dmg": 105, "q_t": 60, MARKER: 130}, big["passive"]
        assert big["passive_skill2"] == {"passive_ref": "league_test_e:e", "params": {MARKER: 130}}, big["passive_skill2"]
        assert not non_int_params(big), "被动参数都是整数"
        wrong = copy.deepcopy(big)
        wrong["passive"]["params"][MARKER] = 1.3
        assert any("integers" in x for x in check_big(tree, wrong)), "小数的被动参数要报（游戏读不进去）"
        assert not check_big(tree, big), check_big(tree, big)
        assert to_big(tree)[0] == big                               # 同一份原文件每次乘出来一样
        wrong = copy.deepcopy(big)
        wrong["skill"]["duration"] = 31
        assert check_big(tree, wrong), "核对要能抓到不该改的数"
        wrong = copy.deepcopy(big)
        wrong["passive"]["params"]["q_dmg"] = 136
        assert check_big(tree, wrong), "表外的参数改了要报"
        wrong = copy.deepcopy(big)
        del wrong["passive"]["params"][MARKER]
        assert check_big(tree, wrong), "少了标记要报"
        # 普攻和技能里一模一样的整段守望块：两份一起乘；普攻自己的东西不动
        watch = {"type": "AddCasted", "period": 30, "duration": 1000000, "effect": {"type": "Combine", "effects": [
            {"type": "RangeEffect", "shape": {"Circle": {"radius": 36000}}, "target": "Enemy",
             "effect": {"type": "AddCasterBuff", "buff_state": {"name": "watch_hit_" + "x" * 200,
                                                                 "duration": {"Time": {"tick": 2}}}}}]}}
        hero3 = {"id": "league_test3",
                 "attack": {"range": 55000, "effect": {"type": "Combine", "effects": [
                     copy.deepcopy(watch), {"type": "TargetProjectile", "speed": 6500, "y_offset": -9000}]}},
                 "skill": {"range": 60000, "effect": {"type": "Combine", "effects": [copy.deepcopy(watch)]}}}
        b3, _ = to_big(hero3)
        assert b3["attack"]["range"] == 55000
        assert b3["attack"]["effect"]["effects"][0]["effect"]["effects"][0]["shape"]["Circle"]["radius"] == 46800
        assert b3["attack"]["effect"]["effects"][1]["speed"] == 6500, "普攻自己的弹道不动"
        assert b3["skill"]["effect"]["effects"][0] == b3["attack"]["effect"]["effects"][0]
        assert not check_big(hero3, b3), check_big(hero3, b3)
        assert MARKER not in json.dumps(b3), "没有被动的英雄不加标记"
        # 普朗克挂在 attack 里的 init 守望块（E 桶 / R 炮幕）也跟着乘 1.3，普攻自己的弹道不动
        gp_watch = {"type": "SwitchByBuff", "buff_name": "league_gangplank_init",
                    "effect_buff": {"type": "Combine", "effects": []},
                    "effect_none": {"type": "RangeProjectile", "shape": {"Circle": {"radius": 30000}}}}
        hero_gp = {"id": "league_gangplank",
                   "attack": {"range": 26000, "effect": {"type": "Combine", "effects": [
                       gp_watch, {"type": "TargetProjectile", "speed": 6000}]}},
                   "ult": {"range": 400000, "effect": {"type": "Combine", "effects": []}}}
        b_gp, _ = to_big(hero_gp)
        assert b_gp["attack"]["range"] == 26000
        assert b_gp["attack"]["effect"]["effects"][0]["effect_none"]["shape"]["Circle"]["radius"] == 39000
        assert b_gp["attack"]["effect"]["effects"][1]["speed"] == 6000, "普朗克普攻自身不动"
        assert not check_big(hero_gp, b_gp), check_big(hero_gp, b_gp)
        # override_info 里的条目：合集盖过的英雄只合并进合集那份，别的合并进包里那份；都是 merge，不是换路径
        src = f"asset/{ID}/{MERGE_DIR}/league/league_test"
        assert hero_entries("asset/league/champion/league_test", None, src) == \
            {"asset/league/champion/league_test": {"remapping": src, "type": "merge"}}
        assert hero_entries("asset/league/champion/league_test", "asset/league_addons/override/league_test", src) == \
            {"asset/league_addons/override/league_test": {"remapping": src, "type": "merge"}}, "合集盖过的只合并进合集那份"
        assert SOURCE_EXT != ".data_champion", "源文件不能让游戏登记成英雄"
    finally:
        _TABLE = saved
    print(f"bigmap selftest OK ({sum(hits.values())} numbers in the test hero)")


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="action", required=True)
    b = sub.add_parser("build")
    b.add_argument("out")
    b.add_argument("--pack", action="append", default=[], help="NAME=DIR, NAME one of " + ", ".join(PACKS))
    b.add_argument("--fx", default=str(DEFAULT_FX))
    b.add_argument("--version", default="0.2.0")
    b.add_argument("--allow-stale", action="store_true")
    sub.add_parser("check")
    sub.add_parser("selftest")
    a = ap.parse_args()
    {"build": build, "check": check, "selftest": selftest}[a.action](a)


if __name__ == "__main__":
    main()
