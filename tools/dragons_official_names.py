"""英雄联盟大小龙 0.5.17：简体中文的元素名改成国服官方叫法（用户 2026-11-29：「现在有个龙魂名字不对吧 为什么叫化学科技龙魂」）。

Chemtech 在国服叫「炼金科技」（炼金科技亚龙、炼金科技龙魂；玩家简称炼金龙），Hextech 叫「海克斯科技」。原来简体写成
「化学科技」（英文直译）和「海克斯」（简称）。繁体的「化學科技」「海克斯」是台服的写法，不动。HUD 圆点里简体的炼金科技
用「炼」（玩家叫炼金龙），繁体照旧「化」。版本 0.5.16 -> 0.5.17。

一次性脚本：每处替换都核对出现次数，对不上就停。
    python -I -X utf8 tools/dragons_official_names.py
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1] / "addons" / "league_dragons"


def edit(rel, pairs):
    path = ROOT / rel
    text = path.read_text(encoding="utf-8")
    for old, new, n in pairs:
        found = text.count(old)
        if found != n:
            sys.exit(f"{rel}: 「{old}」 找到 {found} 处，应该 {n} 处")
        text = text.replace(old, new)
    path.write_text(text, encoding="utf-8")
    print(f"{rel}: {len(pairs)} 处改好")


edit("src/rules.rs", [
    ('            Element::Hextech => "海克斯",\n            Element::Chemtech => "化学科技",',
     '            Element::Hextech => "海克斯科技",\n            Element::Chemtech => "炼金科技",', 1),
    ("1 炼狱 … 6 化学科技", "1 炼狱 … 6 炼金科技", 1),
    ("化学科技韧性", "炼金科技韧性", 1),
    ("/// 化学科技龙魂：", "/// 炼金科技龙魂：", 1),
])
edit("src/words.rs", [
    ('        (_, Element::Chemtech) => "化",',
     '        (Lang::Hans, Element::Chemtech) => "炼",\n        (_, Element::Chemtech) => "化",', 1),
    ("海克斯龙、化学龙", "海克斯龙、炼金龙（繁体化學龍）", 1),
    ('"化学科技 ×1（韧性 +"', '"炼金科技 ×1（韧性 +"', 1),
])
edit("src/probe.rs", [
    ('("soul_hextech", "海克斯龙魂"), ("soul_chemtech", "化学科技龙魂")',
     '("soul_hextech", "海克斯科技龙魂"), ("soul_chemtech", "炼金科技龙魂")', 1),
    ('("chem_rage", "化学：残血")', '("chem_rage", "炼金：残血")', 1),
])
# 简体的说明文字（object.i18n 第一行 buff_desc 是简体，繁体那行不动）
path = ROOT / "text" / "object.i18n"
text = path.read_text(encoding="utf-8")
old = "海克斯 攻速 +10%、技能冷却 -8%；化学科技 韧性 +10%"
assert text.count(old) == 1, text.count(old)
text = text.replace(old, "海克斯科技 攻速 +10%、技能冷却 -8%；炼金科技 韧性 +10%")
path.write_text(text, encoding="utf-8")
print("text/object.i18n: 简体加成说明改好")

# 注释和说明文档里的「化学科技」也统一（引用当时横幅原话的那两处留着）
for rel in ["src/lib.rs", "src/rift.rs", "src/fx.rs", "src/screen.rs", "settings.ini", "README.md"]:
    path = ROOT / rel
    lines = path.read_text(encoding="utf-8").split("\n")
    changed = 0
    for i, line in enumerate(lines):
        if "化学科技" in line and "横幅「" not in line:
            lines[i] = line.replace("化学科技", "炼金科技")
            changed += 1
    path.write_text("\n".join(lines), encoding="utf-8")
    print(f"{rel}: {changed} 行")

# 版本
edit("Cargo.toml", [('version = "0.5.16"', 'version = "0.5.17"', 1)])
edit("mod.mod_info", [('"version": "0.5.16"', '"version": "0.5.17"', 1)])
readme = ROOT / "README.md"
text = readme.read_text(encoding="utf-8")
assert text.count("（league_dragons，v0.5.16，单独可用）") == 1
text = text.replace("（league_dragons，v0.5.16，单独可用）", "（league_dragons，v0.5.17，单独可用）")
text = text.replace("六种元素亚龙：炼狱（Infernal）、山脉（Mountain）、海洋（Ocean）、云端（Cloud）、海克斯（Hextech）、炼金科技（Chemtech）。",
                    "六种元素亚龙：炼狱（Infernal）、山脉（Mountain）、海洋（Ocean）、云端（Cloud）、海克斯科技（Hextech）、炼金科技（Chemtech）。"
                    "简体名字照国服的叫法（0.5.17 起；之前写成「化学科技」「海克斯」，用户：「为什么叫化学科技龙魂」），繁体照台服。")
readme.write_text(text, encoding="utf-8")
print("README 版本和名字说明改好")
left = [p for p in ROOT.rglob("*") if p.is_file() and p.suffix in (".rs", ".i18n", ".ini", ".md", ".toml")
        and re.search("化学科技(?!.*横幅)", p.read_text(encoding="utf-8", errors="ignore"))]
print("还提到化学科技的文件：", [str(p.relative_to(ROOT)) for p in left])
