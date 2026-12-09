#!/usr/bin/env python3
"""莫德凯撒领域单挑的表：每个英雄三个技能大概打多少、冷却多久，和他在漩涡旁边的傀儡（联盟包的英雄）。

    python tools/kit/morde_duel_table.py           # 写 addons/league_mordekaiser/src/duel.rs
    python tools/kit/morde_duel_table.py --check   # 和英雄数据、图集对不上就 exit 1
    python tools/kit/morde_duel_table.py --show league_garen   # 看一个英雄算出来的数

用户 2026-12-09：「看得见的单挑……动作和伤害跟着后台的结算走，伤害改成接近他们真实技能的数值」。领域里两人都被放逐，
单挑由附加包算（league_mordekaiser）：普攻照旧走引擎的普攻伤害，技能按这张表——每个技能冷却好了就放一次。

一个技能放一次打一个人多少：从英雄数据的 skill / skill2 / ult 的效果树里把伤害加起来——
  - Attack：物理，damage + attack_ratio% 攻击力；ApAttack：魔法，damage + attack_ratio% 法强；FixedAttack：真实，damage +
    attack_ratio% 攻击力。attack_ratio 没写就是 100（.claude/skills/tfm2-hero-mod/references/champion-data.md）。三种都
    可以带 hp_ratio%（施法者最大生命），Attack / FixedAttack 还可以带 target_hp_ratio%（目标最大生命）；
  - Combine、Delayed、范围、投射物（applied_effects + end_effects）、冲刺落点：子效果相加；
  - SwitchByBuff（有没有某个 buff）、SwitchByLevel3：取有伤害的那几支里最小的（两支都没伤害才是 0）。叠层、强化、
    分身这类用一串分支写，每支取大的再加起来会把互斥的情况全加在一起（劫的大招算出两百多万）；只走「没有 buff」那支
    又会漏掉辛德拉大招这种伤害全在「有法球」那支里的；
  - 一个技能放一次最多 CAP（按 攻击 100 / 法强 100 / 生命 2000 算），超过的整份按比例缩下来（阿狸 Q 的来回、
    几个投射物叠在一起会算多）；冷却最短 CD_FLOOR（4 秒）；
  - AddCasted（持续伤害）：每跳的效果 × 持续时间 / 间隔。
这只是放一次大概多少：同一技能打到几个人、额外条件（斩杀、叠层）都不算。

傀儡：联盟包每个英雄自己图集里的 idle_base（没有就 idle）、attack、skill，附加包副本里登记成
league_mordekaiser_rp_<id 去掉 league_>_<idle|attack|skill>（tools/kit/build_mordekaiser.py --native，播在点上）；
表里记三个动作各多少 tick（图集里帧时长加起来），附加包按它接着播下一段。别的包（云顶、终末、渊契）和原版英雄没有傀儡，
只用他们的伤害（云顶、终末、渊契的数据在仓库里，原版英雄按普攻算）。
"""
import argparse
import glob
import json
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "addons", "league_mordekaiser", "src", "duel.rs")
PACKS = ("league", "tft", "ragnarok", "abysspact")
SLOTS = ("skill", "skill2", "ult")
ACTS = (("idle", ("idle_base", "idle")), ("attack", ("attack",)), ("skill", ("skill",)))
KINDS = ("phys", "magic", "fixed")
REF = {"ad": 100, "ap": 100, "hp": 2000, "thp": 2000}   # 比两支哪支打得多、卡上限时用的面板
CAP = 500
CD_FLOOR = 240     # 冷却最短 4 秒：数据里有 1 秒冷却、伤害却按整段算的（瑟庄妮），单挑里会刷屏
TICK = 1000 / 60


def zero():
    return {k: [0.0, 0.0, 0.0, 0.0] for k in KINDS}       # 每种：基础、比例%、自身生命%、目标生命%


def add(a, b, times=1.0):
    for k in KINDS:
        for i in range(4):
            a[k][i] += b[k][i] * times
    return a


def ref(p):
    """按参考面板算这份伤害有多少（比较分支用）。"""
    stat = {"phys": REF["ad"], "magic": REF["ap"], "fixed": REF["ad"]}
    return sum(v[0] + v[1] * stat[k] / 100 + v[2] * REF["hp"] / 100 + v[3] * REF["thp"] / 100 for k, v in p.items())


