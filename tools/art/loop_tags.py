#!/usr/bin/env python3
"""要一直转、一直播的强制动作，标签名得以 loop 结尾：给这类动作补一个循环标签，帧和原来的一样。

    python tools/art/loop_tags.py            # 把 LOOPS 里列的标签补进各英雄的 #anim.fanim
    python tools/art/loop_tags.py --check    # 有一个没补、或者和原标签对不上就退出 1（CI 跑）
    python tools/art/loop_tags.py --scan     # 列出数据里「强制动作给的时间比动作本身长很多、名字又不循环」的地方

游戏画身体时按「动画名 + 动画时间」取帧（0.8.0 的身体绘制 rva 0x26c0020，取帧 rva 0x2730500）。名字是 `run`，或者以 `idle`、
`run`、`loop` 结尾，或者正好是 `ult_carry`、`skill2_hold`，时间对一圈的总时长取余，循环着播；别的名字播到最后一帧就停在
那一帧。所以数据里 `CasterAnimation`（附加包给单位的强制动作也一样）给的时间比动作本身长时，名字不以 loop 结尾就只播一遍，
剩下的时间定在最后一帧。

用户 2026-12-12：「猴子放大时候模型为什么不转动 只有特效 本体和分身的模型都不转动」。悟空的 `spin` 一圈 8 帧 0.304 秒，大招要
转 2 秒（120 tick）：转了 0.3 秒就定住，剩下 1.7 秒只有特效在动。分身是附加包生成的单位，强制动作也是 `spin`，一样定住。
（10 月两次改的都是「冲刺把动作冻住」，没查到取帧这一层。）

这里只加标签，不动像素：`spin_loop` 的帧就是 `spin` 的帧（同一批格子、同样的时长），`hd_`、`lo_` 两套一起加，紧跟在原标签
后面。原来的标签留着：旧存档里的英雄副本还写着它。打包时同样的格子只存一份，图不会变大。

流水线重跑（rig、ppu_restyle、ppu_hd、hero_reels、inbetween 这些）以后再跑一遍这个；CI 用 --check 看着。
"""
import argparse
import glob
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
PREFIXES = ("", "hd_", "lo_")
# 包 -> 英雄 -> {循环标签: 照着哪个标签}
LOOPS = {
    "league": {
        "league_akshan": {"e_swing_loop": "e_swing"},      # 骄行荡寇：荡 84 tick，一圈 0.230 秒
        "league_wukong": {"spin_loop": "spin"},            # 大闹天宫：转 120 tick，一圈 0.304 秒
        "league_belveth": {"skill_e_loop": "skill_e"},     # 皇室漩涡：90 tick，一圈 0.300 秒
        "league_nunu": {
            "skill_roll_loop": "skill_roll",               # 史上最大雪球：推球 90 tick，一圈 0.380 秒
            "ult_loop": "ult",                             # 绝对零度：蓄力 100/150 tick，一圈 0.500 秒
        },
        "league_skarner": {"skill2_loop": "skill2"},       # 以绪塔尔冲击：冲锋 44 tick，一圈 0.340 秒
        "league_galio": {"w_charge_loop": "w_charge"},     # 杜朗护盾：蓄力 50 tick，一圈 0.400 秒
        "league_zac": {"skill2_fly_loop": "skill2_fly"},   # 橡筋弹弓：腾空 60 tick，一圈 0.400 秒
        "league_jarvaniv": {"skill_dash_loop": "skill_dash"},  # EQ 冲刺：40 tick，一圈 0.320 秒
        "league_pantheon": {"e_hold_loop": "e_hold"},      # 神佑枪阵：持续举盾 90 tick，一圈 0.500 秒
        "league_blitzcrank": {"q_pull_loop": "q_pull"},    # 机械飞爪：出钩回拉 60 tick，一圈 0.400 秒
        "league_briar": {"ult_fly_loop": "ult_fly"},       # 必死无疑：大招飞扑 60 tick，一圈 0.400 秒
        "league_jhin": {"ult_aim_loop": "ult_aim"},        # 完美谢幕：架枪瞄准 300/330 tick，一圈 1.000 秒
        "league_quinn": {"ult_ride_loop": "ult_ride"},     # 深入敌后：骑鹰飞掠 240 tick，一圈 0.400 秒
        "league_rammus": {"skill_roll_loop": "skill_roll"},  # 动力冲刺：翻滚冲锋 120 tick，一圈 1.200 秒
        "league_sylas": {"ult_dash_loop": "ult_dash"},     # 偷取冲刺型大招：锁链突进 60-70 tick，一圈 0.380 秒
    },
    "tft": {
        "tft_shiohyu": {"dash_loop": "dash"},              # 玉龙突进：60 tick，一圈 0.320 秒
        "tft_sevika": {"dash_loop": "dash"},               # 塞薇卡突进：70 tick，一圈 0.400 秒
        "tft_renni": {"charge_loop": "charge"},            # 荏妮链锯冲锋：50 tick，一圈 0.400 秒
        "tft_baronnashor": {"dig_loop": "dig"},            # 纳什男爵钻地：60 tick，一圈 0.400 秒
    },
}
# --scan 用：强制动作比自己的帧长出这么多才算（短一点的是摆个姿势收尾，不算毛病）
SCAN_MORE_TICKS = 20
SCAN_TIMES = 1.5
TICKS_A_SECOND = 60


