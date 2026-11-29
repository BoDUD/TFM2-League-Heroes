"""英雄联盟大小龙 0.6.0 第六步：版本号、mod.mod_info 说明、百科文字（object.i18n）、README；「远古龙之怒」改成「远古积怨」
（Ancient Grudge 的国服名字没查到，直译）。一次性脚本，每处替换核对次数。
    python -I -X utf8 tools/dragons_docs_060.py
"""
import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1] / "addons" / "league_dragons"


def edit(rel, pairs):
    path = ROOT / rel
    text = path.read_text(encoding="utf-8")
    for old, new, n in pairs:
        found = text.count(old)
        if found != n:
            sys.exit(f"{rel}: {old[:80]!r} found {found}, want {n}")
        text = text.replace(old, new)
    path.write_text(text, encoding="utf-8")
    print(f"{rel}: {len(pairs)} 处")


# 名字：远古积怨
for rel in ["settings.ini", "src/lib.rs", "src/rules.rs", "src/settings.rs"]:
    path = ROOT / rel
    text = path.read_text(encoding="utf-8")
    n = text.count("远古龙之怒")
    path.write_text(text.replace("远古龙之怒", "远古积怨"), encoding="utf-8")
    print(f"{rel}: 远古龙之怒 -> 远古积怨 {n} 处")

# 版本
edit("Cargo.toml", [('version = "0.5.17"', 'version = "0.6.0"', 1)])
info = ROOT / "mod.mod_info"
text = info.read_text(encoding="utf-8")
for old, new in [('"version": "0.5.17"', '"version": "0.6.0"'), ('"last_updated": "2026-11-27"', '"last_updated": "2026-11-29"')]:
    assert text.count(old) == 1, old
    text = text.replace(old, new)
old = "On Rin's Summoner's Rift map (the third-party 召唤师峡谷) the drakes and the Elder are drawn turned toward the opening of their pit."
assert text.count(old) == 1
text = text.replace(old, old + " On Rin's Summoner's Rift, where a game runs as long as League's, every number is League's own: "
                    "3% / 5% / 2% missing health / 5% out-of-combat move speed / 5% attack speed and 5 ability haste / 6% tenacity a "
                    "stack, League's souls (Cloud +60% for 6 s once every 30 s, Hextech every 8 s with true damage, Chemtech +13% "
                    "damage and damage reduction), the Elder's 150 s (three 25-75 true-damage burns, the execute half a second "
                    "later) and Baron's 180 s (+12-48 attack damage, +20-80 ability power by the minute; minions take 50-70% less "
                    "damage) (settings.ini: rift_elder_buff_seconds, rift_baron_buff_seconds). The drakes fight like League's on "
                    "every map: they knock back those around them as the fight starts, every attack takes 5% of the target's "
                    "current health (Dragon Breath), the Hextech Drake chains lightning and a fading slow every fourth attack, the "
                    "Chemtech Drake attacks up to 200% faster the lower it gets, and Ancient Grudge makes an elemental drake take "
                    "15% less damage a drake (up to 60%) from the team that has slain them (settings.ini: drake_fighting).")
json.loads(text)
info.write_text(text, encoding="utf-8")
print("mod.mod_info: 0.6.0")

# 百科：召唤师峡谷上的数（游戏的文字是写死的，指到 HUD 的说明框）
obj = ROOT / "text" / "object.i18n"
text = obj.read_text(encoding="utf-8")
pairs = [
    ("之后刷新的是远古巨龙\"", "之后刷新的是远古巨龙。召唤师峡谷（大地图）上用英雄联盟的原数值，鼠标停在左上角的小龙框上看\""),
    ("之後出現的是遠古巨龍\"", "之後出現的是遠古巨龍。召喚師峽谷（大地圖）上用英雄聯盟的原數值，滑鼠停在左上角的小龍框上看\""),
    ("the Elder Dragon spawns after it\"",
     "the Elder Dragon spawns after it. On Summoner's Rift (the big map) League's own numbers apply: hover the dragon box at the top left\""),
    ("그 뒤에는 장로 드래곤이 등장\"", "그 뒤에는 장로 드래곤이 등장. 소환사의 협곡(큰 맵)에서는 리그 오브 레전드 원래 수치: 왼쪽 위 드래곤 창에 마우스를 올려 확인\""),
    ("その後はエルダードラゴンが出現\"", "その後はエルダードラゴンが出現。サモナーズリフト（大きいマップ）ではリーグ・オブ・レジェンド本来の数値：左上のドラゴン枠にカーソルを合わせて確認\""),
    ("攻击力 +30%。增益持续期间", "攻击力 +30%（召唤师峡谷上照英雄联盟：180 秒，攻击力 +12–48、法强 +20–80，小兵受到的伤害 -50–70%）。增益持续期间"),
    ("攻擊力 +30%。增益持續期間", "攻擊力 +30%（召喚師峽谷上照英雄聯盟：180 秒，攻擊力 +12–48、法強 +20–80，小兵受到的傷害 -50–70%）。增益持續期間"),
    ("hit 30% harder. While the buff lasts",
     "hit 30% harder (on Summoner's Rift, as in League: 180 s, +12–48 attack damage and +20–80 ability power, minions take 50–70% less damage). While the buff lasts"),
    ("공격력 +30%. 버프가 유지되는", "공격력 +30% (소환사의 협곡에서는 리그 오브 레전드처럼 180초, 공격력 +12–48, 주문력 +20–80, 미니언이 받는 피해 -50–70%). 버프가 유지되는"),
    ("攻撃力 +30%。バフが有効な間", "攻撃力 +30%（サモナーズリフトではリーグ・オブ・レジェンドと同じ 180 秒、攻撃力 +12–48、魔力 +20–80、ミニオンの被ダメージ -50–70%）。バフが有効な間"),
]
for old, new in pairs:
    assert text.count(old) == 1, old
    text = text.replace(old, new)
