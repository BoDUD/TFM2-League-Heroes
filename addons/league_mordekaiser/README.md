# 莫德凯撒附加包（测试版 v0.2.1）

主包 `league` 保持纯数据。用户要了附加包；问到「R做不了独特空间吗？」，选了「放逐两人 + 附加包算单挑」，并且「嘲讽不做」（和英雄联盟一样）。这个附加包用原生代码做主包数据做不到的两件事：

- **轮回绝境（R）真的把人拖进领域**：主包里 R 是诅咒 7 秒、按固定数值偷属性、跑远了被拉回。附加包的 `league_mordekaiser:realm` 在 R 出手那一 tick：
  - 在射程（48000，加两人身体）里挑**攻击 + 法强最高**的敌方英雄（英雄联盟里大家都把大招给对面的核心）；
  - 按他此刻的面板**真偷 10%**：攻击、法强、护甲、魔抗、最大生命（他身上 `league_mordekaiser_r_curse` 减，莫德身上 `league_mordekaiser_r_steal` 加，7 秒）；
  - 两人都被**放逐 7 秒**：离开战场，谁也选不中、看不见；原地留一个 `league_mordekaiser_r_realm` 漩涡；
  - 领域里的单挑由附加包算，0.2.0 起看得见（见下面一节）：两人的样子在漩涡两边互相出手，冷却好的技能按单挑表放，普攻按各自的攻击间隔（`deal_damage` 走引擎自己的伤害流程：护甲魔抗、击杀、统计都算）。莫德的普攻 攻击 + 40% 法强，Q、E 按表，外加满层黑暗起兮的光环（每 0.5 秒 4 + 15% 法强 + 1% 最大生命）；对方普攻只算攻击，三个技能按表（不在表里的原版英雄普攻 攻击 + 40% 法强，代替技能）；
  - 对方死在领域里：莫德回复 150 + 50% 法强，偷来的属性再留 15 秒（英雄联盟：留到对方复活），莫德提前出来；莫德先死：对方提前出来；都活着就 7 秒后两人在原地出现。
- **不坏之身（W）按伤害攒护盾**：主包的护盾是固定数值。附加包的被动在他每次命中时攒打出伤害的 45%（打小兵、野怪按 25% 算），每次受伤时攒受到伤害的 15%，最多最大生命的 30%，脱战 1 秒后慢慢掉。W 放出时整份变成护盾（至少最大生命的 5%，3 秒），2.5 秒后按护盾还剩多少回复 40%（护盾剩余量引擎能直接读到）。

数字：被动的参数写在英雄数据的 `passive.params`（`{"kill": 150, "kill_ap": 50, "keep": 900, "w_dealt": 45, "w_taken": 15, "w_cap": 30, "w_heal": 40}`），
由 `make_override.py` 从 `tools/kit/build_mordekaiser.py` 的参数表 `P` 写入；R 和 W 的效果在被动之外运行，用到的数字写在 `src/lib.rs`（`R_*`、`W_*`、`A_AP`、`P_*`），单元测试核对参数表。

## 在游戏里测

1. 主包（League of Legends Heroes 0.104 以上）要装着并启用。
2. 用附加包合集 `league_addons`（里面已经包含本包），或者把整个 `league_mordekaiser` 文件夹放进 `<游戏目录>\mods\`
   （要有 `league_mordekaiser.dll`、`mod.mod_info`、`mod.override_info`、`override\`、`text\`）。
3. 进游戏，在 MOD 菜单里启用它（含代码的 mod 会弹一次确认），确认排在主包后面，重启游戏。
4. 看莫德凯撒的技能说明：E 和 R 开头是「【附加包】」就说明换上了。
5. 日志在 `%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_mordekaiser.log`，每次启动游戏重写（上一次的留在 `.prev.log`）：
   - `R REALM with Jinx#12 (the AI asked for Leona#14): steals Steal { attack: 22, .. }, both banished 420 ticks`：拖进领域；
   - `R WON: Jinx#12 died in the realm (6 swings vs 5) -> +190 hp`、`R LOST`、`R END: both out`：领域的结果；
   - `R OUT: league_mordekaiser#.. targetable again 12 ticks after the realm ended early`：提前结束后他回到战场（0.1.1 起
     最多 24 tick）；`STILL BANISHED` 或 `R: renewing his banish was refused` 就是没出来，告诉我；
   - `W SHIELD 412 (stored 412, max hp 2650)` / `W HEAL #3: 230 of 412 shield left -> +92`：护盾和回血；
   - 行尾有 `(entity_banish refused)` / `(entity_add_shield refused)`：游戏没接受，告诉我。

