# 存档跟着大地图 mod 自动对齐（save_sync）

用户 2026-12-12：「大地图1.3倍技能的那个mod能兼容下吗 我想上传工坊的」「一定要重置数据库吗 就算关掉也是？」
「不然玩家会问啊 不会自动刷新存档的人」「做自动刷新」。

## 为什么要它

生涯存档里每个英雄都有一份自己的定义副本（每套规则一张表），开生涯时从 mod 里抄进去，之后游戏再也不读 mod 里改过的英雄，
只会补进新出现的英雄。大地图 mod（league_bigmap，技能距离、范围、弹道、冲刺 x1.3）是改英雄定义的，所以：

- 老生涯开了大地图 mod：存档里还是 1 倍的技能。
- 开着大地图打过的生涯关掉 mod：存档里还是 1.3 倍的技能。

重置数据库没用（自定义数据库里没有我们英雄的定义），游戏的官方接口也改不了生涯里的英雄定义，只能改存档文件。
以前是 tools/save/refresh_save_heroes.py 手动刷；现在 league_addons.dll 在游戏启动时自己刷。

## 游戏里怎么跑

`league_addons.dll` 初始化时调 `save_sync::start()`：起一个低优先级的后台线程，对 `%APPDATA%\TeamSamoyed\TeamfightManager2\data`
里每个 `save_*.data`：

1. 流式解开存档（不在内存里拼整份几 GB 的正文，重复表按英雄字节核对去重），看我们英雄（`league_` `tft_` `ragnarok_`）每份副本的大地图标记
   （`"rift_skill": 130`，大地图 mod 往每个带附加包被动的地方加的），和现在装着的定义的标记比。
2. 都对得上就不动。没开大地图、存档里也没标记的（从没用过大地图 mod 的玩家），连英雄定义都不读，看一眼就走。
3. 对不上（开了或关了大地图 mod）：照 refresh_save_heroes.py 的规矩把我们英雄的副本全换成现在的定义——别的英雄、正文别的
   地方一字不动，生涯打过的平衡补丁按比例留着（见 `src/refresh.rs`）。新存档边换边压写进 `data\league_save_sync\<存档>.tmp`，
   读回核对（头、gzip 的 CRC32、正文的长度和 CRC32），原存档复制到 `data\league_save_sync\<存档>.before`，再整个换过去。
4. 只在玩家读档之前换：`BundleClient::post_update` 每帧报当前画面（`save_sync::note_scene`），到过标题画面以后又换了画面
   （读档、新生涯、数据库编辑、联机……），就不再换文件，下次启动再刷。存档在读的过程中被改了也一样。

`data\league_save_sync.log` 记每次查了什么、未命中原因和换了多少；`data\league_save_sync\cache.txt` 记查过的存档（大小、修改时间）和当时的
我们英雄定义签名（大地图开关、加载包里我们英雄的 `.data_champion` 与指向它们的 `override` / `merge` 规则及文件修改时间；游戏改写
`mods.json` 里的工坊同步状态或别的 mod 在自己目录写文件不影响缓存），都没变就不再解压存档。
Steam 云只同步 `data` 里的 `save_*.data`（2026-12-12 看 remotecache.vdf），备份和临时文件都不叫这个名字，不会被传上去。
游戏自己的 `<存档>.bak` 不碰。

## 现在装着的定义

和 refresh_save_heroes.py 的 `installed()` 一样认，多认了创意工坊（`src/mods.rs`）：

- mod 从游戏目录的 `mods\<文件夹>` 和 `<steamapps>\workshop\content\3009300\<物品>`（根目录或下一层子文件夹）来，同一个 mod id
  本地的盖过创意工坊的；`config\game\mods.json` 的 `enabled_mods` 加上它们一层层的依赖才算加载。
- 英雄定义是加载的 mod 里 `champion\<id>.data_champion`，被 "override" 换掉的用换的那个，再叠上指向它的 "merge"（大地图 mod
  就是 merge）。
- 只管我们的英雄：别人的包有歧义不拦我们。我们的英雄有歧义（两份定义分不清、两份同 id 的 mod 分不清）就整个不刷。

## 和 Python 版一致

JSON 按 Python json 模块的规矩读写（`src/json.rs`：保留键序、int / float 分开、Python 的相等、`ensure_ascii` 的紧凑写法、
float 的 repr），比较和补丁规则逐条照搬（`src/refresh.rs`）。gzip 自己写（整个 addons 工作区不引第三方 crate）：解压是完整的
inflate，压缩是 LZ77 加固定哈夫曼码，比 zlib 6 级大一成左右，游戏下次存档时自己重新压。

2026-12-12 拿用户的生涯存档（4 张表 × 383 个英雄，正文 3.3 亿字节）对过：

- 16:37 刷之前的 1 倍存档，开着大地图刷：换 944 份副本（236 个英雄），解出来的正文和 Python 版刷的一个字节都不差
  （263337074 字节；看不看创意工坊都一样），Python 的 zlib 读得了，头一样。
- 刷好的 1.3 倍存档，关掉大地图（mods.json 去掉 league_bigmap）刷回去：和 Python 版同样输入的结果一个字节都不差。
- 整个自动流程（关 -> 再跑 -> 开 -> 再跑）：每次刷 4.5 到 17 秒（看磁盘缓存），没变的 0.01 秒跳过；关了又开以后正文和原来的
  一模一样，`.bak` 没动。对得上的存档（第一次查、没有缓存）1.1 秒。

改刷新规则时两边一起改。

## 命令行版

```bash
cargo build --release -p save_sync --bin save_sync_cli
save_sync_cli check   SAVE --game "<游戏目录>"                 # 标记对不对得上、全刷要换几份（不写）
save_sync_cli refresh SAVE OUT --game "<游戏目录>" [--force]     # 刷到 OUT；--force：标记对得上也全刷（= Python 版）
save_sync_cli auto    DATA --game "<游戏目录>"                   # 对一个 data 文件夹跑游戏里那一遍（拿副本测）
save_sync_cli body    SAVE OUT                                  # 解出正文
save_sync_cli defs    OUT --game "<游戏目录>"                    # 现在装着的我们英雄的定义
```

`--workshop DIR` 指定创意工坊目录，`--workshop none` 只看本地 mods（和 Python 版一样）。