json.loads(text)
obj.write_text(text, encoding="utf-8")
print("text/object.i18n: 10 处")

# README
SECTION = """## 六、召唤师峡谷上照英雄联盟（v0.6.0）

用户 2026-11-29：「再思考思考小龙怎么样也可以做的和英雄联盟那样完美」→「按推荐都做」。Rin 的召唤师峡谷（大地图，塔和水晶在原版地图
外面，`game_places::terrain::map_of_sim`）一局二三十分钟、和英雄联盟一样长，上面一到五节放大过的数只留给游戏自带的 5v5（一局十几分钟）。
峡谷上用英雄联盟的原数值（`rules::LEAGUE`；维基 Dragon_Slayer、Hand_of_Baron、Dragon pit，2026-11-29 查的）：

| | 峡谷上（英雄联盟） | 别的地图（不变） |
|---|---|---|
| 每层炼狱 / 山脉 | 攻击力法强 3% / 双抗 5% | 8% / 10% |
| 每层海洋 | 每 5 秒 2% 已损生命 | 3% |
| 每层云端 | **只在脱战时**移速 5%（5 秒没打出伤害也没挨打，`league_dragons_cloud_calm`；英雄联盟还有 5% 减速抗性，游戏没有） | 一直 8% |
| 每层海克斯科技 | 攻速 5%、技能急速 5（冷却 -5%） | 10%、9 |
| 每层炼金科技 | 韧性 6%、生命偷取 2%（代替治疗和护盾强度） | 10%、3% |
| 炼狱龙魂 | 100 + 22.5% 额外攻击力 + 13.5% 法强 + 2.75% 额外生命，3 秒 | 100 + 25% 攻击力 + 15% 法强 |
| 山脉龙魂 | 220 + 16% 额外攻击力 + 12% 法强 + 12% 额外生命 | 200 + 15% + 10% + 8% 最大生命 |
| 海洋龙魂 | 150 + 26% 额外攻击力 + 17% 法强 + 7% 额外生命，4 秒里 | 160 + 30% + 20% + 8% |
| 云端龙魂 | 移速 15%，放大招后 +60% 6 秒、**30 秒一次** | +50%，每次大招 |
| 海克斯科技龙魂 | **8 秒**一次，25–52.94（按等级）**真实伤害**，减速 40% 2 秒里减完 | 2.5 秒，魔法伤害，减速 90% 0.25 秒 |
| 炼金科技龙魂 | 生命低于一半时伤害 +13%、受到的伤害 -13% | 韧性 +15%、伤害 +12%、受到的伤害 -12% |
| 远古龙之力 | **150 秒**；点燃三下（0.25、1.25、2.25 秒）每下 25–75 真实伤害；低于 20% 后 **0.5 秒**再斩，同一个人 2 秒最多一次 | 90 秒；(50 + 10% 攻击力) 分三下；当下就斩 |
| 纳什男爵之手 | **180 秒**；攻击力 +12–48、法强 +20–80（按拿下时的分钟，之后不变）；身边小兵受到的伤害 -50–70%（按分钟）、攻击力 +30% | 120 秒；+20%；-40% |

- 「额外攻击力 / 额外生命」英雄联盟是装备给的那部分，游戏读不到，用「比第一次看见他时多出来的」代替（等级长的也算进去了）。
- 「按分钟」维基没写从几分钟到几分钟：定成 20:00 以前最低、40:00 以后最高，中间线性涨（`rules::by_minute`）。
- 海克斯科技龙魂的减速英雄联盟近战 45%、远程 35%：游戏读不到攻击距离，取中间 40%；「2 秒里减完」是四个一起挂上的 buff，每个减
  四分之一，在 0.5 / 1 / 1.5 / 2 秒时掉（`rules::decaying_slow`）。
- 远古龙之力的点燃再打到只续时长，每秒一下的节奏不变。处决定下来就不会落空（这 0.5 秒里回到 20% 以上也照斩，无敌、不死的除外）。
- 持续时间在 `settings.ini`：`rift_elder_buff_seconds`（默认 150）、`rift_baron_buff_seconds`（默认 180）。

## 七、小龙的打法（v0.6.0，两张地图都有，`Sim::drake_fight`）

维基 Dragon pit：所有的龙开打时**起飞**，把身边 550 码（55000）以内的人往外推（越近推得越远，`entity_knockback`，0.8–3 万），之后追着
最近的人打；每下普攻带**龙息**：多打目标当前生命 5% 的物理伤害、30% 护甲穿透（炼金科技 4%）。游戏的字段是目标最大生命的百分比
（`base_attack_enemy_max_hp_damage`）：本包照它追着的人（离它最近的）现在的生命换算，每 6 tick 换一次（`league_dragons_breath`）。
元素亚龙里只有两种有自己的打法：

- **海克斯科技亚龙**：每第 4 下普攻连锁闪电，打到追着的人和他身边 40000 以内最近的两个（后两个吃一下它的攻击力），每个减速 40%、
  2 秒里减完（`league_dragons_hexdrake_slow_1`…`_4`）。第几下是按它的普攻间隔（`attack_interval`）从开打数的。
- **炼金科技亚龙**：越残血攻速越快，攻速 +0%–200%（按损失的生命，每 10% 一档，`league_dragons_chemdrake_as`）；到一半时放一下
  炼金的怒气特效。

**远古积怨**（Ancient Grudge，英雄联盟 26.01 起；国服名字没查到，直译）：元素亚龙受到有屠龙者层数的一队的伤害每层 -15%，最多 -60%
（`league_dragons_grudge`，`damaged_reduce`；远古巨龙没有）。游戏的减伤分不出是谁打的：两队都有人在 85000 以内时按各队人数平均。

开打 = 小龙满血后第一次掉血、身边 60000 以内有人；回满血算打完。`settings.ini` 的 `drake_fighting = 0` 全部关掉（小龙照游戏原来的打）。
日志：`FLIGHT`（推了谁、多远）、`HEXDRAKE`（连锁闪电打到谁）、`CHEMDRAKE`（到一半）、`GRUDGE`（第一次减伤）、`END` 的
`drake fights: flights … hextech chains …` 和用的哪套数。

## 给画面的接口"""
edit("README.md", [
    ("# 英雄联盟的大小龙（league_dragons，v0.5.17，单独可用）", "# 英雄联盟的大小龙（league_dragons，v0.6.0，单独可用）", 1),
    ("\n## 给画面的接口", "\n" + SECTION, 1),
    ("0.5.0 加的 `rift_terrain` 是 0 / 1，见「元素峡谷的地形」）：",
     "0.5.0 加的 `rift_terrain` 是 0 / 1，见「元素峡谷的地形」；0.6.0 加的 `rift_elder_buff_seconds` / `rift_baron_buff_seconds` "
     "是召唤师峡谷上的两个秒数、`drake_fighting` 是小龙打法的开关，见六、七节）：", 1),
    ("- **游戏的大龙 buff 时长 7200** 是主线程改规则设定，不在本包里。\n",
     "- **游戏的大龙 buff 时长 7200** 是主线程改规则设定，不在本包里。\n"
     "- **峡谷上照英雄联盟的近似**（v0.6.0）：额外攻击力 / 额外生命用比开局多出来的；「按分钟」的区间是我们定的 20–40 分钟；"
     "海克斯科技龙魂的减速取 40%；云端的减速抗性、炼金科技的治疗和护盾强度游戏没有（后者用生命偷取代替）；纳什男爵的小兵减伤是所有伤害"
     "（英雄联盟是受到英雄的）。\n"
     "- **小龙的打法是推出来的**（v0.6.0）：游戏不告诉 mod 小龙什么时候出手、打的是谁——它追着的是离它最近的人（英雄联盟也是追最近的），"
     "第几下按普攻间隔从开打数，龙息按那个人的生命换成最大生命的整数百分比（差半个百分点以内）。远古积怨两队混战时按人数平均。\n", 1),
])
readme = ROOT / "README.md"
text = readme.read_text(encoding="utf-8")
old = "\n## 游戏里要看的\n"
assert text.count(old) == 1
idx = text.index(old)
tail_start = idx + len(old)
# 「游戏里要看的」最后加一条
end = text.find("\n## ", tail_start)
block = text[tail_start:] if end < 0 else text[tail_start:end]
add = ("14. 召唤师峡谷上照英雄联盟（0.6.0）：日志 `END` 那一行最后写着 `League's numbers (the Rift)`；拿一条炼狱英雄攻击力 +3%（小地图还是"
       " +8%）；云端只在脱战时快；大龙 `BARON ON … Hand of Baron (+12 AD +20 AP)`，3 分钟；远古龙 2 分 30 秒、斩杀晚半秒。小龙的打法："
       "开打时身边的人被推开（`FLIGHT`），海克斯科技亚龙隔几下闪一道连锁闪电（`HEXDRAKE`），炼金科技亚龙残血打得快（`CHEMDRAKE`），"
       "落后的一队打龙快一些（`GRUDGE`）。打龙死人太多、太难打：`settings.ini` 的 `drake_fighting = 0`。\n")
if end < 0:
    text = text.rstrip("\n") + "\n" + add
else:
    text = text[:end].rstrip("\n") + "\n" + add + text[end:]
readme.write_text(text, encoding="utf-8")
print("README: 六、七节 + 要看的第 14 条")