## 0.1.1（2026-10-19）：赢了以后不再一直隐身

日志里每次「R WON」后都是 `R OUT: league_mordekaiser STILL BANISHED`（一天 95 次 + 上一次启动 43 次），而他先死时对手 0 tick
就出来了：游戏 0.6.4 解不开他自己身上那份带漩涡、7 秒的放逐，对手提前死了他还隐身、选不中到 7 秒满。现在他的放逐不带画面、
一次只给 24 tick，单挑还在就每 12 tick 续上（最后一段截到领域结束），漩涡单独播在他出手的地方；提前结束时他最多再放逐
24 tick（0.4 秒）。对方的放逐照旧一次给满 7 秒。

## 开发

- `python addons/league_mordekaiser/make_override.py`：从参数表重新生成 `override/` 和 `text/`（先核对主包的莫德凯撒和参数表一致）。
  主包的莫德凯撒改了以后要重跑。
- 在 `addons/` 下 `cargo test --release -p league_mordekaiser`：单元测试（偷 10%、挑核心、护盾的攒法和上下限、参数、和参数表一致）。
- 在 `addons/` 下 `cargo build --release -p league_mordekaiser`（Windows）得到 `target/release/league_mordekaiser.dll`；
  `league_addons` 合集也会编进本包。
- 经典 SDK 的模拟器跑不了原生代码，本包只做了单元测试，要在游戏里看日志确认（尤其放逐后 `deal_damage` 能不能打到被放逐的人：
  `R WON` / `R LOST` 行出现、`swings` 有数字就说明单挑在算）。

## 游戏 0.6.5（0.1.2）

0.6.5 修了「道士大招打带韧性的目标，控制结束后还选不中」：引擎的放逐要是同样按韧性缩短，对手会提前出领域、单挑却还在算。现在领域里对方变回选得中（施放 2 tick 后）领域就结束：两人都出来，偷的属性还回去（日志 `R CUT`）；他自己那一段放逐被缩短、提前选得中时立刻续上。韧性不缩放逐的话这两条都不会触发。

## 领域漩涡跟着领域结束（0.1.3）

用户 2026-10-23：「铁男有点bug吧 出来后死亡领域还在显示？」。漩涡 `r_realm` 是一段 7.2 秒的动画（8 帧的一圈转 9 遍），R 出手时
整段播出去，领域提前结束（对方死在里面、莫德先死、被韧性缩短）也停不下来。现在播一圈（`r_realm_loop`，800 毫秒，
tools/art/import_mordekaiser.py 用同样的 8 帧生成），领域还在就每 `VORTEX_T`（48 tick）再播一圈；领域一结束就不再续，
漩涡最多再转完手上这一圈。

## 0.1.6：状态表每份模拟各删各的（2026-11-06）

玩法不变。11-06 的日志里每一局看的比赛，画面都在开局 1-5 分钟和服务器的预模拟分开（三局换了赢家），排查时查了各附加包里跨模拟共用的状态。莫德凯撒这里：状态表（W 护盾的潜能、领域）超过 4096 行**整张清掉**——同时在跑的别的模拟一下丢了潜能和领域，同一局的
两份模拟在不同的 tick 被清；施法者身上没有编号时（佛耶戈放领域或护盾、上一条命排下的效果）按 (0, 实体) 记，所有模拟共用一行。
现在他每次出生时只删他在这份模拟里前几条命的行；没有编号的施法者借这份模拟里第一个挂着编号的单位的编号（打上记号，不会和那个
单位自己的行撞上）。测试 `a_new_life_forgets_only_its_own_rows_and_an_untagged_caster_borrows`。

## 0.2.0：看得见的单挑（2026-12-09）

用户：「看得见的单挑：规则不变，别人照样碰不到他们。在漩涡那里把两人的样子画出来互相出手，动作和伤害跟着后台的结算走，
伤害改成接近他们真实技能的数值。改成这个试试」。

