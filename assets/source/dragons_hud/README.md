# 大小龙面板的图标（league_dragons 0.6.7 起）

用户 2026-12-13：看了英雄联盟客户端里取的图标和龙自己的小头像，要英雄联盟那套（「我要带拳头图标的」）；Riot 的图不进仓库，
就用 Gemini 照英雄联盟的样子重画了一套（「gemini做了一套 用这个吧 这样就能上传了吧」）。

- `emblem_<元素>.png`：八个徽记的原稿（六种元素亚龙、远古巨龙、纳什男爵，两百多像素见方）。
- 拼好的整张图就是 [`addons/league_dragons/effects/league_dragons_hud_lol#sheet.png`](../../../addons/league_dragons/effects/)
  （2436x274），排法和 `tools/lol/dragons_lol_skin.py`、`hud.rs` 的 `LOL_*` 一样：五种大小一行一种，一行 29 格，0-7 徽记、
  8-15 暗的徽记（下一条还没刷出来）、16-21 元素菱形（拿下的龙槽）、22 空槽、23-28 龙魂发光的菱形。和 Riot 的那张逐格比过，
  没有一格是拷的（相同的像素最多 2.4%）。
- `preview_ingame_hud_mock.png`：面板在游戏里大概的样子。

改图就换整张图，排法不变；`cargo test -p league_dragons` 的 `the_redrawn_league_sheet_ships_in_effects` 核它在不在、大小对不对。
