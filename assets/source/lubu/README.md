# 吕布奉先的素材（Codex 交付）

来源：Codex 2026-11-20 的交付，本地仓库 `D:\steam\steamapps\common\Teamfight Manager2\TeamFightMange2-mod-ragnarok-lubu`
（BoDUD/TeamFightMange2-mod 的旧检出，远端已不在）分支 `codex/ragnarok-lubu-assets-v02` 的提交 `00d78f3`
（素材 0.2.1，修过黑边重影），也在 `<游戏>\outputs\ragnarok_lubu_assets_v02.zip`。

`codex_v02/`：

- `ragnarok_lubu_native#sheet.png` / `#anim.fanim`：角色 8 个动作 x 8 帧，每格 128 x 128，脚底点 (64, 116)。就是游戏里的高清帧，
  `tools/art/import_lubu.py` 把挥砍特效画进去、缩出 1 倍帧，`tools/art/ppu_hd.py --hero lubu` 写 hd_ / lo_。
- `ragnarok_lubu_fx_native#sheet.png` / `#anim.fanim`：8 种特效 x 8 帧，同样的格子。挥痕、横扫、突刺、天喰蓄力和斩击画进他自己的帧，
  火花、天喰冲击、碎盾放进 `ragnarok/effects/ragnarok_lubu_fx`。
- `asset_manifest_v02.json`：帧时长、特效锚点（从脚底量）、触发时刻、四张图标的 SHA256。
- `ragnarok_lubu_passive.png`：被动图标（用户确认的那张）。游戏只有三个技能图标位，被动写在普攻说明里，这张不装进游戏。

Codex 做的 4 倍高清图集（4096 x 4096）是原画逐像素放大 4 倍，像素一样，没有收进来。

技能图标三张（`ragnarok/icons/`）是用户确认的高清版，原样 256 x 256，哈希和清单一致。

## 吕布音频 v3

游戏用 20 条 MP3。v3 重做 10 条战斗音效，分离宣传片中 4 句日语的人声（认可对手、终于遇见、全心全力、倾尽力量），
其余 6 句倒计时原声从原交付沿用。出招、命中、破盾和大招配音仍走原来的独立事件。音频和模型留在本地。

### 导入与打包

从仓库根目录执行。默认读取游戏目录下早期交付的 `TeamFightMange2-mod-ragnarok-lubu/mods/ragnarok_lubu/sound/sfx`
和 `outputs/lubu_audio_v3/mp3`，游戏目录可用 `TFM2_GAME_DIR` 指定。

```sh
python tools/kit/seed_lubu_audio.py
python tools/package_mod.py --src ragnarok --hero lubu --install
```

如两份素材放在别处，用 `--from <旧版目录> --v3 <新版目录>`。已有包含全部 20 条成品的目录时，可只传
`--from <完整目录>`。导入时先检查文件，并核对 14 条新版的 SHA-256，全部通过后才写入 `ragnarok/sound/sfx/`。
打包时按现有流程放进 `sound/bgm/`，部分台词会被统一调高音量。校验值对应打包前的文件。

### 从原始素材重制（可选）

[清单](audio/v3.json) 记录了文件哈希、片段截取时间和拟音素材地址。将以下输入放在同一目录。

- 原交付 `design/ragnarok_lubu/audio/voice/ja/original/` 下的 4 条 `ragnarok_lubu_vo_*.wav`，对应清单的 `voice`。
- [UVR 公共模型](https://github.com/TRvlvr/model_repo/releases/tag/all_public_uvr_models) 中的
  `Kim_Vocal_2.onnx` 和 `UVR-MDX-NET-Voc_FT.onnx`。保留关智一的原始发音，两组分离结果按 58% 和 42% 混合，可能还有轻微伴奏残留。
- 清单 `samples` 下的 CC0 素材，按原文件名保存，文件名中的 `%20` 表示空格。
  包括 Organic Wooshes、Wood Metal、Breaking Falling Hit、Kenney Impact Sounds 和 artisticdude 的 RPG Sound Pack。
  带 `#` 的条目共用同一个 `rpg_sound_pack.zip`，无需解压。

```sh
python tools/kit/render_lubu_audio.py <输入目录> <新的输出目录>
```

该命令离线生成并校验 14 条 MP3。试听版使用 Windows、Python 3.14、numpy 2.4.4、scipy 1.18.1、
soundfile 0.14.0、imageio-ffmpeg 0.6.0（FFmpeg 7.1）和 onnxruntime 1.32.0 CPU。
编码器版本或浮点运算差异可能导致哈希不同。使用现成的交付文件只需运行导入步骤。

## 第一轮补画（2026-11-20，Codex 分支 `codex/ragnarok-lubu-req1`）

我们提的需求：`D:/TFM2-Workshop/lubu_packs/LUBU_REQ1_PROMPT.md`。

- 方天画戟：普攻第 4-6 帧、横扫第 5-6 帧里戟杆没了，重画成完整长戟、双手握杆。`codex_v02/ragnarok_lubu_native#sheet.png`
  换成补画后的（另外 59 帧逐像素相同，`#anim.fanim` 一个字节没变，帧时长不变；接入前逐帧核过）。
- 天喰斩波：`codex_req1/ragnarok_lubu_wave_native`，8 帧 132 x 40，画朝右、上下对称，0.05 秒一帧。挂在天喰那一刀的
  画面直线上（`tools/kit/build_lubu.py` 的 `r_wave`），1 倍，转向跟着斩的方向。
- 选人立绘：Codex 选定的原图（`raw/card_selected.png`，1157 x 1359）用 `tools/art/bp_illustrations.py` 裁成卡面，
  在 `ragnarok/banpick_illustrations/ragnarok_lubu.png`。

## 照动画第一季重画（2026-11-21，`rebuild/`）

Codex 照首季设定重画了全部 64 帧（紫色鳞纹、金色双翎、单侧月牙方天戟），两倍格子：一格 256，脚底点 (128, 232)，个子和
原来一样（PPU 3.88，特效 3.3）。

- `rebuild/codex/ragnarok_lubu_native`：Codex 交来的原样，不改。`CODEX_HANDOFF.md`、`checks.csv`（每帧戟的位置和角度）、
  `weapon_master.png`（那把戟，64 帧都是它原样转过去的）也是交付原样。
- `rebuild/ragnarok_lubu_native`：`tools/art/lubu_rebuild_fix.py` 从上面那张做出来的：Codex 每帧的脸都单独画、大小不一，
  跑起来脸在变形，整套只用跑步第 1 帧的头（倒地低头的几帧用同一个头转过去）。
- `rebuild/ragnarok_lubu_fx_native`：特效图，`tools/art/lubu_fx.py` 照 Codex 的原画（游戏目录下 Codex 的检出，只读）按两倍重出。

顺序：`python tools/art/lubu_rebuild_fix.py`、`python tools/art/import_lubu.py`、`python tools/art/ppu_hd.py --hero lubu`、
`python tools/art/hero_reels.py --hero lubu`。烤进身体的特效位置按新画的帧量过（`import_lubu.py` 的 `BAKE`）。
