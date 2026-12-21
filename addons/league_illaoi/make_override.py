"""Build the add-on's copy of Illaoi from the main pack (tentacles on the walls, the spirit's echo and leash, tentacles
after the marked).

    python addons/league_illaoi/make_override.py

Rebuilds Illaoi with tools/kit/build_illaoi.py (its parameter table P), checks that the plain build is the main pack's
league/champion/league_illaoi.data_champion byte for byte (so the copy never drifts from the shipped kit) and that the
defaults in src/lib.rs's Params are P's numbers, and writes addons/league_illaoi/override/league_illaoi.data_champion and
.../text/champion.i18n: the build with native=1 -
  * everything of the main pack's kit but the tentacles: none grows on her attack (0.2.0: the add-on grows them on its
    own timer, by the walls, League's way), Leap of Faith's landing raises a 2-tick `league_illaoi_r_new`; Harsh
    Lesson's target is marked as before, the add-on's tentacles lash it; the spirit is a plain mark (no damaged_amplify,
    no picture on the body: the add-on stands it apart, tethered) and the Vessel the add-on's;
  * passive = league_illaoi:prophet (params: NATIVE_KEYS of the kit);
  * the attack's and Test of Spirit's tooltips (keys of the add-on's own id) say what the add-on changes, so the tooltip
    in game shows whether the override took (0.3.0: the tentacles can be killed - their bodies are the add-on's native
    units, the copy's data does not change for them).
Every other champion stays untouched. Run it again whenever the main pack's Illaoi changes.
"""
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ADDON = os.path.join(ROOT, "addons", "league_illaoi")
sys.path.insert(0, os.path.join(ROOT, "tools", "kit"))
import build_illaoi as kit  # noqa: E402
import setup_illaoi as setup  # noqa: E402

