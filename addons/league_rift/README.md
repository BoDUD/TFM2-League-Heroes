# 召唤师峡谷地图（league_rift，v0.2.0，单独的 mod）

游戏自己的 5v5 地图换成召唤师峡谷的样子：草地、土路、从一个角到另一个角的河（大龙坑、小龙坑）、蓝红两边的基地，野区的墙画成长着树的崖，草丛画成高草。墙和草丛的形状还是游戏的，寻路和视野不变。塔挪到英雄联盟的位置（外塔、内塔、基地的两座塔）；野怪营地、大龙、小龙还在游戏刷的地方，空地和坑就画在那里。

和 Rin 的召唤师峡谷大地图（创意工坊的「Summoner's Rift」）换的是同一套 5v5 贴图，两个只能开一个。league_bigmap（技能范围 x1.3）是给 Rin 的大地图用的，用这张图时也关掉。

## 0.2.0：小地图（2026-12-13）

用户：「小地图也可以更新一下 参考一下工坊最热门的小地图的美术 还原出来一个小版本的召唤师峡谷地图 还可以加上高地塔和水晶 还有塔皮镀层」「改 league_rift」，看了两种配色的效果图后「按照你推荐的来」（方案二：野区压暗）。

- **底图**（`paint_rift.py` 画，320 x 320，游戏一比一画）：英雄联盟小地图的配色。野区地面压暗；兵线和野怪营地的空地是英雄联盟路面的灰绿；基地是青灰石板，三条路铺石板通到高地塔；河是青色的，大龙坑紫、小龙坑琥珀。墙画成深绿的树冠：墙格子在游戏的小地图上永远在迷雾里（乘 0.56），所以画亮一点。
- **高地塔、召唤水晶**画在底图上。这张地图上没有这两种建筑（游戏的塔是固定的八种），只是样子，不会被推掉，看不见的地方跟着迷雾变暗。
- **塔和基地水晶**（`src/minimap.rs`）：游戏每帧画小地图时，界面那层的绘制命令里有底图，还有 `minimap_icons#sheet` 上的塔和基地水晶。真正画之前（`post_render`），把它们就地换成本包的图：图名换成一样长的本包的图（字符串长度不变，只改内容），UV 换成本包图上的那一格，位置按原来的中心算。被推掉的塔游戏不画，所以换的也只有活着的。命令表的样子对不上（找不到底图、底图的 UV 不是整张）就整张小地图不动，日志写 `MINIMAP off: …… - nothing changed`。
- **镀层**（`src/plates.rs`）：开着 Turret Plating（创意工坊 3807021567）时，塔下面画一排格子，还剩几层就亮几格金的。层数和掉层的血量线照它的设置文件 `tfm2_turret_plating.json`：外塔、内塔、基地塔各自开不开，每层在多少血掉。比赛模拟的每一刻记下每座塔的血，屏幕上按当前时刻之前最低的血算（镀层掉了不会回来）。Turret Plating 没开、设置读不到、某一类塔没开镀层：那类塔不画格子。
- **两套图标图**，排法一样：每格 18 x 24，第一行蓝方、第二行红方；第 0 格基地水晶，第 1 格塔，往后是一共 t 层、还剩 n 层镀层的塔（第 1 + t(t+1)/2 + n 格）。
  - 仓库里的 `aseprite_resources/ingame/mm_own#sheet.png`：本包自己画的像素图标（`paint_rift.py` 画）。
  - 本机的 `mm_lol#sheet.png` 和底图 `5v5/lol_map.png`：英雄联盟自己小地图上的建筑图标（tower / inhibitor / nexus）。这是 Riot 的图，不进仓库、不上创意工坊。[`tools/lol/rift_minimap_lol.py`](../../tools/lol/rift_minimap_lol.py) 从这台机器装的英雄联盟里取出来、按队伍上色，写进游戏里装好的本包的 `aseprite_resources/ingame/`。它不往仓库的 `addons/league_rift` 里写，因为 `assemble.py` 会把那里的 `aseprite_resources/` 整个打进包。装好的本包里这两张都在，就用这一套。
- **日志** `%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_rift.log`：
  - `MINIMAP on`：用的哪一套图、换了几个图标；
  - `MINIMAP off`：为什么没换；
  - `PLATING`：读到的镀层设置；
  - `PLATES`：哪座塔从几层掉到几层。

## 文件

- `paint_rift.py`：画 `aseprite_resources/ingame/5v5/` 下的七张图和小地图的图标图 `mm_own#sheet.png`。像素没变的文件不重写；`--check` 只核对。
- `src/lib.rs`：塔的位置（地图自定义钩子）、比赛钩子、界面扩展。
- `src/ui.rs`：找界面那层的绘制命令表。
- `src/plates.rs`：镀层。
- `src/minimap.rs`：小地图。
- `mod.override_info`：七张 5v5 贴图换成本包的。

## 编译、安装

```bash
cd addons && cargo build --release -p league_rift
python addons/league_addons/assemble.py <输出文件夹> --standalone league_rift
```

1. 输出文件夹改名 `league_rift`，放进 `<游戏目录>\mods\`。
2. 想用英雄联盟的图标（本机可选）：

   ```bash
   python -I tools/lol/rift_minimap_lol.py "<游戏目录>/mods/league_rift/aseprite_resources/ingame"
   ```

3. 在 MOD 菜单里：
   - 关掉 Rin 的「Summoner's Rift」和 league_bigmap；
   - 打开 league_rift；
   - 要镀层格子，再打开 Turret Plating。
4. 重启游戏。