def loops(name):
    """游戏循环着播这个名字的动作吗（0.8.0 身体绘制里的判断）。"""
    return name == "run" or name.endswith(("idle", "run", "loop")) or name in ("ult_carry", "skill2_hold")


def sheet_path(pack, hero):
    return os.path.join(ROOT, pack, "champions", f"{hero}#anim.fanim")


def with_loops(anims, pairs, where):
    """补好循环标签的标签表（新标签紧跟在原标签后面），和出的问题。"""
    problems = []
    for new, src in pairs.items():
        if not loops(new):
            problems.append(f"{where}: {new} 不以 idle / run / loop 结尾，游戏不会循环播")
        if src not in anims:
            problems.append(f"{where}: 没有 {src} 这个标签")
        elif len(anims[src].get("frames", [])) < 2:
            problems.append(f"{where}: {src} 只有一帧，用不着循环")
    if problems:
        return anims, problems
    made = {p + new for new in pairs for p in PREFIXES}
    out = {}
    for tag, a in anims.items():
        if tag in made:
            continue                                 # 旧的一份丢掉，照原标签重新放
        out[tag] = a
        for new, src in pairs.items():
            for p in PREFIXES:
                if tag == p + src:
                    out[p + new] = json.loads(json.dumps(a))
    return out, problems


def fix_file(pack, hero, pairs):
    """一个英雄的 .fanim：返回 (要写回去的文本或 None, 问题)。"""
    path = sheet_path(pack, hero)
    if not os.path.exists(path):
        return None, [f"{pack}/{hero}: 没有 {os.path.relpath(path, ROOT)}"]
    text = open(path, encoding="utf-8-sig", newline="").read()
    fanim = json.loads(text)
    anims, problems = with_loops(fanim["anims"], pairs, f"{pack}/{hero}")
    if problems:
        return None, problems
    fanim["anims"] = anims
    out = json.dumps(fanim, ensure_ascii=False, separators=(",", ":"))      # 和 hero_reels.py、导入写的一样
    return (out if out != text else None), []


def forced(node, seen):
    """数据里每个 CasterAnimation：{名字: 给得最长的 tick}。"""
    if isinstance(node, dict):
        if node.get("type") == "CasterAnimation" and isinstance(node.get("name"), str):
            seen[node["name"]] = max(seen.get(node["name"], 0), int(node.get("tick", 0)))
        for v in node.values():
            forced(v, seen)
    elif isinstance(node, list):
        for v in node:
            forced(v, seen)
    return seen


def scan():
    """[(英雄, 动作, 帧数, 动作本身多少 tick, 数据给了多少 tick)]：会播一遍就定住的强制动作。"""
    rows = []
    for data in sorted(glob.glob(os.path.join(ROOT, "*", "champion", "*.data_champion"))):
        pack = os.path.basename(os.path.dirname(os.path.dirname(data)))
        hero = os.path.basename(data).split(".")[0]
        path = sheet_path(pack, hero)
        if not os.path.exists(path):
            continue
        anims = json.load(open(path, encoding="utf-8-sig"))["anims"]
        for name, tick in forced(json.load(open(data, encoding="utf-8-sig")), {}).items():
            frames = anims.get(name, {}).get("frames", [])
            own = sum(f["duration"] for f in frames) * TICKS_A_SECOND
            if len(frames) > 1 and not loops(name) and tick - own > SCAN_MORE_TICKS and tick > own * SCAN_TIMES:
                rows.append((hero, name, len(frames), round(own), tick))
    return rows


def main():
    # CI 的 Windows 机器输出是 cp1252，中文一打印就报错退出（2026-12-12 #887 的 CI 就挂在这）
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--scan", action="store_true")
    a = ap.parse_args()
    if a.scan:
        rows = scan()
        for hero, name, n, own, tick in rows:
            print(f"{hero:24} {name:14} {n:2} 帧 {own:4} tick，数据给 {tick:4} tick")
        print(f"{len(rows)} 处：名字不循环，播完一遍会定在最后一帧（数据里隔一阵重新给一次的不一定有事，要进游戏看）")
        return 0
    bad = []
    for pack, heroes in LOOPS.items():
        for hero, pairs in heroes.items():
            text, problems = fix_file(pack, hero, pairs)
            bad += problems
            tags = ", ".join(f"{src} -> {new}" for new, src in pairs.items())
            if problems:
                continue
            if text is None:
                print(f"{pack}/{hero}: {tags} 已经在")
            elif a.check:
                bad.append(f"{pack}/{hero}: {tags} 没补，或者和原标签对不上：跑一遍 python tools/art/loop_tags.py")
            else:
                with open(sheet_path(pack, hero), "w", encoding="utf-8", newline="") as f:
                    f.write(text)
                print(f"{pack}/{hero}: {tags} 补上了（连同 hd_ / lo_）")
    for line in bad:
        print(line, file=sys.stderr)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