MOD_ID = "league_illaoi"
HERO = "league_illaoi"
O, A, R, E, ADi = setup.O, setup.A, setup.R, setup.E, setup.ADi
phys, t, n, cc, hl = setup.phys, setup.t, setup.n, setup.cc, setup.hl
# lang -> the add-on's upgraded League-authentic tooltips
NATIVE = {
    "zh-hans": {
        "attack": "【附加包】抡神像砸下。" + n("古神先知") + "：每" + t("{p_cd_1}-{p_cd_18}秒") + "在墙边长触手（最多{t_most}条，仅普攻可毁）；每" +
                  t("{q_cd_1}-{q_cd_18}秒") + "挥出" + n("触手猛击") + "直线砸地" + phys("t_dmg", "t_ratio") + "物理伤害（+{q_amp_1}-{q_amp_18}%），中英雄或灵魂" +
                  hl("回复") + "{p_miss}%已损生命。",
        "skill": "【附加包】跃向目标（可打塔），造成" + phys("w_dmg", "w_ratio") + " + 目标{w_thp}%（+{w_thp_ad}%/100" + ADi +
                 "）最大生命物理伤害，令附近触手朝其直线猛击。",
        "skill2": "【附加包】直线射出幽灵触手（小兵可挡），扯出可攻击的灵魂" + t("{e_t}秒") + "，传导{e_echo}%（+{e_echo_ad}%/100" + ADi +
                  "）伤害；击碎灵魂或挣脱时" + cc("减速") + "{e_slow}%并化为躯壳" + t("{e_vt}秒") + "周期长触手。",
        "ult": "【附加包】" + cc("不可阻挡") + "跃起砸地，对周围造成" + phys("r_dmg", "r_ratio") + "物理伤害，每中英雄或灵魂长一条8秒触手；" +
               t("{r_on}秒") + "内触手不可摧毁、拍打快50%，严酷训诫冷却" + t("{w_cd_r}秒") + "。",
    },
    "zh-hant": {
        "attack": "【附加包】掄神像砸下。" + n("遠古預言") + "：每" + t("{p_cd_1}-{p_cd_18}秒") + "在牆邊長觸手（最多{t_most}條，僅普攻可毀）；每" +
                  t("{q_cd_1}-{q_cd_18}秒") + "揮出" + n("鞭笞觸手") + "直線砸地" + phys("t_dmg", "t_ratio") + "物理傷害（+{q_amp_1}-{q_amp_18}%），中英雄或靈魂" +
                  hl("回復") + "{p_miss}%已損生命。",
        "skill": "【附加包】躍向目標（可打塔），造成" + phys("w_dmg", "w_ratio") + " + 目標{w_thp}%（+{w_thp_ad}%/100" + ADi +
                 "）最大生命物理傷害，令附近觸手朝其直線猛擊。",
        "skill2": "【附加包】直線射出幽靈觸手（小兵可擋），扯出可攻擊的靈魂" + t("{e_t}秒") + "，傳導{e_echo}%（+{e_echo_ad}%/100" + ADi +
                  "）傷害；擊碎靈魂或掙脫時" + cc("緩速") + "{e_slow}%並化為軀殼" + t("{e_vt}秒") + "週期長觸手。",
        "ult": "【附加包】" + cc("無法阻擋") + "躍起砸地，對周圍造成" + phys("r_dmg", "r_ratio") + "物理傷害，每中英雄或靈魂長一條8秒觸手；" +
               t("{r_on}秒") + "內觸手不可摧毀、拍打快50%，嚴酷考驗冷卻" + t("{w_cd_r}秒") + "。",
    },
    "en": {
        "attack": "[Add-on] Swings her idol down. " + n("Prophet of an Elder God") + ": grows wall tentacles every " +
                  t("{p_cd_1}-{p_cd_18}s") + " (max {t_most}, AA-only); every " + t("{q_cd_1}-{q_cd_18}s") + " casts " +
                  n("Tentacle Smash") + " in a line for " + phys("t_dmg", "t_ratio") + " physical damage (+{q_amp_1}-{q_amp_18}%), " +
                  hl("healing") + " {p_miss}% missing HP on a champion or Spirit.",
        "skill": "[Add-on] Leaps at target (hits towers): " + phys("w_dmg", "w_ratio") + " + {w_thp}% (+{w_thp_ad}%/100 " + ADi +
                 ") max HP physical damage, commanding nearby tentacles to slam in a line.",
        "skill2": "[Add-on] Line skillshot (minion-blocked) pulling a targetable Spirit for " + t("{e_t}s") + " that echoes "
                  "{e_echo}% (+{e_echo_ad}%/100 " + ADi + ") damage; killing the Spirit or breaking tether " + cc("slows") +
                  " {e_slow}% and makes a Vessel for " + t("{e_vt}s") + ".",
        "ult": "[Add-on] Leaps " + cc("unstoppably") + " and slams: " + phys("r_dmg", "r_ratio") + " physical damage around, "
               "+1 tentacle per champion or Spirit hit; for " + t("{r_on}s") + " tentacles are unbreakable, 50% faster, and Harsh Lesson CD is " +
               t("{w_cd_r}s") + ".",
    },
    "ko": {
        "attack": "[확장] 신상을 내리친다. " + n("고대신의 예언자") + ": " + t("{p_cd_1}-{p_cd_18}초") + "마다 벽에 촉수 생성(최대 {t_most}개, 평타로만 파괴); " +
                  t("{q_cd_1}-{q_cd_18}초") + "마다 직선 " + n("촉수 강타") + "로 " + phys("t_dmg", "t_ratio") + " 물리 피해(+{q_amp_1}-{q_amp_18}%), 챔피언·영혼 적중 시 잃은 체력 {p_miss}% " +
                  hl("회복") + ".",
        "skill": "[확장] 대상(포탑 포함)에게 도약해 " + phys("w_dmg", "w_ratio") + " + 최대 체력의 {w_thp}%(+{w_thp_ad}%/100" + ADi +
                 ") 물리 피해, 근처 촉수가 직선 강타.",
        "skill2": "[확장] 미니언에 막히는 유령 촉수로 공격 가능한 영혼을 " + t("{e_t}초") + " 끌어내 피해의 {e_echo}%(+{e_echo_ad}%/100" + ADi +
                  ") 전달; 영혼 처치·이탈 시 {e_slow}% " + cc("둔화") + " 및 " + t("{e_vt}초") + "간 그릇.",
        "ult": "[확장] " + cc("저지 불가") + " 도약 강타로 주변에 " + phys("r_dmg", "r_ratio") + " 물리 피해, 맞힌 챔피언·영혼마다 촉수 생성; " +
               t("{r_on}초") + "간 촉수 무적·속도 50% 증가, 혹독한 가르침 CD " + t("{w_cd_r}초") + ".",
    },
    "ja": {
        "attack": "【拡張】" + n("旧神の預言者") + "：" + t("{p_cd_1}-{p_cd_18}秒") + "毎に壁へ触手生成（最大{t_most}本、通常攻撃のみ破壊）；" +
                  t("{q_cd_1}-{q_cd_18}秒") + "毎に直線" + n("触手の鉄槌") + "で" + phys("t_dmg", "t_ratio") + "物理ダメージ（+{q_amp_1}-{q_amp_18}%）、英雄・魂命中で失った体力{p_miss}%" +
                  hl("回復") + "。",
        "skill": "【拡張】対象（塔含む）へ跳び" + phys("w_dmg", "w_ratio") + " + 最大体力の{w_thp}%（+{w_thp_ad}%/100" + ADi +
                 "）物理ダメージ、周囲の触手が直線強打。",
        "skill2": "【拡張】兵に阻まれる触手で攻撃可能な魂を" + t("{e_t}秒") + "引き出し{e_echo}%（+{e_echo_ad}%/100" + ADi +
                  "）ダメージ伝達。魂撃破か離脱で{e_slow}%" + cc("スロウ") + "と" + t("{e_vt}秒") + "器化。",
        "ult": "【拡張】" + cc("妨害無効") + "で跳び周囲に" + phys("r_dmg", "r_ratio") + "物理ダメージ、英雄・魂毎に触手生成。" +
               t("{r_on}秒") + "間触手破壊不可・50%高速化、過酷なる教訓CD" + t("{w_cd_r}秒") + "。",
    },
}