def damage_of(node):
    """一个效果（树）放一次打一个人的伤害组成。"""
    out = zero()
    if isinstance(node, list):
        for x in node:
            add(out, damage_of(x))
        return out
    if not isinstance(node, dict):
        return out
    t = node.get("type")
    kind = {"Attack": "phys", "ApAttack": "magic", "FixedAttack": "fixed"}.get(t)
    if kind:
        out[kind][0] += float(node.get("damage", 0))
        out[kind][1] += float(node.get("attack_ratio", 100))
        out[kind][2] += float(node.get("hp_ratio", 0))
        if kind != "magic":
            out[kind][3] += float(node.get("target_hp_ratio", 0))
        return out
    if t in ("SwitchByBuff", "SwitchByLevel3"):
        keys = ("effect_buff", "effect_none") if t == "SwitchByBuff" else ("effect_level3", "effect_start")
        hits = [d for d in (damage_of(node.get(k, {})) for k in keys) if ref(d) > 0]
        return min(hits, key=ref) if hits else out
    if t == "AddCasted":
        period = max(1, int(node.get("period", 1)))
        times = max(1, int(node.get("duration", period)) // period)
        return add(out, damage_of(node.get("effects", [])), times)
    for k, v in node.items():
        if k == "buff_state":
            continue
        if isinstance(v, (dict, list)):
            add(out, damage_of(v))
    return out


def heroes():
    """仓库里每个英雄的数据：[(id, 包, 数据)]，按 id 排。"""
    out = []
    for pack in PACKS:
        for f in glob.glob(os.path.join(ROOT, pack, "champion", f"{pack}_*.data_champion")):
            hid = os.path.basename(f).split(".")[0]
            out.append((hid, pack, json.load(open(f, encoding="utf-8-sig"))))
    return sorted(out)


def puppet_of(hid, pack):
    """联盟包英雄的傀儡：{动作: (图集里的 tag, tick 数)}；没有图集、少动作的 None。"""
    if pack != "league":
        return None
    fanim = os.path.join(ROOT, "league", "champions", f"{hid}#anim.fanim")
    if not os.path.isfile(fanim):
        return None
    anims = json.load(open(fanim, encoding="utf-8-sig"))["anims"]
    out = {}
    for act, tags in ACTS:
        tag = next((t for t in tags if t in anims), None)
        if tag is None:
            return None
        ms = sum(f["duration"] for f in anims[tag]["frames"]) * 1000
        out[act] = (tag, max(1, round(ms / TICK)))
    return out


def puppets():
    """[(英雄 id, {动作: tag})]：build_mordekaiser.py 登记傀儡用。"""
    out = []
    for hid, pack, _ in heroes():
        p = puppet_of(hid, pack)
        if p:
            out.append((hid, {act: tag for act, (tag, _) in p.items()}))
    return out


def rows():
    out = []
    for hid, pack, data in heroes():
        slots = []
        for s in SLOTS:
            sk = data.get(s) or {}
            d = damage_of(sk.get("effect", {}))
            r = ref(d)
            if r > CAP:
                for k in KINDS:
                    d[k] = [x * CAP / r for x in d[k]]
            slots.append((max(CD_FLOOR, int(sk.get("cooltime", 0))), d))
        p = puppet_of(hid, pack)
        out.append((hid, [p[a][1] for a, _ in ACTS] if p else None, slots))
    return out


def part(v):
    return "P(" + ", ".join(str(int(round(x))) for x in v) + ")"


def render(rs):
    lines = [
        "//! 莫德凯撒领域单挑的表：tools/kit/morde_duel_table.py 生成，别手改（英雄数据或图集改了重跑；CI 不查，测试查）。",
        "//! 每个英雄：傀儡三个动作（待机、普攻、技能）各多少 tick（没有傀儡是 None），三个技能（skill、skill2、ult）的冷却和",
        "//! 放一次打一个人的伤害：物理、魔法、真实各一份（基础、比例%、自身最大生命%、目标最大生命%）。",
        "",
        "/// 一种伤害：基础 + 比例%（物理、真实按攻击力，魔法按法强）+ 自身最大生命% + 目标最大生命%。",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]",
        "pub struct Part {",
        "    pub base: u32,",
        "    pub ratio: u32,",
        "    pub hp: u32,",
        "    pub target_hp: u32,",
        "}",
        "",
        "#[allow(non_snake_case)]",
        "const fn P(base: u32, ratio: u32, hp: u32, target_hp: u32) -> Part {",
        "    Part { base, ratio, hp, target_hp }",
        "}",
        "",
        "/// 一个技能：冷却（tick）和放一次的物理、魔法、真实伤害。",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]",
        "pub struct Slot {",
        "    pub cd: u32,",
        "    pub phys: Part,",
        "    pub magic: Part,",
        "    pub fixed: Part,",
        "}",
        "",
        "#[allow(non_snake_case)]",
        "const fn S(cd: u32, phys: Part, magic: Part, fixed: Part) -> Slot {",
        "    Slot { cd, phys, magic, fixed }",
        "}",
        "",
        "/// 一个英雄：id、傀儡三个动作的 tick（待机、普攻、技能），三个技能。",
        "pub type Duelist = (&'static str, Option<[u32; 3]>, [Slot; 3]);",
        "",
        "/// 按 id 排好（二分查找）。",
        "#[rustfmt::skip]",
        "pub const DUELISTS: &[Duelist] = &[",
    ]
    for hid, pup, slots in rs:
        pp = f"Some([{', '.join(map(str, pup))}])" if pup else "None"
        ss = ", ".join(f"S({cd}, {part(d['phys'])}, {part(d['magic'])}, {part(d['fixed'])})" for cd, d in slots)
        lines.append(f'    ("{hid}", {pp}, [{ss}]),')
    lines.append("];")
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--show")
    a = ap.parse_args()
    rs = rows()
    if a.show:
        for hid, pup, slots in rs:
            if hid == a.show:
                print(hid, "puppet ticks", pup)
                for s, (cd, d) in zip(SLOTS, slots):
                    print(f"  {s:6} cd {cd:5}  " + "  ".join(f"{k} {[round(x) for x in d[k]]}" for k in KINDS if any(d[k]))
                          + f"  (ref {ref(d):.0f})")
        return
    text = render(rs)
    if a.check:
        have = open(OUT, encoding="utf-8").read() if os.path.isfile(OUT) else ""
        if have != text:
            print(f"{os.path.relpath(OUT, ROOT)}: not what this writes - run it again")
            sys.exit(1)
        print(f"{os.path.relpath(OUT, ROOT)}: up to date ({len(rs)} heroes)")
        return
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print(f"wrote {os.path.relpath(OUT, ROOT)}: {len(rs)} heroes, {sum(1 for r in rs if r[1])} with a puppet")


if __name__ == "__main__":
    main()
