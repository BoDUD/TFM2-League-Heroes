"""Build the add-on's copy of Hwei from the main pack.

    python addons/league_hwei/make_override.py [--check]

Rebuilds Hwei with tools/kit/build_hwei.py (its parameter table P), checks that the plain build matches
league/champion/league_hwei.data_champion byte for byte, and writes addons/league_hwei/override/league_hwei.data_champion
and addons/league_hwei/text/champion.i18n (native=1).
"""
import argparse
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ADDON = os.path.join(ROOT, "addons", "league_hwei")
sys.path.insert(0, os.path.join(ROOT, "tools", "kit"))
import build_hwei as kit  # noqa: E402
import setup_hwei as setup  # noqa: E402

HERO = "league_hwei"
TEXT_ID = "league_hwei_addon"
LEAD = {"zh-hans": "【附加包】", "zh-hant": "【附加包】", "en": "[Add-on] ", "ko": "[애드온] ", "ja": "【アドオン】"}
mag, t, n, sh = setup.mag, setup.t, setup.n, setup.sh

TEXT = {
    "zh-hans": {
        "attack": "挥墨。" + n("落款") + "：独立标记每位被技能命中的英雄" + t("{sig_t}秒") + "，再命中则范围引爆造成" +
                  mag("sig_dmg", "sig_ratio") + "魔法伤害。" + n("靖") + "：画灾加速{w_ms}%，画悚为自己和队友加" +
                  sh("护盾") + mag("w_sh", "w_sh_r") + "。",
        "skill": "依局势作画：控中英雄落" + n("攒聚雷") + mag("q_w_dmg", "q_w_ratio") + "再加" + mag("q_w_cc", "q_w_cc_r") +
                 "；否则掷" + n("没骨火") + mag("q_q_dmg", "q_q_ratio") + "加{q_q_hp}%最大生命；无英雄画" + n("连皴山") +
                 "灼烧并减速{q_e_slow}%。均为魔法伤害。",
        "ult": "向英雄甩出颜料，画卷附身跟踪" + t("{r_t}秒") + "持续灼烧并递增减速至{r_slow1}%，阵亡或结束即范围引爆造成" +
               mag("r_dmg", "r_ratio") + "魔法伤害（彗阵亡仍生效）。",
    },
    "zh-hant": {
        "attack": "揮墨。" + n("筆仙真跡") + "：獨立標記每位被技能命中的英雄" + t("{sig_t}秒") + "，再命中則範圍引爆造成" +
                  mag("sig_dmg", "sig_ratio") + "魔法傷害。" + n("靜謐") + "：厄禍加速{w_ms}%，苦惱為自身與隊友加" +
                  sh("護盾") + mag("w_sh", "w_sh_r") + "。",
        "skill": "依局勢作畫：受控英雄落" + n("震顫轟雷") + mag("q_w_dmg", "q_w_ratio") + "再加" + mag("q_w_cc", "q_w_cc_r") +
                 "；否則擲" + n("壞滅熾燄") + mag("q_q_dmg", "q_q_ratio") + "加{q_q_hp}%最大生命；無英雄畫" + n("熔岩裂隙") +
                 "灼燒並緩速{q_e_slow}%。皆為魔法傷害。",
        "ult": "向英雄甩出顏料，氣場附身追蹤" + t("{r_t}秒") + "持續灼燒並遞增緩速至{r_slow1}%，陣亡或結束即範圍引爆造成" +
               mag("r_dmg", "r_ratio") + "魔法傷害（赫威陣亡仍生效）。",
    },
    "en": {
        "attack": "Ink flick. " + n("Signature of the Visionary") + ": marks each struck champion independently for " +
                  t("{sig_t}s") + "; hitting them again detonates an AoE for " + mag("sig_dmg", "sig_ratio") + " magic damage. " +
                  n("Serenity") + ": Disaster gives +{w_ms}% speed; Torment " + sh("shields") + " self & allies for " +
                  mag("w_sh", "w_sh_r") + ".",
        "skill": "Paints by situation: " + n("Severing Bolt") + " on CC'd champion, " + mag("q_w_dmg", "q_w_ratio") +
                 " + " + mag("q_w_cc", "q_w_cc_r") + "; else " + n("Devastating Fire") + ", " + mag("q_q_dmg", "q_q_ratio") +
                 " + {q_q_hp}% max HP; else " + n("Molten Fissure") + ", burning & slowing {q_e_slow}%. All magic damage.",
        "ult": "Flings paint onto a champion: the canvas follows them for " + t("{r_t}s") + ", burning and ramping slow up to "
               "{r_slow1}%, then bursts on expiry or their death for " + mag("r_dmg", "r_ratio") + " magic damage (persists on Hwei's death).",
    },
    "ko": {
        "attack": "먹 튕기기. " + n("몽상가의 서명") + ": 스킬에 맞은 챔피언마다 " + t("{sig_t}초") + " 독립 표식, 재적중 시 범위 폭발 " +
                  mag("sig_dmg", "sig_ratio") + " 마법 피해. " + n("평온") + ": 참사 이속 +{w_ms}%, 고통 아군 " + sh("보호막") + " " +
                  mag("w_sh", "w_sh_r") + ".",
        "skill": "상황별 그림: 군중 제어 챔피언에 " + n("절단의 번개") + " " + mag("q_w_dmg", "q_w_ratio") + "+" +
                 mag("q_w_cc", "q_w_cc_r") + "; 아니면 " + n("파멸의 화염") + " " + mag("q_q_dmg", "q_q_ratio") +
                 "+최대 체력 {q_q_hp}%; 없으면 " + n("녹아내린 균열") + " {q_e_slow}% 둔화. 모두 마법 피해.",
        "ult": "챔피언에게 물감을 던져 " + t("{r_t}초") + " 추적하며 최대 {r_slow1}% 둔화·화상 후 종료 또는 처치 즉시 " +
               mag("r_dmg", "r_ratio") + " 범위 마법 폭발(흐웨이 사망 후에도 유지).",
    },
    "ja": {
        "attack": "墨を飛ばす。" + n("夢想家の銘") + "：命中した英雄毎に" + t("{sig_t}秒") + "独立刻印し再命中で範囲爆発" +
                  mag("sig_dmg", "sig_ratio") + "魔法ダメ。" + n("静謐") + "：厄災で速度+{w_ms}%、苦悩で周囲に" +
                  sh("シールド") + mag("w_sh", "w_sh_r") + "。",
        "skill": "状況で描き分け：妨害中に" + n("断ち切る稲妻") + mag("q_w_dmg", "q_w_ratio") + "＋" + mag("q_w_cc", "q_w_cc_r") +
                 "、他は" + n("荒廃の炎") + mag("q_q_dmg", "q_q_ratio") + "＋最大HP{q_q_hp}%、英雄不在は" + n("沸き立つ大地") +
                 "{q_e_slow}%スロウ。全魔法ダメ。",
        "ult": "英雄に絵具を付け" + t("{r_t}秒") + "追従し最大{r_slow1}%スロウ＆継続ダメ、終了か撃破時に" +
               mag("r_dmg", "r_ratio") + "範囲魔法爆発（死亡後も継続）。",
    },
}