def lp(path):
    """Windows long-path form: the repo can sit deep under the user's profile."""
    path = os.path.abspath(path)
    pre = chr(92) * 2 + "?" + chr(92)
    return pre + path if os.name == "nt" and not path.startswith(pre) else path


def dumps_main(o):
    return json.dumps(o, ensure_ascii=False, indent=2).replace("\n", "\r\n") + "\r\n"


def rust_defaults():
    """Params::default() in src/lib.rs as {field: value}."""
    src = open(lp(os.path.join(ADDON, "src", "lib.rs")), encoding="utf-8").read()
    m = re.search(r"impl Default for Params \{.*?Self \{(.*?)\}", src, re.S)
    return {k.strip(): int(v.strip().rstrip(",")) for k, v in re.findall(r"(\w+): (\d+),?", m.group(1))}


def main():
    p = dict(kit.P)
    with open(lp(os.path.join(ROOT, "league", "champion", HERO + ".data_champion")), encoding="utf-8", newline="") as f:
        shipped = f.read()
    if dumps_main(kit.build(p)) != shipped:
        sys.exit("the main pack's league_illaoi differs from build_illaoi.P: rebuild it first")
    wrong = {k: (v, p[k]) for k, v in rust_defaults().items() if v != p[k]}
    if wrong:
        sys.exit("src/lib.rs Params defaults differ from build_illaoi.P (rust, P): %s" % wrong)
    missing = set(kit.NATIVE_KEYS) - set(rust_defaults())
    if missing:
        sys.exit("src/lib.rs Params lacks %s" % sorted(missing))
    champion = kit.build(dict(p, native=1))
    if champion.get("passive", {}).get("passive_ref") != MOD_ID + ":prophet":
        sys.exit("the copy has no league_illaoi:prophet passive: update this script")
    text = json.dumps(champion)
    # 0.2.0: the add-on grows them on its own timer (no p_new on the attack); Leap of Faith still raises r_new; no data slot
    if '"league_illaoi_p_new"' in text or '"league_illaoi_r_new"' not in text or re.search(r'"league_illaoi_t[a-d]_', text):
        sys.exit("the copy still grows the data's tentacles (p_new or slot flags) or lacks r_new: update this script")
    if '"name": "league_illaoi_e_spirit", "anim"' in text:
        sys.exit("the copy still draws the spirit over its body: update this script")
    if "damaged_amplify" in text:
        sys.exit("the copy's spirit still amplifies all damage: update this script")
    for slot in ("attack", "skill", "skill2", "ult"):
        champion[slot]["description"] = "#asset/base/text/champion?description." + MOD_ID + "." + slot

    values = setup.values(p)
    values.update(
        {k: setup.secs(p[k]) for k in ("p_cd_1", "p_cd_18", "t_long", "q_cd", "q_cd_1", "q_cd_18")},
        t_most=p["t_most"], p_miss=p["p_miss"], q_amp_1=p["q_amp_1"], q_amp_18=p["q_amp_18"],
        w_thp_ad=p["w_thp_ad"], e_echo_ad=p["e_echo_ad"],
    )
    texts = {lang: {k: tx.format(**values) for k, tx in d.items()} for lang, d in NATIVE.items()}
    long = {f"{lang}.{k}": setup.shown_length(tx) for lang, d in NATIVE.items() for k, tx in d.items()
            if setup.shown_length(tx) > setup.TOOLTIP_MAX.get(lang, 10 ** 6)}
    if long:
        sys.exit("tooltip too long for the details panel: %s" % long)

    out = os.path.join(ADDON, "override", HERO + ".data_champion")
    os.makedirs(lp(os.path.dirname(out)), exist_ok=True)
    with open(lp(out), "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(champion, ensure_ascii=False, indent=2) + "\n")

    with open(lp(os.path.join(ROOT, "league", "text", "champion.i18n")), encoding="utf-8-sig") as f:
        main_text = json.load(f)
    missing = set(main_text) - set(texts)
    if missing:
        sys.exit("no add-on text for %s" % sorted(missing))
    out_text = os.path.join(ADDON, "text", "champion.i18n")
    os.makedirs(lp(os.path.dirname(out_text)), exist_ok=True)
    with open(lp(out_text), "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps({lang: {"description": {MOD_ID: texts[lang]}} for lang in main_text},
                           ensure_ascii=False, indent=2) + "\n")
    print("wrote", os.path.relpath(out, ROOT), "and", os.path.relpath(out_text, ROOT), "- passive =",
          champion["passive"]["passive_ref"], json.dumps(champion["passive"]["params"]))
    print("tooltip lengths", {f"{lang}.{k}": f"{setup.shown_length(tx)}/{setup.TOOLTIP_MAX[lang]}"
                              for lang, d in NATIVE.items() for k, tx in d.items()})


if __name__ == "__main__":
    main()