- **规则不变**：两人照旧都被放逐 7 秒（别人选不中、看不见），偷属性、漩涡、提前结束都和以前一样。引擎只有「对整支敌队
  隐身」（走近了照样被看见、被打）和「放逐」（谁都碰不到、也看不见），没有「只对一个人可见」，所以两人的样子是画出来的。
- **两人的样子**：对手站漩涡左边朝右，播他自己图集里的待机、普攻、技能（附加包副本里每个联盟英雄三条视图
  `league_mordekaiser_rp_<id>_<动作>`，`tools/kit/build_mordekaiser.py --native`）；莫德站右边朝左，播他自己翻过来的一份
  （`league/effects/league_mordekaiser_realm_self`，`tools/art/morde_realm_self.py`：特效不会跟着单位翻面）。主包的
  league.dll 0.9.151 起在点上按每个英雄的 PPU / 局内缩放画他的图集（`league_main` hd.rs `puppet_sheets`，hd_engine 的点上
  缩放改成 1 / (PPU / 大小)），不然高清英雄会画成两倍多大。云顶、终末、渊契的英雄和原版英雄没有傀儡：只结算，画面上只有
  莫德和漩涡。
- **动作跟着结算**：每一边上一段动作播完才接下一段（`next_act`）：冷却好的技能先放，再是到点的普攻（播动作这段时间攒下的
  几下一起打，总伤害不少），都没有就待机。两边技能从各自真实的剩余冷却起算，再错开 0.5 / 1 / 1.5 秒；莫德不放大招。
- **技能伤害**：`src/duel.rs`（`tools/kit/morde_duel_table.py` 从每个英雄的数据生成，256 个英雄）：一个技能放一次打一个人
  的物理、魔法、真实伤害（基础 + 比例 + 自身 / 目标最大生命），效果树里加起来；带条件的分支取有伤害里最小的那支，持续伤害
  按跳数，放一次最多按 攻击 100 / 法强 100 算 500，冷却最短 4 秒。只是放一次大概打多少（打几个人、斩杀、叠层不算）。
- 日志：`R REALM ... the duel: its puppet and skills`（或 `its skills, no puppet` / `attacks only, no puppet`），
  `R END / R WON / R LOST` 行写两边普攻几下、技能几次。
- 测试：`a_side_plays_one_piece_at_a_time_skills_first_then_the_swings_it_saved`、`a_skill_hits_with_its_parts`、
  `the_duel_table_is_sorted_and_has_him`、`every_puppet_has_its_three_views_in_the_copy`、
  `his_own_puppet_lasts_as_long_as_the_table_says`。他的图集重画以后重跑 `tools/art/morde_realm_self.py` 和
  `tools/kit/morde_duel_table.py`（最后一条测试会提醒）。

## 0.2.1：领域的圈画大，两人站在圈里（2026-12-09）

用户看了单挑预览：「特效的圈太小了吧？你不得调整一下吗」，又说「还有1.3倍技能你也要同时调整吧 大地图的」。

- **圈**：漩涡（主包 `league_mordekaiser_big` 的 `r_realm` / `r_realm_loop`）从 46 游戏像素宽画成 112 宽。不是把旧图放大：
  `tools/art/morde_realm_ring.py` 拿同一张 Codex 原图（`mordekaiser_fx_sheet10.png`）按新尺寸重新取样，1x 一份、高清
  （每个游戏像素 2 x 2 个点）一份，清晰度和别的高清特效一样；圈的中线还在脚底。这张图上别的标签一个像素没动。
  `tools/art/import_mordekaiser.py` 的尺寸也改成 112；重跑那个导入以后要再跑 `morde_realm_ring.py`
  （`--check` 查图集里的漩涡是不是它做的）。
- **间距**：`GAP` 7000 改成 18000：两人中心隔 36 个游戏像素（0.2.0 的两人几乎叠成一个）。测试
  `both_puppets_stand_inside_the_ring`：圈每边比傀儡多出半个身子以上。
- **大地图版**（`league_bigmap`）：漩涡不是技能范围，那边也不放大（傀儡是人的大小，大地图的普攻距离也不变），GAP 也不乘
  1.3；大地图包里铁男这张特效图的副本（E、被动、Q 放大了 1.3 倍）换上新的圈，铁男的数据副本带上 0.2.0 的傀儡视图，
  大地图包整个重建。