def lp(path):
    path = os.path.abspath(path)
    return "\\\\?\\" + path if os.name == "nt" and not path.startswith("\\\\?\\") else path


def dumps_main(o):
    return json.dumps(o, ensure_ascii=False, indent=2).replace("\n", "\r\n") + "\r\n"


def build():
    p = dict(kit.P)
    with open(lp(os.path.join(ROOT, "league", "champion", HERO + ".data_champion")), encoding="utf-8", newline="") as f:
        shipped = f.read()
    if dumps_main(kit.build(p)) != shipped:
        sys.exit("the main pack's league_hwei differs from build_hwei.P: rebuild it first")
    champion = kit.build(dict(p, native=1))
    text = json.dumps(champion)
    if (champion.get("passive", {}).get("passive_ref") != "league_hwei:visionary"
            or '"league_hwei:sign"' not in text
            or '"league_hwei:qq_hp"' not in text
            or '"league_hwei:r_attach"' not in text
            or '"league_hwei:q_pick"' not in text):
        sys.exit("the copy does not call the add-on: update this script")
    for slot in TEXT["en"]:
        champion[slot]["description"] = f"#asset/base/text/champion?description.{TEXT_ID}.{slot}"

    values = dict(setup.values(p), r_slow1=p["r_slow1"])
    texts = {lang: {k: (LEAD[lang] + t[k]).format(**values) for k in t} for lang, t in TEXT.items()}
    long = {f"{lang}.{k}": setup.shown_length(LEAD[lang] + TEXT[lang][k]) for lang in TEXT for k in TEXT[lang]
            if setup.shown_length(LEAD[lang] + TEXT[lang][k]) > setup.TOOLTIP_MAX.get(lang, 10 ** 6)}
    if long:
        sys.exit("tooltip too long for the details panel: %s" % long)
    for lang in TEXT:
        print(lang, " ".join(f"{k}:{setup.shown_length(LEAD[lang] + TEXT[lang][k])}/{setup.TOOLTIP_MAX[lang]}"
                             for k in TEXT[lang]))
    i18n = {lang: {"description": {TEXT_ID: d}} for lang, d in texts.items()}
    return [(os.path.join(ADDON, "override", HERO + ".data_champion"), dumps_main(champion)),
            (os.path.join(ADDON, "text", "champion.i18n"), dumps_main(i18n))]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true", help="only compare the copy with the files (CI)")
    a = ap.parse_args()
    out = build()
    if a.check:
        bad = []
        for path, text in out:
            try:
                with open(lp(path), encoding="utf-8", newline="") as f:
                    have = f.read()
            except FileNotFoundError:
                have = None
            if have is None or have.replace("\r\n", "\n") != text.replace("\r\n", "\n"):
                bad.append(os.path.relpath(path, ROOT))
        if bad:
            sys.exit("out of date (python addons/league_hwei/make_override.py): " + ", ".join(bad))
        print("league_hwei: the copy is up to date")
        return
    for path, text in out:
        os.makedirs(lp(os.path.dirname(path)), exist_ok=True)
        with open(lp(path), "w", encoding="utf-8", newline="") as f:
            f.write(text)
        print(path)


if __name__ == "__main__":
    main()
