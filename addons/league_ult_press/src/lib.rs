//! 「备好式」技能格替 AI 按（用户 2026-10-17：「莎弥拉和卡牌用附加包在合适时机替AI按R，主包保持现在这样」，
//! 之后：大嘴的 R、卡密尔的 E 同样不按）。
//!
//! 这些格子要么只是 3 tick 的「备好」动作（真技能由主包数据在备好期间自己判断时机放出，用不上就退还冷却），要么伤害
//! 全在落地之后。游戏 0.6.4 的 AI 几乎不按（只读观察包，每 10 分钟：莎弥拉 R 0.2 次、崔斯特 R 0.7 次、克格莫 R 0.6–0.9
//! 次，卡密尔 E 每分钟 0.5 次；多数英雄的 R 3–9 次），格子里加 200、1000 的护盾、一次搜敌方英雄、把施放目标放宽都没用。
//! 本包不换主包的英雄（没有 `override/`），只加一个 AI 钩子 `league_ult_press:ult`，在合适的时候替 AI 按下，之后全是
//! 主包（或别的附加包）的数据：
//!
//! - 莎弥拉（`league_samira`，R `Targeting EnemyChampion`，射程 `SAMIRA_RANGE`）：R 好了、射程内有敌方英雄——按 R，
//!   目标是最近的那个。S 评价时这一下就放出「炼狱扳机」，不到 S 就备好 330 tick，期间到了 S 再放。
//!   S 要连着换五种出手打中英雄（枪 / 剑普攻、Q、E 冲刺、落地的 W 旋转），一下打不中 9 秒就掉。游戏的 AI 几乎不对英雄放
//!   E、Q 多半打小兵，40 局一次都没到 S（用户选「帮她连招攒评价」）：R 不按时，`SAMIRA_E_RANGE` 内有敌方英雄、她生命
//!   不低于 `SAMIRA_E_HP`、目标身边 `SAMIRA_E_RANGE` 内的敌方英雄不超过 `SAMIRA_E_CROWD` 个——按 E 冲过去（落地接 W）；
//!   再不然 `SAMIRA_Q_RANGE` 内有敌方英雄、上一下打中英雄的不是 Q——Q 朝他放。其余照旧由 AI 平 A。
//! - 崔斯特（`league_twistedfate`，R `None`）：主包的「命运」备好 600 tick，期间每 10 tick 看一次：他身边 70000 内没有
//!   敌方英雄、360000 内有被我方打过的敌方英雄、那人 60000 内有我方英雄——就揭示敌方英雄、引导后传送过去。本包在
//!   同样的局面才按：他身边 `TF_ALONE` 内没有敌方英雄、生命不低于 `TF_MIN_HP`，而且有个离他 `TF_MIN_FAR` 以外、
//!   `TF_REACH` 以内的我方英雄，`TF_FIGHT` 内贴着敌方英雄（在打架）。
//! - 克格莫（`league_kogmaw`，R `Targeting EnemyChampionRecentlyAttacked`，射程 `KOG_RANGE`）：射程内引擎接受的敌方英雄
//!   （最近被我方打过的）里挑生命比例最低的按 R（大招对残血伤害更高）；一轮三发、之后锁 20 秒都是主包的数据。
//!   不限时游戏里每 10 分钟打了 31.7 发，经典模拟的设计是每局 16.9 发（用户：「大嘴 R 限一限，接近经典模拟设计的频率」）：
//!   开一轮要用一次配额（每 `KOG_VOLLEY_EVERY` tick 攒一次、最多 `KOG_VOLLEYS_MAX` 次），而且要好时机——目标被控住、
//!   生命不到 `KOG_GOOD_HP`、射程内能打的敌方英雄有两个以上，或配额攒满了；一轮开着（`KOG_VOLLEY`）就接着打完。
//! - 卡密尔（`league_camille`，E `Targeting EnemyChampion`）：E 好了、`CAMILLE_RANGE`（主包 E 的射程；附加包钩墙版是
//!   85000，取小的）内有敌方英雄——按 E，目标是最近的那个；钩索、钩墙、冲向敌人由主包 / league_camille_wall 决定。
//! - AI 很少按的小技能和大招（用户：「有问题的英雄全部改成rust」）：只读观察包 21 轮里这些格子好着、身边有敌方英雄时
//!   AI 几乎不按——每 10 分钟迦娜 R 0 次（113 局）、奥莉安娜 R 0.5、辛德拉 0.7、泽拉斯 0.8、凯尔 0.9、烬 1.1、卡尔玛 1.2、
//!   伊芙琳 1.5、卡特琳娜 1.5、费德提克 1.6、瑞兹 1.7（多数英雄 3.5–6 次）；格温 E、佛耶戈 E 一次都没放，奥莉安娜 E 0.8、
//!   卡莉丝塔 E 1.6、希维尔 E 2.5、娑娜 W 3.0、基兰 E 5.0、劫 W 5.5（劫的 W 只有 Q、E 都好着时 AI 才看得到伤害）。
//!   `plan` 按局面替 AI 按，按下去以后的事全是主包的数据：
//!   - 冲上去的（格温 E、佛耶戈 E、卡特琳娜 W；劫的 W 0.6.0 起归 league_zed_mark 的连招钩子）：他生命不低于 `ENGAGE_HP`；目标不在敌方塔下（生命
//!     `DIVE_HP` 以下的除外）、目标身边的敌方英雄不比他身边的我方英雄（含他）多，挑生命比例最低的。AI 正往远处撤时不按。
//!   - 永恩 R（0.5.5，用户：「永恩还是不放大吗」）：冲上去的规则，再加上值得一刀——目标身边 `YONE_R_LINE` 内两个以上敌方英雄、
//!     目标生命不到 `YONE_R_LOW`，或我方有人贴着他；一串的先斩。
//!   - 卡特琳娜 R：她生命不低于 `KAT_R_HP`、自己不在敌方塔下，`KAT_R_REACH` 内的敌方英雄、`KAT_R_RING` 内有两个以上或
//!     目标生命不到 `KAT_R_LOW`。费德提克 R：`FIDDLE_R_RANGE` 内一处 `FIDDLE_STORM` 内有两个以上敌方英雄（或单个生命
//!     不到 `FIDDLE_LOW`）、不在敌方塔下、那里的敌方英雄最多比那里的我方英雄（含他）多一个，朝那里放。
//!   - 远处引导的（泽拉斯 R、烬 R）：身边 `CHANNEL_SAFE` 内没有敌方英雄、生命不低于 `CHANNEL_HP`，射程内生命不到
//!     `CHANNEL_LOW` 的或我方有人贴着在打的，挑生命比例最低的。辛德拉 R：目标生命不到 `SYNDRA_LOW`、被控住，或射程内
//!     两个以上（主包再按法球数和控制决定立刻放还是待命）。
//!   - 备好式的（凯尔、卡尔玛、伊芙琳、奥莉安娜、斯维因的 R：主包待命一段时间等时机，没用上退还冷却）：`*_NEAR` 内有敌方英雄就按。
//!     斯维因（用户 2026-10-19：「乌鸦开大时机挺烂的 一局开不了几次」）：主包的 R 只开 360 tick 的待命窗口，窗口里身边 60000
//!     内有两个敌方英雄、或有敌方英雄（被控住的在 55000 内）而身边有队友才变身（有队友那条是同一天按用户的选择加的），没用上冷却只剩 1 秒；游戏的 AI 难得按一次，那天看的
//!     一局整局只按开过一次（变身时身边已经没有敌方英雄），后台模拟的另一局隔 1–2 分钟一次。本包在 R 好了、`SWAIN_R_NEAR`
//!     内有敌方英雄时按，窗口在打架时一直开着，什么时候变身还是主包判断。
//!     烈娜塔 R 也是一样（用户 2026-10-19：「感觉是不放大招啊 烈娜塔」——看的那一局 11 分半只放出一次）：主包的 R 只开 360 tick
//!     的待命窗口，身边 70000 内两个敌方英雄、或 75000 内有被控住的敌方英雄而 45000 内有队友才放，没用上冷却只剩 1 秒。本包在
//!     R 好了、`RENATA_R_NEAR` 内有敌方英雄时按。
//!     瑞兹 R（也是备好式，主包判断追还是逃）：生命不到 `RYZE_FLEE` 而 `RYZE_THREAT` 内有敌方英雄，或照崔斯特的规则。
//!   - 迦娜 R：她或身边 `JANNA_R_RANGE` 内的队友生命不到 `JANNA_SAVE` 而 `JANNA_THREAT` 内有敌方英雄，或两人以上生命不到
//!     `JANNA_TEAM` 而她身边有敌方英雄。娑娜 W：她或 `SONA_HEAL_R` 内的队友生命不到 `SONA_HURT`。
//!   - 奥莉安娜 E、基兰 E：我方有人（她或射程内的队友）`FIGHT_CONTACT` 内贴着敌方英雄；基兰 E 也追射程内生命不到
//!     `CHASE_LOW` 的。希维尔 E（法术护盾）：`SIVIR_WATCH` 内的敌方英雄 `SIVIR_FRESH` tick 内刚放了技能（冷却开始走），
//!     或她生命不到 `SIVIR_LOW` 而 `SIVIR_CLOSE` 内有敌方英雄。卡莉丝塔 E：主包的「矛够了」标记在、撕裂不在冷却。
//! - 主包所有英雄（`ATTACK_RANGE`）被停住：游戏的 AI 常把他们停在敌方英雄跟前（近战对线时停在 26–32k 外，近战射程 25k；
//!   远程的敌方英雄就在普攻距离内）、下令「走到自己脚下」或什么都不下，站着不打；也会让他们一直跟着敌方英雄走、不出手
//!   （卡兹克）：普攻好了、够得着的敌方英雄（`hold_reach`：近战 `HOLD_REACH`，远程自己的普攻距离）在、AI 只下走路命令
//!   （不是明显往远处撤，`walking_away`）连着 `HOLD_WALKING` tick，也算被停住。
//!   先是卡密尔、瑟提、奥拉夫，之后加上蒙多、赵信、凯尔、洛、亚托克斯、伊芙琳、赛娜，再加上李青、泰达米尔、塔里克，然后扩到所有近战，
//!   最后扩到远程（用户：「远程英雄也补上吧 我发现德莱文这种也有问题」）。
//!   原地站了 `HOLD_STILL` tick（远程和射程被拉长的 `HOLD_STILL_RANGED`，走着不打 `HOLD_WALKING_RANGED`：0.5.4，玩家反馈德莱文、大嘴不 A 人）、
//!   普攻好了、AI 还让他原地站（`holding`）时，`hold_target` 挑人普攻：
//!   他生命不低于 `HOLD_MIN_HP`、目标离敌方塔超过 `TOWER_REACH`、目标身边不比他身边人多；打出一下或 `ENGAGE_TICKS` 后重新算，
//!   AI 自己下了别的命令（普攻、技能、走开）就不管。没有要按的格子时才这样做。
//! - 被控住（眩晕、击飞、沉默等）、正在放技能（施法动作还在播，`busy`：引导中的大招人站着不动、普攻又是好的）、被强制
//!   位移（冲刺、德莱文跑去接斧头）时什么都不做；格子在冷却或还没解锁时不按。冷却由钩子自己看（引擎的「输入合法」不看冷却，
//!   league_pyke 的教训）；引擎不接的命令不下（`is_valid_input`）。
//!
//! 日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_ult_press.log`，每次启动游戏重写，上一次的留在 .prev.log。
//! ORDER = 按了；CAST = 冷却真的开始走（按下去了，莎弥拉记下当时的评价）；FIRED = 莎弥拉的真大招放出（主包的
//! `league_samira_r_on`）；TELEPORT = 崔斯特按下之后一 tick 内移动了 `TF_JUMP` 以上；STYLE = 莎弥拉这一局到过的最高评价，
//! STYLE S #n = 这一局第几次到 S；
//! R ARMED = 备好式大招用掉了（kept）、退还了（refunded），或者等着的时候阵亡了、判断不了（died while armed）。
//! ORDER 行开头也写是哪一场（`[presim m=.. s=..]`，不写 seed）。每种行整个游戏一个计数：你看的那场（画面、观战、回放）
//! 每条都记，服务器的预模拟先记 `LOG_FIRST` 条、之后每 `LOG_EVERY` 条记一条（0.5.8：以前你看的那场也一样限，
//! 2026-11-01 一晚看的 6 场只留下 21 行）。

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use mod_api_stable::*;
// 写死的技能距离在大地图版跟着乘 1.3
use game_places::skill_scale::sk;

const ID: &str = "league_ult_press";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_ult_press") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

pub const SAMIRA: &str = "league_samira";
pub const TF: &str = "league_twistedfate";
pub const KOGMAW: &str = "league_kogmaw";
pub const CAMILLE: &str = "league_camille";
/// 主包莎弥拉 R 的射程（ult range）。
pub const SAMIRA_RANGE: f64 = 50_000.0;
/// 主包莎弥拉真大招放出时挂的 buff（吸血 40，120 tick）。
pub const SAMIRA_R_ON: &str = "league_samira_r_on";
/// 主包莎弥拉的评价 E..S（一次只挂一个）。
pub const SAMIRA_GRADES: [&str; 6] =
    ["league_samira_g1", "league_samira_g2", "league_samira_g3", "league_samira_g4", "league_samira_g5", "league_samira_g6"];
/// 主包：上一下打中英雄的是 Q（同一种出手再来只保住评价，不升）。
pub const SAMIRA_LAST_Q: &str = "league_samira_l_q";
/// E（`Targeting EnemyChampion`，主包射程 60000）：这么近有敌方英雄才冲；她生命不低于这个比例；目标身边这么近的敌方
/// 英雄（含目标）不超过这么多个。
pub const SAMIRA_E_RANGE: f64 = 60_000.0;
pub const SAMIRA_E_HP: f64 = 0.5;
pub const SAMIRA_E_CROWD: usize = 2;
/// 用户 2026-10-23：「莎米拉无脑乱上」——0.5.x 见人就冲（一局对满血的茂凯、奎桑提冲十几次）。现在只冲生命不高于
/// `SAMIRA_E_PREY` 的，或者身边 `SAMIRA_E_TEAM` 内已经有我方英雄在打的；能冲的里先冲生命最少的。
pub const SAMIRA_E_PREY: f64 = 0.5;
pub const SAMIRA_E_TEAM: f64 = 40_000.0;
/// Q（`Direction`，主包射程 90000，枪弹打中第一个敌人就停）：这么近有敌方英雄才朝他放。
pub const SAMIRA_Q_RANGE: f64 = 70_000.0;
/// Q 打不打得到他（主包 build_samira.py 的 P）：她身边 `SAMIRA_Q_CLOSE`（q_close）内有敌人就是剑扫，扇形半径 `SAMIRA_Q_CONE`
/// （q_cone_r）；不然开枪，枪弹（q_rad 5000 宽）打中第一个敌人就停，离直线 `SAMIRA_Q_LANE` 内、比他近的小兵、野怪会挡住。
/// 0.6.0（玩家反馈「莎弥拉：她的评分永远达不到S级」）：Q 多半扫到、打到小兵，不算评价。
pub const SAMIRA_Q_CLOSE: f64 = 28_000.0;
pub const SAMIRA_Q_CONE: f64 = 32_000.0;
pub const SAMIRA_Q_LANE: f64 = 10_000.0;
/// 评价到了这一级（C）就不再只冲残血：E 冲过去、落地接 W，是攒评价最快的两下（0.6.0：11-02 后台一场 18.5 分钟只按了 12 次 E、
/// 到过两次 S）。
pub const SAMIRA_E_GRADE: usize = 3;
/// 崔斯特：身边这么近有敌方英雄就不按（主包门槛 70000，多留一点）。
pub const TF_ALONE: f64 = 75_000.0;
/// 我方英雄这么近贴着敌方英雄算在打架（主包门槛：敌方英雄 60000 内有我方英雄）。
pub const TF_FIGHT: f64 = 50_000.0;
/// 那个敌方英雄离他这么近以内（主包门槛 360000，少留一点：备好后人还会走）。
pub const TF_REACH: f64 = 340_000.0;
/// 那个我方英雄离他至少这么远才值得传送。
pub const TF_MIN_FAR: f64 = 100_000.0;
/// 生命比例低于这个不传送过去送死。
pub const TF_MIN_HP: f64 = 0.4;
/// 一 tick 内移动超过这么多算传送了（日志用）。
pub const TF_JUMP: f64 = 50_000.0;
/// 主包克格莫 R 的射程（r_range）。
pub const KOG_RANGE: f64 = 130_000.0;
/// 引擎每 tick 最多问几个克格莫 R 的目标（生命比例从低到高）。
const KOG_ASK: usize = 5;
/// 主包克格莫一轮炮击开着时挂的 buff（第一发挂上，第三发去掉）。
pub const KOG_VOLLEY: &str = "league_kogmaw_r_vol";
/// 克格莫开一轮的配额：每这么多 tick 攒一次、最多攒这么多次（用户：「大嘴 R 限一限，接近经典模拟设计的频率」：
/// 经典模拟每局 16.9 发 = 每 10 分钟约 5.6 轮；不限时游戏里每 10 分钟 31.7 发）。
pub const KOG_VOLLEY_EVERY: usize = 6_000;
pub const KOG_VOLLEYS_MAX: f64 = 2.0;
/// 有配额时这样才开一轮：目标生命不到这个比例、或被控住、或射程内能打的敌方英雄有两个以上、或配额攒满了。
pub const KOG_GOOD_HP: f64 = 0.5;
/// 卡密尔 E：主包的射程（league_camille_wall 的副本是 85000）。
pub const CAMILLE_RANGE: f64 = 60_000.0;

// AI 很少按的小技能和大招（射程都照主包数据的格子）
pub const ZED: &str = "league_zed";
pub const GWEN: &str = "league_gwen";
pub const VIEGO: &str = "league_viego";
pub const KATARINA: &str = "league_katarina";
pub const ORIANNA: &str = "league_orianna";
pub const SIVIR: &str = "league_sivir";
pub const SONA: &str = "league_sona";
pub const ZILEAN: &str = "league_zilean";
pub const KALISTA: &str = "league_kalista";
pub const JANNA: &str = "league_janna";
pub const SYNDRA: &str = "league_syndra";
pub const XERATH: &str = "league_xerath";
pub const KAYLE: &str = "league_kayle";
pub const JHIN: &str = "league_jhin";
pub const KARMA: &str = "league_karma";
pub const EVELYNN: &str = "league_evelynn";
pub const FIDDLESTICKS: &str = "league_fiddlesticks";
pub const RYZE: &str = "league_ryze";
pub const APHELIOS: &str = "league_aphelios";
pub const VLADIMIR: &str = "league_vladimir";
pub const SWAIN: &str = "league_swain";
pub const RENATA: &str = "league_renata";
pub const WUKONG: &str = "league_wukong";
pub const YONE: &str = "league_yone";
/// Armed ults the hook does not press, their R slot watched for the `R ARMED` lines only (0.6.1).
pub const RELL: &str = "league_rell";
pub const LULU: &str = "league_lulu";
pub const TRYNDAMERE: &str = "league_tryndamere";
/// 冲上去的技能：他生命不低于这个才冲；目标在敌方塔下也冲的残血线。
pub const ENGAGE_HP: f64 = 0.4;
pub const DIVE_HP: f64 = 0.25;
// 劫的 W（0.5.x：Q 好着才按，W-E-Q 一起出手）0.6.0 起不在这里：玩家反馈「劫：他不会打连招」（2026-11-03），劫的 W、E、Q、R
// 整套连招归 league_zed_mark 的 AI 钩子（`league_zed_mark:combo`），两个钩子不抢同一个格子。
pub const GWEN_E_RANGE: f64 = 45_000.0;
pub const VIEGO_E_RANGE: f64 = 46_000.0;
/// 卡特琳娜 W（`EnemyChampionRecentlyAttacked`：引擎只接最近被我方打过的）。
pub const KATARINA_W_RANGE: f64 = 55_000.0;
/// 卡特琳娜 R（射程 30000，旋转时刀飞向 50000 内每个敌方英雄）。
pub const KAT_R_REACH: f64 = 25_000.0;
pub const KAT_R_RING: f64 = 50_000.0;
pub const KAT_R_LOW: f64 = 0.5;
pub const KAT_R_HP: f64 = 0.3;
/// 奥莉安娜 E 的射程；R 待命 6 秒（球附近有敌方英雄就放），这么近有敌方英雄就按。
pub const ORI_E_RANGE: f64 = 75_000.0;
pub const ORI_R_NEAR: f64 = 60_000.0;
/// 在打架：我方有人离敌方英雄这么近。
pub const FIGHT_CONTACT: f64 = 40_000.0;
/// 希维尔 E（法术护盾，射程 65000）。
pub const SIVIR_E_RANGE: f64 = 65_000.0;
pub const SIVIR_WATCH: f64 = 60_000.0;
pub const SIVIR_FRESH: usize = 20;
pub const SIVIR_LOW: f64 = 0.4;
pub const SIVIR_CLOSE: f64 = 40_000.0;
/// 娑娜 W（射程 80000，治疗她和 60000 内一名队友）。
pub const SONA_W_RANGE: f64 = 80_000.0;
pub const SONA_HEAL_R: f64 = 60_000.0;
pub const SONA_HURT: f64 = 0.7;
/// 基兰 E 的射程；追：射程内生命比例不到这个的敌方英雄。
pub const ZILEAN_E_RANGE: f64 = 70_000.0;
pub const CHASE_LOW: f64 = 0.4;
/// 卡莉丝塔 E（`EnemyChampionRecentlyAttacked`）：主包「矛够了」的标记、撕裂的冷却标记。
pub const KALISTA_E_RANGE: f64 = 100_000.0;
pub const KALISTA_E_OK: &str = "league_kalista_e_ok";
pub const KALISTA_E_CD: &str = "league_kalista_e_cd";
/// 迦娜 R（`AllyChampion` 40000，治疗她身边 40000 内的友方英雄）。
pub const JANNA_R_RANGE: f64 = 40_000.0;
pub const JANNA_SAVE: f64 = 0.35;
pub const JANNA_TEAM: f64 = 0.6;
pub const JANNA_THREAT: f64 = 50_000.0;
/// 辛德拉 R 的射程。
pub const SYNDRA_R_RANGE: f64 = 75_000.0;
pub const SYNDRA_LOW: f64 = 0.6;
/// 远处引导的大招（泽拉斯 R 220000、烬 R 180000，站着引导 5–6 秒，被控就断）。
pub const CHANNEL_SAFE: f64 = 45_000.0;
pub const CHANNEL_HP: f64 = 0.4;
pub const CHANNEL_LOW: f64 = 0.5;
pub const XERATH_R_REACH: f64 = 160_000.0;
pub const JHIN_R_REACH: f64 = 140_000.0;
/// 备好式的大招：这么近有敌方英雄就按（凯尔 R 射程 50000、卡尔玛 70000、伊芙琳的扇形半径 45000）。
pub const KAYLE_R_NEAR: f64 = 50_000.0;
pub const KARMA_R_NEAR: f64 = 70_000.0;
pub const EVELYNN_R_NEAR: f64 = 45_000.0;
/// 斯维因 R（备好式，`Targeting EnemyChampion` 55000：主包待命 360 tick，身边 60000 内两个敌方英雄、或有敌方英雄且 45000 内
/// 有队友才变身，没用上冷却只剩 60 tick）：射程内有敌方英雄就按。
pub const SWAIN_R_NEAR: f64 = 55_000.0;
/// 烈娜塔 R（备好式，`Targeting EnemyChampion` 75000：主包待命 360 tick，身边 70000 内两个敌方英雄、或射程内有被控住的敌方
/// 英雄且 45000 内有队友才放，没用上冷却只剩 60 tick）：射程内有敌方英雄就按。
pub const RENATA_R_NEAR: f64 = 75_000.0;
/// 悟空 R（备好式，`Targeting EnemyChampion` 60000：主包待命 900 tick，备好时普攻、28000 内有敌方英雄就转，第一下击飞；没用上
/// 冷却退还）：这么近有敌方英雄就按（用户 2026-10-24：「猴子开大不能把敌方英雄击飞？」——游戏里 AI 从没按过他的 R）。
pub const WUKONG_R_NEAR: f64 = 40_000.0;
/// 永恩 R（用户 2026-10-25：「永恩还是不放大吗」「给永恩加上替 AI 按大招的规则」）：格子的射程（主包 `ult.range`）、
/// 一条直线上算一堆的范围、算残血的生命比例。
pub const YONE_R_RANGE: f64 = 80_000.0;
pub const YONE_R_LINE: f64 = 30_000.0;
pub const YONE_R_LOW: f64 = 0.5;
/// 备好式大招按下后看这么久：冷却一下掉了很多就是退还了，没掉就是用掉了（最长的凯尔待命 900 tick）。
pub const ARM_WATCH: usize = 960;
/// 退还的样子（0.6.4）：数据退还冷却靠一个 3 tick 的 buff，`ult_cooldown_mult` 至少这么多（最小的是厄斐琉斯的 r_reset 300，
/// 别的 4900 或 r_cd x 100 / 60 - 100），冷却跟着缩到剩 1 秒左右。冷却一下少了 10 tick 以上、他身上又有这样的 buff，才是退还：
/// 11-08 的日志里泰达米尔真的开了大（RAGE）4 tick、12 tick 后冷却也掉过一截，被记成了「refunded」。
pub const REFUND_MULT: i32 = 300;
/// 骑在队友身上的悠米（league_yuumi 挂的 buff）：她的「待着别动」是骑着，站桩规则不管她（0.6.4）。
pub const YUUMI_RIDE: &str = "league_yuumi_w_on";
/// 两次 think 隔了这么多 tick 以上（平时每 tick 一次；阵亡期间没有），冷却自己走掉的就比「退还」的门槛（一下少 10 tick 以上）
/// 还多：备好式大招的观察就此作废（只是日志）。
const THINK_GAP: usize = 10;
/// 费德提克 R（`Position` 80000，引导 1 秒后传过去，鸦群打 45000 内的敌人）。
pub const FIDDLE_R_RANGE: f64 = 80_000.0;
pub const FIDDLE_STORM: f64 = 45_000.0;
pub const FIDDLE_LOW: f64 = 0.4;
/// 瑞兹 R（备好式，主包每 10 tick 判断传去打架还是逃命）：逃命的生命线和威胁距离；去打架照崔斯特（`tf_fight`）。
pub const RYZE_FLEE: f64 = 0.35;
pub const RYZE_THREAT: f64 = 60_000.0;
/// 厄斐琉斯 R（备好式，冷却 25 秒：主包待命 6 秒，正被我方打的敌方英雄身边还有别人、或被控住才放，没用上缩短冷却）：
/// 这么近有敌方英雄就按。观察包里每 10 分钟只按 3.2 次。
pub const APHELIOS_R_NEAR: f64 = 90_000.0;
/// 弗拉基米尔 R（`EnemyChampionRecentlyAttacked` 60000，血云半径 26000）：目标生命不到 `VLAD_R_LOW`，或血云里能罩住两个以上
/// 敌方英雄。观察包里每 10 分钟 3.8 次。
pub const VLAD_R_RANGE: f64 = 60_000.0;
pub const VLAD_R_CLOUD: f64 = 26_000.0;
pub const VLAD_R_LOW: f64 = 0.5;
/// 对线被 AI 停住的近战（用户：「卡密尔、瑟提、奥拉夫对线被 AI 停住时，附加包替她们上去平 A（血量够、不在对面塔下、
/// 不被以少打多）」）：只读观察包里她们常在对面英雄 26–32k 外（近战射程 25k）被 AI 下令「走到自己脚下」站着。
/// 之后（用户：「站桩的按照之前卡密尔那样改 然后合并」）：观察包里同样被停住的——站着不动 13–36%、其中 5–12% 是 AI 下令
/// 「走到自己脚下」（盖伦、贾克斯 3–4% / 1%）——蒙多、赵信、凯尔、洛、亚托克斯、伊芙琳、赛娜。
/// 再之后（用户：「李青、泰达米尔、塔里克照卡蜜尔的规则加进站桩名单，做完开 PR」）：前十位身边有敌方英雄时站着不动
/// 瑟提 22.7% → 16.8%、奥拉夫 18.0% → 12.4%、亚托克斯 14.3% → 10.0%，名单外的不变；站着不动 18–23% 的李青、泰达米尔
/// （其中 9.6% 是「走到自己脚下」）、塔里克（94% 是什么命令都没下）。
/// 最后（玩家视频里墨菲特和敌人叠在一起也不出手；用户：「站桩规则扩到所有近战英雄（自己有 AI 钩子的逐个确认）」）：观察包
/// 第 13–20 轮里名单外的近战一样站着——魔腾 23.1%、墨菲特 19.9%、芮尔 18.0%、德莱厄斯 15.6%、雷克塞 15.3%、阿木木 14.9%、
/// 永恩 13.7%、蕾欧娜、菲奥娜 13.4%、布里茨 13.0%、莉莉娅 12.1%（盖伦 2.9%、格温 3.0%、劫 3.2%）。所以换成「所有近战」：
/// 主包数据里普攻距离不超过 `MELEE_RANGE` 的英雄。
/// 自己有 AI 钩子的英雄逐个看过：布隆、伊莉丝、杰斯、奈德丽、尼菈、塔姆、李青、泰达米尔的钩子只改 AI 要放的技能（换目标或
/// 换时机），艾瑞莉娅的只在 Q 射程里没有敌方英雄时跳小兵，魔腾的鬼影重重只改打向黑暗里的出手，回城日志和米利欧看别人的
/// 钩子只看不改——AI 让他原地站着时它们都不下命令。德莱厄斯、派克能斩杀时 AI 没想放也按 R：钩子按优先级从低到高
/// 依次跑、后跑的可以换掉前面的命令（champion-data 第 8 节），他们的钩子后跑就把这里的普攻换成 R，先跑的话这里看到的是 R、
/// 不算原地站——斩杀照样出手。
/// 再之后（用户：「远程英雄也补上吧 我发现德莱文这种也有问题」「大招这种可能也是」）：远程一样被停住——观察包里卡尔玛身边
/// 28–39k 有敌方英雄（她的普攻距离 55k）、普攻好着，AI 下令「走到自己脚下」或什么都不下，和近战一样；德莱文每分钟只平 A
/// 7.9 次（其他射手 14–17 次）。所以换成主包所有英雄：近战照旧打 `HOLD_REACH` 内的，远程只打自己普攻距离内的（站着就打得到，
/// 不往前走），盯住的目标走出普攻距离 `RANGED_KEEP` 以外就不追。远程英雄自己的 AI 钩子：巴德、伊莉丝、杰斯、卡莉丝塔、
/// 千珏、奈德丽只改自己要放的技能，米利欧看别人的钩子只看不改；烈娜塔的狂暴钩子优先级 1000000、最后跑，被她大招扫中的人
/// 照样由它控制。引擎接口读不到普攻距离，表照数据写在这里，单元测试 `attack_ranges_match_the_data` 逐个对照
/// league/champion，加了新英雄没补进来就报错。
pub const MELEE_RANGE: u64 = 30_000;
pub const ATTACK_RANGE: [(&str, u64); 173] = [
    ("league_aatrox", 26000),
    ("league_ahri", 55000),
    ("league_akali", 24000),
    ("league_alistar", 25000),
    ("league_amumu", 25000),
    ("league_anivia", 55000),
    ("league_annie", 60000),
    ("league_aphelios", 55000),
    ("league_ashe", 60000),
    ("league_bard", 52000),
    ("league_blitzcrank", 25000),
    ("league_brand", 52000),
    ("league_braum", 25000),
    ("league_briar", 24000),
    ("league_caitlyn", 65000),
    ("league_camille", 25000),
    ("league_cassiopeia", 60000),
    ("league_chogath", 26000),
    ("league_corki", 55000),
    ("league_darius", 25000),
    ("league_diana", 24000),
    ("league_draven", 55000),
    ("league_drmundo", 25000),
    ("league_ekko", 24000),
    ("league_elise", 23000),
    ("league_evelynn", 24000),
    ("league_ezreal", 55000),
    ("league_fiddlesticks", 50000),
    ("league_fiora", 25000),
    ("league_fizz", 24000),
    ("league_galio", 25000),
    ("league_gangplank", 26000),
    ("league_garen", 25000),
    ("league_gnar", 25000),
    ("league_gragas", 25000),
    ("league_graves", 46000),
    ("league_gwen", 24000),
    ("league_hecarim", 25000),
    ("league_heimerdinger", 55000),
    ("league_hwei", 55000),
    ("league_ivern", 47500),
    ("league_illaoi", 25000),
    ("league_irelia", 25000),
    ("league_janna", 60000),
    ("league_jarvaniv", 26000),
    ("league_udyr", 25000),
    ("league_qiyana", 25000),
    ("league_ziggs", 55000),
    ("league_jax", 25000),
    ("league_jayce", 25000),
    ("league_jhin", 55000),
    ("league_jinx", 64500),
    ("league_kaisa", 55000),
    ("league_kalista", 52500),
    ("league_karma", 55000),
    ("league_karthus", 50000),
    ("league_kassadin", 24000),
    ("league_katarina", 23000),
    ("league_kayle", 25000),
    ("league_kayn", 24000),
    ("league_kennen", 55000),
    ("league_khazix", 23000),
    ("league_kindred", 55000),
    ("league_kogmaw", 55000),
    ("league_ksante", 25000),
    ("league_leblanc", 52500),
    ("league_leesin", 23000),
    ("league_leona", 25000),
    ("league_lillia", 25000),
    ("league_lissandra", 55000),
    ("league_lucian", 55000),
    ("league_lulu", 55000),
    ("league_lux", 55000),
    ("league_malphite", 25000),
    ("league_maokai", 26000),
    ("league_mel", 55000),
    ("league_malzahar", 52000),
    ("league_masteryi", 25000),
    ("league_milio", 53000),
    ("league_missfortune", 55000),
    ("league_mordekaiser", 25000),
    ("league_morgana", 50000),
    ("league_naafiri", 23000),
    ("league_nami", 55000),
    ("league_nasus", 26000),
    ("league_nautilus", 25000),
    ("league_neeko", 55000),
    ("league_nidalee", 23000),
    ("league_nilah", 30000),
    ("league_nocturne", 23000),
    ("league_olaf", 25000),
    ("league_ornn", 25000),
    ("league_orianna", 55000),
    ("league_pantheon", 27000),
    ("league_poppy", 25000),
    ("league_pyke", 24000),
    ("league_quinn", 52500),
    ("league_rakan", 40000),
    ("league_rammus", 25000),
    ("league_reksai", 26000),
    ("league_rell", 25000),
    ("league_renata", 55000),
    ("league_renekton", 25000),
    ("league_rengar", 23000),
    ("league_riven", 25000),
    ("league_ryze", 55000),
    ("league_samira", 55000),
    ("league_senna", 62000),
    ("league_seraphine", 55000),
    ("league_sett", 25000),
    ("league_shaco", 23000),
    ("league_shen", 25000),
    ("league_shyvana", 25000),
    ("league_sion", 25000),
    ("league_sivir", 55000),
    ("league_smolder", 55000),
    ("league_sona", 55000),
    ("league_soraka", 60000),
    ("league_sylas", 26000),
    ("league_swain", 52000),
    ("league_syndra", 55000),
    ("league_tahmkench", 28000),
    ("league_talon", 23000),
    ("league_taric", 25000),
    ("league_teemo", 50000),
    ("league_thresh", 48000),
    ("league_tristana", 55000),
    ("league_tryndamere", 25000),
    ("league_twistedfate", 57500),
    ("league_twitch", 55000),
    ("league_urgot", 38000),
    ("league_varus", 57500),
    ("league_vayne", 55000),
    ("league_veigar", 55000),
    ("league_velkoz", 55000),
    ("league_vex", 55000),
    ("league_vi", 24000),
    ("league_viego", 26000),
    ("league_viktor", 55000),
    ("league_vladimir", 48000),
    ("league_volibear", 25000),
    ("league_warwick", 25000),
    ("league_wukong", 26000),
    ("league_akshan", 55000),
    ("league_xayah", 57500),
    ("league_xerath", 55000),
    ("league_xinzhao", 26000),
    ("league_yasuo", 25000),
    ("league_yone", 25000),
    ("league_yunara", 57500),
    ("league_yuumi", 50000),
    ("league_zed", 23000),
    ("league_zeri", 60000),
    ("league_zilean", 55000),
    ("league_zoe", 55000),
    ("league_zyra", 55000),
    ("league_aurora", 55000),
    ("league_nunu", 25000),
    ("league_azir", 52500),
    ("league_zac", 25000),
    ("league_singed", 20000),
    ("league_belveth", 24000),
    ("league_taliyah", 55000),
    ("league_aurelionsol", 55000),
    ("league_sejuani", 25000),
    ("league_kled", 25000),
    ("league_yorick", 25000),
    ("league_ambessa", 25000),
    ("league_rumble", 25000),
    ("league_trundle", 25000),
    ("league_locke", 23000),
    ("league_skarner", 25000),
    ("league_zaahen", 25000),
];
/// 远程：盯住的目标走出普攻距离这么多就不追。
pub const RANGED_KEEP: f64 = 10_000.0;

/// [`ATTACK_RANGE`] 按名字查的表：原来每次在 173 个英雄里一个个比名字，decide 每次 think 要查好几回（2026-11-22 过日采样）。
/// 同名的只留表里第一个，和原来的 find 一样。
static ATTACK_RANGE_BY_NAME: LazyLock<HashMap<&'static str, u64>> = LazyLock::new(|| {
    let mut m = HashMap::with_capacity(ATTACK_RANGE.len());
    for &(n, r) in ATTACK_RANGE.iter() {
        m.entry(n).or_insert(r);
    }
    m
});

/// 主包数据里的普攻距离（不是主包的英雄就 `None`）。
pub fn attack_range(name: &str) -> Option<u64> {
    ATTACK_RANGE_BY_NAME.get(name).copied()
}

/// 交给站桩规则管的英雄：主包所有英雄。
pub fn is_holder(name: &str) -> bool {
    attack_range(name).is_some()
}

/// 这一 tick 归不归站桩规则管：主包的英雄，骑在队友身上的悠米（`YUUMI_RIDE`）除外（0.6.4，11-08 的日志：她骑着时 AI 让她
/// 「待着」，被当成站住不打，10 次 A ORDER 里 8 次下给了骑着的她——league_yuumi 的钩子和本包同一优先级、本包先跑）。
pub fn holds(name: &str, riding: bool) -> bool {
    is_holder(name) && !riding
}

/// 备好式大招的冷却是不是被数据退还了（0.6.4）：一下少了 10 tick 以上，而且他身上有退还的 buff（`ult_cooldown_mult` 不少于
/// `REFUND_MULT`）；别的东西缩短的冷却不算。
pub fn refund_seen(prev: usize, now: usize, cut_mult: i32) -> bool {
    prev > now + 10 && cut_mult >= REFUND_MULT
}

/// 被停住时打多远内的敌方英雄、盯住以后走出多远就不追：近战 `HOLD_REACH` / `HOLD_KEEP`；远程是自己的普攻距离、再加 `RANGED_KEEP`。
/// [`hold_reach`] with the attack range her buffs add (`range`: league_kayle's Ascension +27500 at rank 5, +10000 at
/// rank 12): the AI stands her at the stretched reach, and with the table's melee 25000 she was never seen held
/// there - the user, 2026-10-21: 「凯尔…攻击英雄判断会占在升阶范围外毫无作用只用技能拉扯，只有当敌方到达默认攻击范围才
/// 会进行攻击」.
pub fn hold_reach_with(name: &str, extra: f64) -> (f64, f64) {
    if extra <= 0.0 {
        return hold_reach(name);
    }
    let r = attack_range(name).unwrap_or(0) as f64 + extra;
    let base = hold_reach(name);
    (base.0.max(r), base.1.max(r + RANGED_KEEP))
}

pub fn hold_reach(name: &str) -> (f64, f64) {
    match attack_range(name) {
        Some(r) if r > MELEE_RANGE => (r as f64, r as f64 + RANGED_KEEP),
        _ => (HOLD_REACH, HOLD_KEEP),
    }
}
/// 原地站了这么多 tick、普攻好了、AI 还在让她原地站（没下命令，或「走到」离她 `HOLD_HERE` 以内的地方）才算被停住。
pub const HOLD_STILL: usize = 15;
/// 走着不打（玩家 yodajones12：「Kha'zix sometimes following opponent and not attacking」）：只读观察包里卡兹克身边 50000 内
/// 有敌方英雄的 3 秒里，AI 下了约 25 次走路命令、0–2 次普攻，最近的敌方英雄在 19–46k（他的普攻射程 23000），原地站着不动只有
/// 5–7%——`HOLD_STILL` 抓不到。普攻好了、`HOLD_REACH` 内有敌方英雄、AI 只下走路命令或不下命令、不是往远处撤，连着这么多 tick
/// 也算被停住。
pub const HOLD_WALKING: usize = 30;
/// 远程（自己的普攻距离超过 `MELEE_RANGE`，或射程 buff 拉长了普攻：league_kayle 的升阶、league_kogmaw 的 W）等得短一半
/// （0.5.4，玩家反馈德莱文、大嘴不 A 人，用户 2026-10-25：「德莱文和大嘴别人反馈是有问题的」）：远程站着就打得到，被停住的
/// 每一 tick 都是白丢的输出；近战照旧等 `HOLD_STILL` / `HOLD_WALKING`，免得打断 AI 自己的走位。
pub const HOLD_STILL_RANGED: usize = 8;
pub const HOLD_WALKING_RANGED: usize = 15;

/// How long he stands / walks without attacking before he counts as held: (`HOLD_STILL`, `HOLD_WALKING`) for melee,
/// the `_RANGED` pair for a ranged attack or a melee one stretched by a range buff.
pub fn hold_waits(name: &str, stretched: bool) -> (usize, usize) {
    if stretched || attack_range(name).is_some_and(|r| r > MELEE_RANGE) {
        (HOLD_STILL_RANGED, HOLD_WALKING_RANGED)
    } else {
        (HOLD_STILL, HOLD_WALKING)
    }
}
/// 走路的目的地比他现在离目标远这么多以上，就是在撤（拉开、回撤）：那是 AI 自己的打算，不算被停住。
pub const HOLD_AWAY: f64 = 10_000.0;
pub const HOLD_HERE: f64 = 3_000.0;
/// 近战：这么近的敌方英雄才上去打（观察到的停住距离 26–32k）；打上了之后对方走到 `HOLD_KEEP` 以外就不追。
pub const HOLD_REACH: f64 = 35_000.0;
pub const HOLD_KEEP: f64 = 45_000.0;
/// 血量够：她的生命比例不低于这个。
pub const HOLD_MIN_HP: f64 = 0.5;
/// 不在对面塔下：目标离敌方塔不到这么远就不打（league_irelia / league_kassadin 的塔下范围）。
pub const TOWER_REACH: f64 = 75_000.0;
/// 不被以少打多：目标身边这么近的敌方英雄（含目标）不多于她身边的我方英雄（含她）。
pub const CROWD_R: f64 = 60_000.0;
/// 上去之后最多替 AI 盯这么多 tick（打出一下就重新算）。
pub const ENGAGE_TICKS: usize = 90;
/// 按下后这么多 tick 内冷却开始走，就算按下去了；之后这么多 tick 内看有没有放出真大招 / 传送。
const ORDER_FRESH: usize = 30;
const WATCH_AFTER: usize = 700;

// ===================== 日志 =====================

static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_ULT_PRESS_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_ult_press.log");
        }
    }
    PathBuf::from("league_ult_press.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

fn wlog(msg: impl AsRef<str>) {
    // the file stays open: opening and closing it for every line took 0.6 ms a line in game (league_kindred)
    let mut file = LOG_FILE.lock().unwrap_or_else(|e| e.into_inner());
    if file.is_none() {
        *file = OpenOptions::new().create(true).append(true).open(&*LOG_PATH).ok();
    }
    if let Some(f) = file.as_mut() {
        let _ = f.write_all(format!("{}\n", msg.as_ref()).as_bytes());
    }
}

/// 日志条数：每种整个游戏先写 `LOG_FIRST` 条，之后每 `LOG_EVERY` 条一条；`shown`（你看的那场）每条都写。
const LOG_FIRST: usize = 40;
const LOG_EVERY: usize = 50;

static COUNTS: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn counted(kind: String, shown: bool) -> Option<usize> {
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.entry(kind).or_insert(0);
    *n += 1;
    (shown || *n <= LOG_FIRST || *n % LOG_EVERY == 0).then_some(*n)
}

/// The match on screen (the client's view, spectating, a replay), not a server presim.
fn on_screen(sim: &StableSim<'_>) -> bool {
    sim.sim_origin().and_then(|o| SimOriginKindV1::from_code(o.kind)).is_some_and(|k| {
        matches!(k, SimOriginKindV1::ClientMatchView | SimOriginKindV1::ClientSpectate | SimOriginKindV1::ClientReplay)
    })
}

/// Which sim: `presim m=841 s=-` (the server's presim of match 841), `view m=750 s=1` (set 1 of 750 on screen), ...
fn run(sim: &StableSim<'_>) -> String {
    let o = sim.sim_origin().unwrap_or_default();
    let kind = match SimOriginKindV1::from_code(o.kind) {
        Some(SimOriginKindV1::ServerPresim) => "presim",
        Some(SimOriginKindV1::ClientMatchView) => "view",
        Some(SimOriginKindV1::ClientSpectate) => "spectate",
        Some(SimOriginKindV1::ClientReplay) => "replay",
        Some(SimOriginKindV1::Tool) => "tool",
        _ => "unknown",
    };
    let m = |v: u64| if v == SimOriginV1::NONE { "-".to_string() } else { v.to_string() };
    format!("{kind} m={} s={}", m(o.match_id), m(o.set_index))
}

fn head(sim: &StableSim<'_>, id: usize) -> String {
    let name = sim.get_entity(id).and_then(|e| e.name()).unwrap_or_default();
    format!("[{} seed={}] t={} {name}#{id}", run(sim), sim.seed(), sim.tick())
}

fn who(sim: &StableSim<'_>, id: usize) -> String {
    sim.get_entity(id).and_then(|e| e.name()).map_or_else(|| format!("#{id}"), |n| format!("{n}#{id}"))
}

// ===================== 什么时候按（单元测试用） =====================

pub fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// 一个敌方 / 我方英雄：id、位置、生命比例。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Unit {
    pub id: usize,
    pub at: (f64, f64),
    pub hp: f64,
}

/// `range` 内最近的敌方英雄（莎弥拉的 R、卡密尔的 E）。
pub fn nearest_in(me: (f64, f64), range: f64, enemies: &[Unit]) -> Option<usize> {
    enemies
        .iter()
        .map(|u| (u.id, dist(me, u.at)))
        .filter(|&(_, d)| d <= range)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

/// 崔斯特：他一个人（`TF_ALONE` 内没有敌方英雄）、生命够，远处（`TF_MIN_FAR`..`TF_REACH`）有我方英雄 `TF_FIGHT` 内贴着
/// 敌方英雄 -> `(那个敌方英雄, 那个我方英雄)`，挑离他最近的一组。
pub fn tf_fight(me: (f64, f64), hp: f64, allies: &[Unit], enemies: &[Unit]) -> Option<(usize, usize)> {
    if hp < TF_MIN_HP || enemies.iter().any(|u| dist(me, u.at) <= sk(TF_ALONE)) {
        return None;
    }
    let mut best: Option<(usize, usize, f64)> = None;
    for a in allies {
        if dist(me, a.at) < TF_MIN_FAR {
            continue;
        }
        for e in enemies {
            let reach = dist(me, e.at);
            if dist(a.at, e.at) <= sk(TF_FIGHT) && reach <= sk(TF_REACH) && best.is_none_or(|b| reach < b.2) {
                best = Some((e.id, a.id, reach));
            }
        }
    }
    best.map(|(e, a, _)| (e, a))
}

/// `p` 挡在 `a` 打向 `b` 的路上：在两人之间（比 `b` 近），离这条直线不到 `lane`。
fn on_the_way(a: (f64, f64), b: (f64, f64), p: (f64, f64), lane: f64) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    if len2 <= 0.0 {
        return false;
    }
    let s = ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2;
    if !(0.0..1.0).contains(&s) {
        return false;
    }
    dist(p, (a.0 + s * dx, a.1 + s * dy)) <= lane
}

/// 莎弥拉的 Q 打不打得到 `t` 处的敌方英雄（`blockers`：她身边的敌方小兵、野怪）。他在 `SAMIRA_Q_CLOSE` 内：是剑扫，扫得到他；
/// 身边有小兵野怪：是剑扫，他在扇形半径 `SAMIRA_Q_CONE` 内才扫得到；不然是开枪：路上没有小兵野怪挡着才打得到。
pub fn samira_q_reaches(me: (f64, f64), t: (f64, f64), blockers: &[(f64, f64)]) -> bool {
    let d = dist(me, t);
    if d <= sk(SAMIRA_Q_CLOSE) {
        return true;
    }
    if blockers.iter().any(|&b| dist(me, b) <= sk(SAMIRA_Q_CLOSE)) {
        return d <= sk(SAMIRA_Q_CONE);
    }
    !blockers.iter().any(|&b| on_the_way(me, t, b, sk(SAMIRA_Q_LANE)))
}

/// 莎弥拉这一 tick 按什么（先后顺序，引擎接哪个就是哪个）：`ready` = Q、E、R 好了没有，`last_q` = 上一下打中英雄的是 Q，
/// `grade` = 现在的评价（1..6 = E..S，0 = 没有），`blockers` = 她身边的敌方小兵、野怪。
/// R：射程内最近的敌方英雄；E：`SAMIRA_E_RANGE` 内、她生命够、目标身边不挤、目标残血或身边有我方英雄在打的（评价到了
/// `SAMIRA_E_GRADE` 就不挑残血，冲上去接着攒），生命最少的那个；Q：`SAMIRA_Q_RANGE` 内打得到（[`samira_q_reaches`]）的最近的、
/// 上一下不是 Q；到了 S、R 又好着时不放 Q（R 放完评价清零，Q 留着重新攒）。
pub fn samira_plan(me: (f64, f64), hp: f64, ready: [bool; 3], last_q: bool, allies: &[Unit], enemies: &[Unit],
                   grade: usize, blockers: &[(f64, f64)]) -> Vec<(char, usize)> {
    let mut plan = Vec::new();
    if ready[2] {
        if let Some(t) = nearest_in(me, sk(SAMIRA_RANGE), enemies) {
            plan.push(('R', t));
        }
    }
    if ready[1] && hp >= SAMIRA_E_HP {
        let prey = enemies
            .iter()
            .filter(|t| dist(me, t.at) <= sk(SAMIRA_E_RANGE))
            .filter(|t| enemies.iter().filter(|u| dist(t.at, u.at) <= sk(SAMIRA_E_RANGE)).count() <= SAMIRA_E_CROWD)
            .filter(|t| {
                grade >= SAMIRA_E_GRADE || t.hp <= SAMIRA_E_PREY || allies.iter().any(|a| dist(a.at, t.at) <= SAMIRA_E_TEAM)
            })
            .min_by(|a, b| a.hp.total_cmp(&b.hp));
        if let Some(t) = prey {
            plan.push(('E', t.id));
        }
    }
    let at_s = grade >= SAMIRA_GRADES.len() && ready[2];
    if ready[0] && !last_q && !at_s {
        let target = enemies
            .iter()
            .filter(|u| dist(me, u.at) <= sk(SAMIRA_Q_RANGE) && samira_q_reaches(me, u.at, blockers))
            .min_by(|a, b| dist(me, a.at).total_cmp(&dist(me, b.at)));
        if let Some(t) = target {
            plan.push(('Q', t.id));
        }
    }
    plan
}

/// 莎弥拉身边（`reach` 内）活着、选得中的敌方小兵、野怪（不是英雄、不是塔）：Q 会被它们挡住或拿去扫。整表看一遍，只在她 Q 好着、
/// 身边有敌方英雄时才找（`look` 平时只看英雄）。
fn samira_blockers(sim: &StableSim<'_>, team: usize, me: (f64, f64), reach: f64) -> Vec<(f64, f64)> {
    (0..sim.entity_count())
        .filter_map(|i| sim.entity_at(i))
        .filter(|e| e.team() != team && e.is_alive() && e.is_targetable() && !e.is_champion() && !e.is_tower())
        .map(|e| at(&e))
        .filter(|&p| dist(me, p) <= reach)
        .collect()
}

/// 克格莫：`KOG_RANGE` 内的敌方英雄，生命比例从低到高（前 `KOG_ASK` 个；引擎再看谁最近被我方打过）。
pub fn kog_targets(me: (f64, f64), enemies: &[Unit]) -> Vec<usize> {
    let mut v: Vec<&Unit> = enemies.iter().filter(|u| dist(me, u.at) <= sk(KOG_RANGE)).collect();
    v.sort_by(|a, b| a.hp.total_cmp(&b.hp));
    v.into_iter().take(KOG_ASK).map(|u| u.id).collect()
}

/// 克格莫：引擎接受的目标（生命比例从低到高：`(生命比例, 被控住没有)`）里打哪一个、为什么。一轮开着就接着打；
/// 没开着要有配额（`volleys` >= 1），而且是好时机：被控住的、残血的、两个以上能打的、或者配额攒满了。
pub fn kog_pick(open: bool, volleys: f64, valid: &[(f64, bool)]) -> Option<(usize, &'static str)> {
    if valid.is_empty() {
        return None;
    }
    if open {
        return Some((0, "volley open"));
    }
    if volleys < 1.0 {
        return None;
    }
    if let Some(i) = valid.iter().position(|v| v.1) {
        return Some((i, "in crowd control"));
    }
    if valid[0].0 <= KOG_GOOD_HP {
        return Some((0, "low health"));
    }
    if valid.len() >= 2 {
        return Some((0, "two or more in reach"));
    }
    (volleys >= KOG_VOLLEYS_MAX).then_some((0, "volleys saved up"))
}

/// 被停住的英雄打谁（不打就 `None`）：她生命不低于 `HOLD_MIN_HP`；目标是正在盯的那个（还在 `keep` 内）或 `reach` 内最近的
/// 敌方英雄（`hold_reach`）；目标离敌方塔超过 `TOWER_REACH`；目标身边 `CROWD_R` 内的敌方英雄不多于她身边的我方英雄（含她）。
pub fn hold_target(
    me: (f64, f64),
    hp: f64,
    allies: &[Unit],
    enemies: &[Unit],
    towers: &[(f64, f64)],
    (reach, keep): (f64, f64),
    engaged: Option<usize>,
) -> Option<usize> {
    if hp < HOLD_MIN_HP {
        return None;
    }
    let kept = engaged.filter(|t| enemies.iter().any(|u| u.id == *t && dist(me, u.at) <= keep));
    let t = kept.or_else(|| nearest_in(me, reach, enemies))?;
    let p = enemies.iter().find(|u| u.id == t)?.at;
    if towers.iter().any(|&w| dist(w, p) <= TOWER_REACH) {
        return None;
    }
    let theirs = enemies.iter().filter(|u| dist(p, u.at) <= sk(CROWD_R)).count();
    let ours = 1 + allies.iter().filter(|u| dist(me, u.at) <= sk(CROWD_R)).count();
    (theirs <= ours).then_some(t)
}

/// 0.5.2（用户 2026-10-23：「大嘴好像没法平a英雄只能a小怪和塔」）：射程 buff 拉长了普攻距离（league_kogmaw 的 W、league_kayle
/// 的升阶）时，游戏的 AI 照旧打小兵、塔，拉长的射程里站着的敌方英雄它不打。AI 正打着的不是英雄、这一下又不是补刀
/// （`last_hit`），拉长的射程里又有 `hold_target` 肯打的英雄，就改打他。
pub fn stretched_retarget(stretched: bool, on_champion: bool, last_hit: bool) -> bool {
    stretched && !on_champion && !last_hit
}

/// 射程被拉长时打英雄的血量门槛（0.5.7）。
pub const POKE_MIN_HP: f64 = 0.3;

/// 0.5.7（用户 2026-11-01：「大嘴W只打小兵塔这问题不解决吗」）：射程 buff 拉长了普攻时，他站在原地就打得到拉长射程里的英雄，
/// 不往前走一步，所以 `hold_target` 的塔下、以少打多两条不用看（对线时敌方英雄几乎总在自家塔的 75000 内，0.5.2 的改打很少成）：
/// 生命不低于 `POKE_MIN_HP`，打正在盯的那个（还在 `keep` 内）或 `reach` 内最近的敌方英雄。
pub fn poke_target(me: (f64, f64), hp: f64, enemies: &[Unit], (reach, keep): (f64, f64), engaged: Option<usize>) -> Option<usize> {
    if hp < POKE_MIN_HP {
        return None;
    }
    let kept = engaged.filter(|t| enemies.iter().any(|u| u.id == *t && dist(me, u.at) <= keep));
    kept.or_else(|| nearest_in(me, reach, enemies))
}

/// 0.6.0（玩家反馈「伊芙琳、克格莫、德莱文：他们拒绝攻击敌方英雄」）：射程被拉长的人被停住时多看这么远。AI 把他们停在拉长的
/// 射程外一点：只读观察包里伊芙琳带着魅影的射程（24000 + 20000）站着、普攻好着，最近的敌方英雄在 48–50k，AI 不下命令或下令
/// 「走到自己脚下」；克格莫开着 W（55000 + 18000）也停在 73000 外。普攻命令下给这么远的人，AI 自己走过去打（近战一样：
/// 射程 25000、看 `HOLD_REACH` 35000）。
/// 0.6.2（2026-11-07，工坊「KogMaw auto attacking very rarely」）：病根就是射程 buff——游戏的 AI 按拉长的射程站位、却只在
/// 普攻动作自己的射程内出手，这里的命令只能在他被停住 8–15 tick 后补救。日志里大嘴被停住时离英雄中位数 77000、最常见正好
/// 78000（55000 + 18000 + 两人的体积），82 次里 60 次在射程外；没有射程 buff 的射手一次也没有（金克丝 0/210、薇恩 0/104、
/// 希维尔 0/93）。主包把 W 的射程并进了他的普攻（65000，W 不再加射程），大嘴不再归这里管；图奇 R、崔丝塔娜、凯尔等还在。
/// 0.6.3（同日）：主包 0.319.0 改用官方的办法——buff 不再带 `range`，射程由主包 league.dll 的原生效果 `league:range` 的
/// `range_adjust` 加（「每一处射程判断都读它，AI 的也是」），大嘴的 W 又是 55000 + 18000；主包英雄身上不再有射程 buff，
/// 这里拉长射程的几条（`STRETCH_LOOK`、`hold_reach_with`、`stretched_retarget`）只对别的 mod 的英雄还有用。
pub const STRETCH_LOOK: f64 = 10_000.0;

/// 0.6.0（同上，德莱文；用户：「卡莎好像也不会A英雄？」）：远程（没有射程 buff）被停住时按 `poke_target` 打普攻距离内的英雄——站着就打得到，不往前走一步，所以不看
/// 目标在不在敌方塔下、是不是以少打多（`hold_target` 这两条在对线时几乎总是不成立：敌方英雄站在自家塔的 75000 内）；只要他自己
/// 不站在敌方塔下（离敌方塔 `TOWER_REACH` 以外）。
pub fn ranged_poke(
    me: (f64, f64),
    hp: f64,
    enemies: &[Unit],
    towers: &[(f64, f64)],
    reach: (f64, f64),
    engaged: Option<usize>,
) -> Option<usize> {
    if towers.iter().any(|&w| dist(w, me) <= TOWER_REACH) {
        return None;
    }
    poke_target(me, hp, enemies, reach, engaged)
}

/// 0.6.5（用户 2026-11-11：「卡莎是真有点问题」「也不平A」）：**被 AI 冷落的射手**。只读观察包（league_ai_watch）四轮的数字：
/// 游戏 0.7.2 的 AI 几乎从不给卡莎下「普攻英雄」的命令——屏幕上那局 23 分钟她打英雄 18 次，对面的韦鲁斯 105 次，两人射程内
/// 有敌方英雄的时间一样长（约 62 秒）；敌方英雄进了她的射程、普攻也好了，AI 75% 让她往后走，其余时间打小兵。德莱文、莎弥拉、
/// 格雷福斯、奎因、阿克尚也是这样（每分钟 0.1–1.7 次，别的射手 3–8 次）。数据里找不出原因：普攻改成一颗弹（league_marks
/// 0.1.5）、E 的范围收到射程内（0.1.6）都没变；逆向 AI 的伤害估算（每种效果的 expected_damage）、对线单挑的击杀时间比较、动作的
/// 标志位，对她算出来的和正常射手没有区别。上面 `ranged_poke` 只在她被停住 8–15 tick 后补一下，而 AI 让她「往后走」不算停住，
/// 所以几乎轮不到。
///
/// 现在：射手（数据里 `category` 是 `Range`、普攻是远程，[`MARKSMEN`]）普攻好了、自己的普攻距离内站着敌方英雄、AI 这一 tick 又
/// 不是在打英雄，这样的 tick 一个一个记（[`neglect_ticks`]）；AI 自己下一次「普攻英雄」的命令抵掉 [`NEGLECT_PAID`] 个（不清零：
/// AI 一局也给卡莎下十几次，清零的话补刀大半时间都被压着）。攒到 [`NEGLECT_T`] 就算被冷落：只要普攻好了、射程内有敌方英雄，
/// 立刻打最近的那个（[`neglect_poke`]）——不往前走一步（只打已经在射程里的），打完 AI 的走位照旧，就是走 A。
/// 用 2026-11-11 21:30 的观察日志按 30 秒一步算过（scratchpad kai_neglect_sim）：卡莎 59 局全部进入冷落、中位数 3.5 分钟起、
/// 之后约三分之二的存活时间都在；AI 正常让打英雄的射手一次命令抵 60、两次命令之间只攒十几二十个，大部分时间是 0——韦鲁斯
/// 约 10%、霞约 18% 的存活时间会进（AI 自己好几秒不出手的那几段），进了也只是把射程内站着不打的那几下补上。
pub const NEGLECT_T: usize = 180;
/// AI 自己下一次「普攻英雄」的命令抵掉这么多个被冷落的 tick。
pub const NEGLECT_PAID: usize = 60;
/// 计数的上限：AI 开始正常让她打英雄以后，几次命令就退出冷落。
pub const NEGLECT_CAP: usize = 2 * NEGLECT_T;
/// AI 下了补刀的命令以后这么多 tick 内不抢它的普攻（普攻前摇最长的十几 tick）。
pub const LAST_HIT_TICKS: usize = 15;
/// 被冷落的射手出手时，她身边 `CROWD_R` 内的敌方英雄最多比我方英雄（含她）多这么多个：一打二照打，一打三不打。
pub const NEGLECT_OUTNUMBERED: usize = 1;
/// 数据里 `category` 是 `Range`、普攻距离超过 `MELEE_RANGE` 的英雄（单元测试 `marksmen_match_the_data` 对照
/// league/champion；尼菈是 `Range` 但近战，不在里面）。
pub const MARKSMEN: [&str; 28] = [
    "league_akshan", "league_aphelios", "league_ashe", "league_caitlyn", "league_corki", "league_draven", "league_ezreal",
    "league_graves", "league_jhin", "league_jinx", "league_kaisa", "league_kalista", "league_kindred", "league_kogmaw",
    "league_lucian", "league_missfortune", "league_quinn", "league_samira", "league_senna", "league_sivir", "league_smolder",
    "league_tristana", "league_twitch", "league_varus", "league_vayne", "league_xayah", "league_yunara", "league_zeri",
];

pub fn is_marksman(name: &str) -> bool {
    MARKSMEN.contains(&name)
}

/// 被冷落的计数走一 tick：普攻好了（调用的地方已经看过）、`in_range` 自己的普攻距离内有敌方英雄、AI 这一 tick 的命令不是
/// 普攻英雄就加一（到 `NEGLECT_CAP` 为止）；AI 自己下了普攻英雄就减 `NEGLECT_PAID`；别的不动。
pub fn neglect_ticks(open: usize, in_range: bool, ai_on_champion: bool) -> usize {
    if ai_on_champion {
        open.saturating_sub(NEGLECT_PAID)
    } else if in_range {
        (open + 1).min(NEGLECT_CAP)
    } else {
        open
    }
}

/// 被冷落的射手打谁（不打就 `None`）：自己不在敌方塔下、生命不低于 `POKE_MIN_HP`（[`ranged_poke`]），打自己普攻距离 `range` 内
/// 最近的敌方英雄——不追出射程；她身边 `CROWD_R` 内的敌方英雄比我方英雄（含她）多出不超过 `NEGLECT_OUTNUMBERED` 个。
pub fn neglect_poke(me: (f64, f64), hp: f64, allies: &[Unit], enemies: &[Unit], towers: &[(f64, f64)], range: f64) -> Option<usize> {
    let theirs = enemies.iter().filter(|u| dist(me, u.at) <= sk(CROWD_R)).count();
    let ours = 1 + allies.iter().filter(|u| dist(me, u.at) <= sk(CROWD_R)).count();
    if theirs > ours + NEGLECT_OUTNUMBERED {
        return None;
    }
    ranged_poke(me, hp, enemies, towers, (range, range), None)
}

/// AI 还在不在回城（0.5.0，游戏 0.6.5 改进了「什么时候回城买装备」：回城是它的决定，钩子不再打断）：回城命令开始，别的
/// 命令结束；引擎只在它判断的那些 tick 下命令（回城时隔一阵再发一次回城），其余 tick 没有命令，照旧。0.4.x 只看这一 tick
/// 是不是回城命令，回城引导中没命令的 tick 被当成「原地站着」，站够 `HOLD_STILL` tick 就让他普攻。
pub fn still_recalling(was: bool, base: Option<InputV1>) -> bool {
    match base {
        Some(b) => b.kind == InputKindV1::Return.code(),
        None => was,
    }
}

/// 这一步走路是不是在撤：目的地离目标比他现在离目标远 `HOLD_AWAY` 以上。跟着走、斜着走、往前走都不算。
pub fn walking_away(me: (f64, f64), to: (f64, f64), target: (f64, f64)) -> bool {
    dist(to, target) > dist(me, target) + HOLD_AWAY
}

/// 他眼前的局面：他的位置、编号、生命比例，我方英雄（不含他），看得见、选得中的敌方英雄，敌方塔，被控住的敌方英雄。
pub struct Scene<'a> {
    pub me: (f64, f64),
    pub id: usize,
    pub hp: f64,
    pub allies: &'a [Unit],
    pub enemies: &'a [Unit],
    pub towers: &'a [(f64, f64)],
    pub held: &'a [usize],
}

impl Scene<'_> {
    fn foes_within(&self, p: (f64, f64), r: f64) -> usize {
        self.enemies.iter().filter(|u| dist(p, u.at) <= r).count()
    }

    fn under_tower(&self, p: (f64, f64)) -> bool {
        self.towers.iter().any(|&w| dist(w, p) <= TOWER_REACH)
    }

    /// 打 `p` 那里是以少打多：那里 `CROWD_R` 内的敌方英雄多于他身边 `CROWD_R` 内的我方英雄（含他）。
    fn outnumbered_at(&self, p: (f64, f64)) -> bool {
        self.foes_within(p, sk(CROWD_R)) > 1 + self.allies.iter().filter(|u| dist(self.me, u.at) <= sk(CROWD_R)).count()
    }

    /// 在打架：他，或他 `reach` 内的队友，`FIGHT_CONTACT` 内有敌方英雄。
    fn in_contact(&self, reach: f64) -> bool {
        self.foes_within(self.me, FIGHT_CONTACT) > 0
            || self.allies.iter().any(|a| dist(self.me, a.at) <= reach && self.foes_within(a.at, FIGHT_CONTACT) > 0)
    }

    /// `range` 内的敌方英雄，由近到远。
    fn by_distance(&self, range: f64) -> Vec<usize> {
        let mut v: Vec<&Unit> = self.enemies.iter().filter(|u| dist(self.me, u.at) <= range).collect();
        v.sort_by(|a, b| dist(self.me, a.at).total_cmp(&dist(self.me, b.at)));
        v.into_iter().map(|u| u.id).collect()
    }
}

/// 生命比例从低到高（一样的离他近的在前）。
fn lowest_first(s: &Scene, mut v: Vec<&Unit>) -> Vec<usize> {
    v.sort_by(|a, b| a.hp.total_cmp(&b.hp).then(dist(s.me, a.at).total_cmp(&dist(s.me, b.at))));
    v.into_iter().map(|u| u.id).collect()
}

/// 冲上去的技能打谁（劫 W、格温 E、佛耶戈 E、卡特琳娜 W），先后顺序：他生命不低于 `ENGAGE_HP`；`range` 内、不在敌方塔下
/// （生命 `DIVE_HP` 以下的除外）、身边不以少打多的敌方英雄，生命比例最低的在前。
pub fn engage_targets(s: &Scene, range: f64) -> Vec<usize> {
    if s.hp < ENGAGE_HP {
        return Vec::new();
    }
    let v = s
        .enemies
        .iter()
        .filter(|u| dist(s.me, u.at) <= range && (u.hp <= DIVE_HP || !s.under_tower(u.at)) && !s.outnumbered_at(u.at))
        .collect();
    lowest_first(s, v)
}

/// 永恩 R 封尘绝念斩打谁：冲上去的规则（他生命不低于 `ENGAGE_HP`；`YONE_R_RANGE` 内、不在敌方塔下（`DIVE_HP` 以下除外）、
/// 那里不以少打多），而且值得一刀：目标身边 `YONE_R_LINE` 内有两个以上敌方英雄（一刀斩一串）、目标生命不到 `YONE_R_LOW`，或我方
/// 有人 `FIGHT_CONTACT` 内贴着他（接团）。一串的在前，再按生命比例从低到高。
pub fn yone_r(s: &Scene) -> Vec<usize> {
    let ok = engage_targets(s, sk(YONE_R_RANGE));
    let mut v: Vec<&Unit> = s
        .enemies
        .iter()
        .filter(|u| ok.contains(&u.id))
        .filter(|u| {
            s.foes_within(u.at, sk(YONE_R_LINE)) >= 2
                || u.hp < YONE_R_LOW
                || s.allies.iter().any(|a| dist(a.at, u.at) <= FIGHT_CONTACT)
        })
        .collect();
    v.sort_by(|a, b| s.foes_within(b.at, sk(YONE_R_LINE)).cmp(&s.foes_within(a.at, sk(YONE_R_LINE))).then(a.hp.total_cmp(&b.hp)));
    v.into_iter().map(|u| u.id).collect()
}

/// 卡特琳娜 R：她生命不低于 `KAT_R_HP`、站的地方不在敌方塔下（目标残血除外）；`KAT_R_REACH` 内的敌方英雄，
/// `KAT_R_RING` 内有两个以上，或目标生命不到 `KAT_R_LOW`。由近到远（格子射程 30000）。
pub fn katarina_r(s: &Scene) -> Vec<usize> {
    if s.hp < KAT_R_HP {
        return Vec::new();
    }
    let crowd = s.foes_within(s.me, sk(KAT_R_RING)) >= 2;
    let tower = s.under_tower(s.me);
    s.by_distance(sk(KAT_R_REACH))
        .into_iter()
        .filter(|t| s.enemies.iter().any(|u| u.id == *t && (crowd || u.hp <= KAT_R_LOW) && (!tower || u.hp <= DIVE_HP)))
        .collect()
}

/// 费德提克 R 朝哪里放：`FIDDLE_R_RANGE` 内的敌方英雄脚下，`FIDDLE_STORM` 内敌方英雄最多的一处（一样多挑生命低的）；
/// 只有一个的话他生命要不到 `FIDDLE_LOW`。他生命不低于 `ENGAGE_HP`；那里不在敌方塔下；那里 `CROWD_R` 内的敌方英雄最多比
/// 那里的我方英雄（加上传过去的他）多一个。-> `(他, 那一点, 那里的敌方英雄数)`
pub fn fiddle_r(s: &Scene) -> Option<(usize, (f64, f64), usize)> {
    if s.hp < ENGAGE_HP {
        return None;
    }
    let mut best: Option<(&Unit, usize)> = None;
    for u in s.enemies.iter().filter(|u| dist(s.me, u.at) <= sk(FIDDLE_R_RANGE)) {
        let n = s.foes_within(u.at, sk(FIDDLE_STORM));
        if (n < 2 && u.hp > FIDDLE_LOW) || s.under_tower(u.at) {
            continue;
        }
        let ours = 1 + s.allies.iter().filter(|a| dist(u.at, a.at) <= sk(CROWD_R)).count();
        if s.foes_within(u.at, sk(CROWD_R)) > ours + 1 {
            continue;
        }
        if best.is_none_or(|(b, bn)| n > bn || (n == bn && u.hp < b.hp)) {
            best = Some((u, n));
        }
    }
    best.map(|(u, n)| (u.id, u.at, n))
}

/// 远处引导的大招（泽拉斯 R、烬 R）打谁：他身边 `CHANNEL_SAFE` 内没有敌方英雄、生命不低于 `CHANNEL_HP`；`reach` 内
/// 生命不到 `CHANNEL_LOW` 的，或我方有人 `FIGHT_CONTACT` 内贴着的敌方英雄，生命比例最低的在前。
pub fn channel_targets(s: &Scene, reach: f64) -> Vec<usize> {
    if s.hp < CHANNEL_HP || s.foes_within(s.me, sk(CHANNEL_SAFE)) > 0 {
        return Vec::new();
    }
    let v = s
        .enemies
        .iter()
        .filter(|u| {
            dist(s.me, u.at) <= reach
                && (u.hp <= CHANNEL_LOW || s.allies.iter().any(|a| dist(a.at, u.at) <= FIGHT_CONTACT))
        })
        .collect();
    lowest_first(s, v)
}

/// 辛德拉 R 打谁：射程内的敌方英雄，生命不到 `SYNDRA_LOW` 的、被控住的，或射程内有两个以上时任何一个；生命比例最低的在前。
pub fn syndra_r(s: &Scene) -> Vec<usize> {
    let all: Vec<&Unit> = s.enemies.iter().filter(|u| dist(s.me, u.at) <= sk(SYNDRA_R_RANGE)).collect();
    let crowd = all.len() >= 2;
    let v = all.into_iter().filter(|u| crowd || u.hp <= SYNDRA_LOW || s.held.contains(&u.id)).collect();
    lowest_first(s, v)
}

/// 迦娜 R 对谁放（`AllyChampion`，治疗的是她身边一圈，对谁都一样）：她或 `JANNA_R_RANGE` 内的队友生命不到 `JANNA_SAVE`
/// 而 `JANNA_THREAT` 内有敌方英雄，或两人以上生命不到 `JANNA_TEAM` 而她身边 `JANNA_THREAT` 内有敌方英雄。生命最低的在前（含她）。
pub fn janna_r(s: &Scene) -> Vec<usize> {
    let mut team = vec![(s.id, s.me, s.hp)];
    team.extend(s.allies.iter().filter(|u| dist(s.me, u.at) <= sk(JANNA_R_RANGE)).map(|u| (u.id, u.at, u.hp)));
    let threatened = |p: (f64, f64)| s.foes_within(p, sk(JANNA_THREAT)) > 0;
    let save = team.iter().any(|&(_, p, hp)| hp < JANNA_SAVE && threatened(p));
    let hurt = team.iter().filter(|t| t.2 < JANNA_TEAM).count();
    if !(save || (hurt >= 2 && threatened(s.me))) {
        return Vec::new();
    }
    team.sort_by(|a, b| a.2.total_cmp(&b.2));
    team.into_iter().map(|t| t.0).collect()
}

/// 娑娜 W：她或 `SONA_HEAL_R` 内的队友生命不到 `SONA_HURT`，射程内的敌方英雄由近到远（格子要一个敌方英雄）。
pub fn sona_w(s: &Scene) -> Vec<usize> {
    let hurt = s.hp < SONA_HURT || s.allies.iter().any(|a| dist(s.me, a.at) <= sk(SONA_HEAL_R) && a.hp < SONA_HURT);
    if hurt {
        s.by_distance(sk(SONA_W_RANGE))
    } else {
        Vec::new()
    }
}

/// 基兰 E：在打架（`Scene::in_contact`）时射程内由近到远；不打架时追射程内生命不到 `CHASE_LOW` 的（最低的在前）。
pub fn zilean_e(s: &Scene) -> Vec<usize> {
    if s.in_contact(sk(ZILEAN_E_RANGE)) {
        return s.by_distance(sk(ZILEAN_E_RANGE));
    }
    let v = s.enemies.iter().filter(|u| dist(s.me, u.at) <= sk(ZILEAN_E_RANGE) && u.hp < CHASE_LOW).collect();
    lowest_first(s, v)
}

/// 希维尔 E：`SIVIR_WATCH` 内有刚放了技能的敌方英雄（`fresh`），或她生命不到 `SIVIR_LOW` 而 `SIVIR_CLOSE` 内有敌方英雄。
/// 射程内的敌方英雄，刚放技能的在前、再由近到远。
pub fn sivir_e(s: &Scene, fresh: &[usize]) -> Vec<usize> {
    let spell = s.enemies.iter().any(|u| fresh.contains(&u.id) && dist(s.me, u.at) <= sk(SIVIR_WATCH));
    let desperate = s.hp < SIVIR_LOW && s.foes_within(s.me, sk(SIVIR_CLOSE)) > 0;
    if !spell && !desperate {
        return Vec::new();
    }
    let mut v = s.by_distance(sk(SIVIR_E_RANGE));
    v.sort_by_key(|t| !fresh.contains(t));
    v
}

/// 弗拉基米尔 R 打谁：射程内生命不到 `VLAD_R_LOW` 的，或身边 `VLAD_R_CLOUD` 内有两个以上敌方英雄（含他）的，生命比例最低的在前。
pub fn vladimir_r(s: &Scene) -> Vec<usize> {
    let v = s
        .enemies
        .iter()
        .filter(|u| dist(s.me, u.at) <= sk(VLAD_R_RANGE) && (u.hp < VLAD_R_LOW || s.foes_within(u.at, sk(VLAD_R_CLOUD)) >= 2))
        .collect();
    lowest_first(s, v)
}

/// 瑞兹 R 逃命的理由（日志里也是这几个字）。
const RYZE_ESCAPE: &str = "low on health";

/// 瑞兹 R（备好式）：逃命——生命不到 `RYZE_FLEE` 而 `RYZE_THREAT` 内有敌方英雄（最近的那个）；去打架——崔斯特的规则。
pub fn ryze_r(s: &Scene) -> Option<(usize, &'static str)> {
    if s.hp < RYZE_FLEE {
        return s.by_distance(sk(RYZE_THREAT)).first().map(|&t| (t, RYZE_ESCAPE));
    }
    tf_fight(s.me, s.hp, s.allies, s.enemies).map(|(e, _)| (e, "an ally fights far away"))
}

/// 打的是谁：一个单位，或地上一点（`Position` 施放）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    Unit(usize),
    Spot((f64, f64)),
}

/// 一次要按的：日志里的键名、哪个格子、对着谁、为什么；`dive` = 进攻的：冲上去的、站着引导的、打人的大招（AI 正往远处撤
/// 时不按；0.5.0 起不只是冲上去的——游戏 0.6.5 的 AI 自己决定撤退、散开，护盾、治疗、逃命这些照按）。
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub key: &'static str,
    pub slot: SkillSlotV1,
    pub aim: Aim,
    pub why: String,
    pub dive: bool,
}

/// 他身上的几个主包标记：卡莉丝塔能撕裂（`KALISTA_E_OK` 在、`KALISTA_E_CD` 不在）；刚放了技能的敌方英雄（希维尔）。
/// （劫的 W 0.6.0 起归 league_zed_mark 的连招钩子，`zed_q_ready` 去掉了。）
#[derive(Clone, Debug, Default)]
pub struct Marks {
    pub kalista_rend: bool,
    pub fresh: Vec<usize>,
}

/// 这一 tick 替这位英雄按什么，先后顺序（引擎接哪个就是哪个）。`ready` 按 `SkillSlotV1` 的编号（普攻、技能1、技能2、大招）。
/// 只管 `slots_of` 新加的这些英雄；莎弥拉、崔斯特、克格莫、卡密尔照旧在 `think` 里。
pub fn plan(name: &str, s: &Scene, ready: [bool; 4], m: &Marks) -> Vec<Plan> {
    let (w, r) = (ready[2], ready[3]);
    let mut out = Vec::new();
    let mut push = |key: &'static str, slot: SkillSlotV1, ids: Vec<usize>, why: &str, dive: bool| {
        out.extend(ids.into_iter().map(|t| Plan { key, slot, aim: Aim::Unit(t), why: why.to_string(), dive }));
    };
    use SkillSlotV1::{Skill2, Ult};
    match name {
        GWEN if w => push("E", Skill2, engage_targets(s, sk(GWEN_E_RANGE)), "dash in", true),
        VIEGO if w => push("E", Skill2, engage_targets(s, sk(VIEGO_E_RANGE)), "mist and dash in", true),
        KATARINA => {
            if r {
                push("R", Ult, katarina_r(s), "lotus", true);
            }
            if w {
                push("W", Skill2, engage_targets(s, sk(KATARINA_W_RANGE)), "shunpo in", true);
            }
        }
        ORIANNA => {
            if r {
                push("R", Ult, s.by_distance(sk(ORI_R_NEAR)), "arm the shockwave", true);
            }
            if w && s.in_contact(sk(ORI_E_RANGE)) {
                push("E", Skill2, s.by_distance(sk(ORI_E_RANGE)), "fight on: shield", false);
            }
        }
        SIVIR if w => push("E", Skill2, sivir_e(s, &m.fresh), "spell shield", false),
        SONA if w => push("W", Skill2, sona_w(s), "someone hurt: heal", false),
        ZILEAN if w => push("E", Skill2, zilean_e(s), "slow / haste", false),
        KALISTA if w && m.kalista_rend => push("E", Skill2, s.by_distance(sk(KALISTA_E_RANGE)), "spears enough: rend", false),
        JANNA if r => push("R", Ult, janna_r(s), "monsoon heal", false),
        SYNDRA if r => push("R", Ult, syndra_r(s), "unleashed power", true),
        XERATH if r => push("R", Ult, channel_targets(s, sk(XERATH_R_REACH)), "rite from afar", true),
        JHIN if r => push("R", Ult, channel_targets(s, sk(JHIN_R_REACH)), "curtain call from afar", true),
        KAYLE if r => push("R", Ult, s.by_distance(sk(KAYLE_R_NEAR)), "arm", false),
        KARMA if r => push("R", Ult, s.by_distance(sk(KARMA_R_NEAR)), "mantra", false),
        EVELYNN if r => push("R", Ult, s.by_distance(sk(EVELYNN_R_NEAR)), "arm", true),
        APHELIOS if r => push("R", Ult, s.by_distance(sk(APHELIOS_R_NEAR)), "arm", true),
        SWAIN if r => push("R", Ult, s.by_distance(sk(SWAIN_R_NEAR)), "arm the demon", true),
        RENATA if r => push("R", Ult, s.by_distance(sk(RENATA_R_NEAR)), "arm the takeover", false),
        WUKONG if r => push("R", Ult, s.by_distance(sk(WUKONG_R_NEAR)), "arm the cyclone", true),
        YONE if r => push("R", Ult, yone_r(s), "fate sealed", true),
        VLADIMIR if r => push("R", Ult, vladimir_r(s), "hemoplague", true),
        RYZE if r => {
            if let Some((t, why)) = ryze_r(s) {
                // the escape is not an attack
                push("R", Ult, vec![t], why, why != RYZE_ESCAPE);
            }
        }
        FIDDLESTICKS if r => {
            if let Some((t, at, n)) = fiddle_r(s) {
                let why = format!("crowstorm on {n}");
                out.push(Plan { key: "R", slot: Ult, aim: Aim::Spot(at), why: why.clone(), dive: true });
                out.push(Plan { key: "R", slot: Ult, aim: Aim::Unit(t), why, dive: true });
            }
        }
        _ => {}
    }
    out
}

/// 备好式的大招（主包待命一段时间等时机，没用上退还冷却）：按下以后看它退没退。只管 `R ARMED` 的日志（`armed_at` 只有日志读）。
/// 0.6.1：芮尔、璐璐、泰达米尔（11-05 修好了退还的那几位，本包不替他们按 R，他们的 R 格只为这几行看着：`watched_slots`）。
pub fn is_armed_ult(name: &str) -> bool {
    matches!(name, ORIANNA | SYNDRA | KAYLE | KARMA | EVELYNN | RYZE | APHELIOS | SWAIN | RENATA | WUKONG | RELL | LULU | TRYNDAMERE)
}

/// 放不出技能的控制。
const NO_CAST: [CcKindV1; 7] =
    [CcKindV1::Airborne, CcKindV1::Stun, CcKindV1::Bind, CcKindV1::Taunt, CcKindV1::Fear, CcKindV1::Charm, CcKindV1::BlockSkill];

fn controlled(e: &StableEntity<'_, '_>) -> bool {
    (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| NO_CAST.iter().any(|k| k.code() == c.kind)))
}

/// 正在放技能（施法动作还在播，游戏 0.6.4 记成 `Animation`）或被强制位移（`ForceMove`：冲刺、德莱文跑去接斧头）：
/// 不替 AI 按，也不算被停住——引导中的大招（卡特琳娜 R、烬 R）人站着不动、普攻又是好的，这时按普攻会打断它。
const BUSY: [CcKindV1; 2] = [CcKindV1::Animation, CcKindV1::ForceMove];

fn busy(e: &StableEntity<'_, '_>) -> bool {
    (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| BUSY.iter().any(|k| k.code() == c.kind)))
}

/// 身上的 buff 看一遍：骑没骑在队友身上（`YUUMI_RIDE`），buff 一共加了多少普攻距离（the attack range her buffs add）。
/// decide 原来为这两样每次 think 扫四遍（骑乘一遍、加的距离三遍；2026-11-22 过日采样里占本包的一半）。
/// 提速第 7 轮（2026-12-11）：buff 就在游戏写出来的地方看，不再每个搬出来一份（一个 280 字节；那次过日采样里本包每次
/// think 的这一遍，搬动占了四成）。
fn ride_and_range(e: &StableEntity<'_, '_>) -> (bool, f64) {
    let mut seen = ride_and_range_none();
    e.each_buff(|b| seen = ride_and_range_with(seen, b));
    seen
}

/// 一个 buff 都还没看：距离的起点和标准库的 `sum()` 一样（结果和原来 `.map(..).sum()` 逐位相同）。
fn ride_and_range_none() -> (bool, f64) {
    (false, std::iter::empty::<f64>().sum::<f64>())
}

/// 多看一个 buff：距离按 buff 的顺序加。
fn ride_and_range_with((riding, range): (bool, f64), b: &BuffV1) -> (bool, f64) {
    (riding | (name_of(b) == YUUMI_RIDE.as_bytes()), range + b.range as f64)
}

/// [`ride_and_range`] 的计算，给一串 buff 用。
// 合集里只有测试用它（decide 用 ride_and_range）
#[cfg_attr(league_bundle, allow(dead_code))]
pub fn ride_and_range_of(buffs: impl Iterator<Item = BuffV1>) -> (bool, f64) {
    buffs.fold(ride_and_range_none(), |seen, b| ride_and_range_with(seen, &b))
}

/// buff 的名字（字节）：比的都是 ASCII 常量，不用每个 buff 都做一遍 UTF-8 检查（2026-11-22 过日采样）。
fn name_of(b: &BuffV1) -> &[u8] {
    &b.name_buf[..b.name_len.min(BUFF_NAME_CAP)]
}

fn has_buff(e: &StableEntity<'_, '_>, name: &str) -> bool {
    e.any_buff(|b| name_of(&b) == name.as_bytes())
}

/// The biggest `ult_cooldown_mult` on him (the data's refund buff carries 300 or more: `REFUND_MULT`).
fn ult_cut_mult(e: &StableEntity<'_, '_>) -> i32 {
    let mut most: Option<i32> = None;
    e.each_buff(|b| most = most.max(Some(b.ult_cooldown_mult)));
    most.unwrap_or(0)
}

/// 莎弥拉现在的评价（1..6 = E..S，0 = 没有）。
fn samira_grade(e: &StableEntity<'_, '_>) -> usize {
    let mut best: Option<usize> = None;
    e.each_buff(|b| best = best.max(grade_of(b)));
    best.map_or(0, |i| i + 1)
}

/// 这个 buff 是第几档评价（0..6 = E..S；不是评价就没有）。
fn grade_of(b: &BuffV1) -> Option<usize> {
    SAMIRA_GRADES.iter().position(|g| name_of(b) == g.as_bytes())
}

/// 这些 buff 里最高的评价（1..6 = E..S，0 = 没有）：一遍看完取最大（原来从 S 往下每档各扫一遍身上的 buff）。
// 合集里只有测试用它（decide 用 samira_grade）
#[cfg_attr(league_bundle, allow(dead_code))]
pub fn grade_in(buffs: impl Iterator<Item = BuffV1>) -> usize {
    buffs.filter_map(|b| grade_of(&b)).max().map_or(0, |i| i + 1)
}

fn grade_name(g: usize) -> &'static str {
    ["-", "E", "D", "C", "B", "A", "S"][g.min(6)]
}

fn hp_share((now, max): (usize, usize)) -> f64 {
    if max > 0 {
        now as f64 / max as f64
    } else {
        1.0
    }
}

fn at(e: &StableEntity<'_, '_>) -> (f64, f64) {
    let p = e.pos();
    (p.0 as f64, p.1 as f64)
}

// ===================== AI 钩子 =====================

/// 一个替 AI 按的格子：哪个格子、日志里叫什么。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PressSlot {
    pub slot: SkillSlotV1,
    pub key: &'static str,
}

const P_R: PressSlot = PressSlot { slot: SkillSlotV1::Ult, key: "R" };
const P_E2: PressSlot = PressSlot { slot: SkillSlotV1::Skill2, key: "E" };
const P_W2: PressSlot = PressSlot { slot: SkillSlotV1::Skill2, key: "W" };

/// 每个英雄替 AI 按哪些格子（它们的冷却开始走就记一行 CAST）。
pub fn slots_of(name: &str) -> &'static [PressSlot] {
    match name {
        SAMIRA | TF | KOGMAW | JANNA | SYNDRA | XERATH | KAYLE | JHIN | KARMA | EVELYNN | FIDDLESTICKS | RYZE | APHELIOS
        | VLADIMIR | SWAIN | RENATA | WUKONG | YONE => &[P_R],
        CAMILLE | GWEN | VIEGO | SIVIR | ZILEAN | KALISTA => &[P_E2],
        ORIANNA => &[P_R, P_E2],
        KATARINA => &[P_R, P_W2],
        SONA => &[P_W2],
        _ => &[],
    }
}

/// The slots whose cooldowns are watched for the `CAST` / `R ARMED` lines: the pressed ones (`slots_of`), and the R of an
/// armed ult the hook does not press (0.6.1: Rell, Lulu, Tryndamere - their refunds were never read). Only the log reads
/// them; what is pressed stays `slots_of`'s.
// 合集里只有测试用它（decide 用 watched_iter）
#[cfg_attr(league_bundle, allow(dead_code))]
pub fn watched_slots(name: &str) -> Vec<PressSlot> {
    watched_iter(name).collect()
}

/// [`watched_slots`] 一个个给，不建列表（decide 每次 think 都要过一遍）。
fn watched_iter(name: &str) -> impl Iterator<Item = PressSlot> {
    let slots = slots_of(name);
    let armed = (is_armed_ult(name) && !slots.iter().any(|s| s.slot == SkillSlotV1::Ult)).then_some(P_R);
    slots.iter().copied().chain(armed)
}

/// 格子 -> 引擎的命令种类。
fn input_kind(slot: SkillSlotV1) -> InputKindV1 {
    match slot {
        SkillSlotV1::Attack => InputKindV1::Attack,
        SkillSlotV1::Skill => InputKindV1::Skill,
        SkillSlotV1::Skill2 => InputKindV1::Skill2,
        SkillSlotV1::Ult => InputKindV1::Ult,
    }
}

/// 一个候选命令：命令、日志里的键名、它从哪个被看着的格子出（`SkillSlotV1` 的编号）、为什么。
type Cand = (InputV1, &'static str, Option<usize>, String);

#[derive(Clone, Debug)]
struct Order {
    tick: usize,
    why: String,
}

#[derive(Clone, Default)]
struct UltPress {
    /// 每个格子（`SkillSlotV1` 的编号）最近一次按（`ORDER_FRESH` tick 内冷却开始走就算是它）、上一次看到的剩余冷却、
    /// 备好式大招按下去的那一 tick（`ARM_WATCH` tick 内看退没退冷却）。
    orders: [Option<Order>; 4],
    last_cds: [Option<usize>; 4],
    armed_at: Option<usize>,
    /// 备好式大招观察期间冷却被别的东西缩短的第一下（按下后几 tick、少了多少；0.6.4，只记在 `R ARMED` 那一行）。
    arm_cut: Option<(usize, usize)>,
    /// 上一次 think 时他的实体编号（`last_tick` 是那一 tick）：阵亡期间没有 think，复活是新的实体。日志用（`armed_at`、
    /// `cast_at` 的观察跨过一次阵亡就作废），不影响按什么。
    last_mid: Option<usize>,
    /// 希维尔看的：每个敌方英雄三个技能格上次的剩余冷却、最近一次开始走冷却的 tick。
    foe_cds: HashMap<usize, ([usize; 3], Option<usize>)>,
    /// 莎弥拉 / 崔斯特的 R 按下去的那一 tick（之后 `WATCH_AFTER` tick 内看结果）。
    cast_at: Option<usize>,
    last_pos: Option<(f64, f64)>,
    r_on: bool,
    /// 莎弥拉这一局到过的最高评价、上一次看到的 tick（新的一局 tick 会变小）。
    best_grade: usize,
    last_tick: usize,
    /// 莎弥拉上一 tick 的评价、这一局到 S 的次数（每次到 S 记一行，看评价攒不攒得起来）。
    last_grade: usize,
    s_times: usize,
    /// 上一次下的命令（哪个格子、哪一 tick）：一串连着按的只记一行日志。
    last_order: Option<(&'static str, usize)>,
    /// 克格莫开一轮的配额、上次算到的 tick、上一 tick 一轮开着没有。
    volleys: f64,
    volley_tick: usize,
    vol_prev: bool,
    /// 被停住的近战：原地站了几 tick、正在盯的目标和盯到哪一 tick、上一 tick 普攻好了没有。
    still_ticks: usize,
    engage: Option<(usize, usize)>,
    atk_ready_prev: bool,
    /// 走着不打：普攻好了、敌方英雄在 `HOLD_REACH` 内、AI 只下走路命令（不是撤）连着几 tick。
    walk_ticks: usize,
    /// 0.6.5 被冷落的射手：普攻好了、射程内有敌方英雄、AI 没让她打英雄的 tick 累计（[`neglect_ticks`]）；到 `NEGLECT_T` 记过
    /// 一行日志没有。
    open_ticks: usize,
    neglect_noted: bool,
    /// AI 下了一次补刀（这一下打得死的小兵、野怪）：到这一 tick 为止不抢它的普攻。
    last_hit_until: usize,
    /// 被冷落时补的普攻：上一次按下的 tick、这一局按了几轮、按下后普攻真的出手了几次（日志用）。
    poke_at: Option<usize>,
    pokes: usize,
    poke_hits: usize,
    /// AI 在回城（[`still_recalling`]）。
    recalling: bool,
    /// 这一局敌方的塔（实体编号、位置）：一局找一次，之后每 tick 只看还在不在（塔不会动、不会复活）。
    towers: Option<Vec<(usize, (f64, f64))>>,
    /// 这一局英雄实体在实体表里的位置和编号（按位置排）。表里的先后会变（核对版 2026-10-18：没有英雄复活，两个英雄也换了
    /// 先后），所以每 tick 看一眼这些位置上还是不是它们；有一个不是，或者有玩家的英雄是表里没见过的新实体（复活），才整表
    /// 再看一遍。
    champ_at: Vec<(usize, usize)>,
    /// 核对版：这一 tick 新代码会在看场面之前就返回（是谁）；两种找法这次谁先算。
    #[cfg(ult_press_verify)]
    verify_skip: Option<String>,
    #[cfg(ult_press_verify)]
    verify_flip: bool,
}

/// think() 看的场面：己方英雄、看得见的敌方英雄（希维尔还要他们三个技能格的剩余冷却）、其中被控住的、还在的敌方塔。
#[derive(Debug, Default, PartialEq)]
struct Seen {
    allies: Vec<Unit>,
    enemies: Vec<Unit>,
    held: Vec<usize>,
    towers: Vec<(f64, f64)>,
    foe_cds: Vec<(usize, [usize; 3])>,
}

thread_local! {
    /// 这条线程上一次 think 用完的场面：里面那几块内存下一次接着用（提速第 7 轮，2026-12-11：原来每次 think 新要四五块、
    /// 不够长再换大的、用完还掉，十几条线程一起找系统要内存）。只是内存，里面的东西每次都清掉重填。
    static SPARE: std::cell::RefCell<Seen> = std::cell::RefCell::new(Seen::default());
}

impl Seen {
    /// 一份空的场面，用上这条线程留着的那几块内存。
    fn empty() -> Seen {
        let mut seen =
            SPARE.try_with(|s| s.try_borrow_mut().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default()).unwrap_or_default();
        seen.towers.clear();
        seen.forget_units();
        seen
    }

    /// 看到的英雄都不算了（塔留着）。
    fn forget_units(&mut self) {
        self.allies.clear();
        self.enemies.clear();
        self.held.clear();
        self.foe_cds.clear();
    }

    fn room(&self) -> usize {
        self.allies.capacity() + self.enemies.capacity() + self.held.capacity() + self.towers.capacity() + self.foe_cds.capacity()
    }
}

impl Drop for Seen {
    /// 用完了：内存比这条线程留着的那份多，就换它留着。
    fn drop(&mut self) {
        let _ = SPARE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                if s.room() < self.room() {
                    std::mem::swap(&mut *s, self);
                }
            }
        });
    }
}

/// 一个英雄算进场面（`look` 的两种找法共用）。
fn see(sim: &StableSim<'_>, e: &StableEntity<'_, '_>, team: usize, watch_casts: bool, seen: &mut Seen) {
    let u = Unit { id: e.id(), at: at(e), hp: hp_share(e.hp()) };
    if e.team() == team {
        seen.allies.push(u);
    } else if sim.is_visible(team, e.id()) {
        seen.enemies.push(u);
        if controlled(e) {
            seen.held.push(e.id());
        }
        if watch_casts {
            let cds = [SkillSlotV1::Skill, SkillSlotV1::Skill2, SkillSlotV1::Ult].map(|s| e.cooldown(s).map_or(0, |c| c.remaining));
            seen.foe_cds.push((e.id(), cds));
        }
    }
}

/// 0.4.0 及以前的找法：一个个看这局所有的实体（小兵、野怪、投射物都看一遍）。核对版拿它和新的找法逐 tick 比。
#[cfg(ult_press_verify)]
fn look_all(sim: &StableSim<'_>, mid: usize, team: usize, watch_casts: bool) -> Seen {
    let mut seen = Seen::default();
    for i in 0..sim.entity_count() {
        let Some(e) = sim.entity_at(i) else { continue };
        if !e.is_alive() || e.id() == mid {
            continue;
        }
        if e.is_tower() {
            if e.team() != team {
                seen.towers.push(at(&e));
            }
            continue;
        }
        if !e.is_champion() || !e.is_targetable() {
            continue;
        }
        see(sim, &e, team, watch_casts, &mut seen);
    }
    seen
}

impl UltPress {
    /// 这一 tick 的场面。用户过日时采样（2026-10-18）：后台模拟线程约 15% 的时间花在这里原来的找法上——每个被管的英雄
    /// 每 tick 把这局所有实体（小兵、野怪、投射物）看一遍。现在只看英雄，按它们在实体表里的先后（`champ_at`：记下的位置上
    /// 还是它们就不整表看），「第一个」「最近的」「血最少的」和原来挑同一个；敌方的塔一局找一次，之后只看还在不在。
    #[cfg(not(ult_press_verify))]
    fn look(&mut self, sim: &StableSim<'_>, mid: usize, team: usize, watch_casts: bool) -> Seen {
        self.look_fast(sim, mid, team, watch_casts)
    }

    /// 核对版（`--cfg ult_press_verify`）：两种找法都算（轮流先算，谁也不总占着游戏数据刚读过的便宜）、计时、逐 tick 比，
    /// 用原来那份做决定。
    #[cfg(ult_press_verify)]
    fn look(&mut self, sim: &StableSim<'_>, mid: usize, team: usize, watch_casts: bool) -> Seen {
        use std::time::Instant;
        self.verify_flip = !self.verify_flip;
        let (all, fast, t_all, t_fast);
        if self.verify_flip {
            let t0 = Instant::now();
            fast = self.look_fast(sim, mid, team, watch_casts);
            let t1 = Instant::now();
            all = look_all(sim, mid, team, watch_casts);
            (t_fast, t_all) = (t1 - t0, t1.elapsed());
        } else {
            let t0 = Instant::now();
            all = look_all(sim, mid, team, watch_casts);
            let t1 = Instant::now();
            fast = self.look_fast(sim, mid, team, watch_casts);
            (t_all, t_fast) = (t1 - t0, t1.elapsed());
        }
        verify::compared(&all, &fast, sim, mid, &self.champ_at, t_all, t_fast);
        all
    }

    fn look_fast(&mut self, sim: &StableSim<'_>, mid: usize, team: usize, watch_casts: bool) -> Seen {
        let towers = self.towers.get_or_insert_with(|| {
            // once a match: every enemy tower, standing or not, in the entity table's order
            (0..sim.entity_count())
                .filter_map(|i| sim.entity_at(i))
                .filter(|e| e.is_tower() && e.team() != team)
                .map(|e| (e.id(), at(&e)))
                .collect()
        });
        let mut seen = Seen::empty();
        seen.towers.extend(towers.iter().filter(|(id, _)| sim.get_entity(*id).is_some_and(|e| e.is_alive())).map(|t| t.1));
        // the champions in the entity table's order: the slots they were in, while each still holds the same champion
        // and every player's champion is one of them; else a whole scan. A respawn is a new entity in whatever slot is
        // free, and the table moves entities about (the verify builds of 2026-10-18: sorted by entity id, then kept in
        // the order of the last whole scan, they came out in another order than the table's)
        // 提速第 7 轮：记着的位置一边核一边就看（原来先把英雄收进一个新列表、核完了再看）；有一个对不上，或者核完发现
        // 有玩家的英雄不在里面，刚看的都不算，整表重看。看一个英雄只是读它、往 seen 里记，所以得到的场面和原来一样。
        let mut known = !self.champ_at.is_empty();
        if known {
            for &(i, id) in &self.champ_at {
                match sim.entity_at(i) {
                    Some(e) if e.id() == id => {
                        if e.is_alive() && e.id() != mid && e.is_targetable() {
                            see(sim, &e, team, watch_casts, &mut seen);
                        }
                    }
                    _ => {
                        known = false;
                        break;
                    }
                }
            }
            known = known
                && (0..sim.player_count())
                    .filter_map(|i| sim.player_at(i).and_then(|p| p.champion()))
                    .all(|c| self.champ_at.iter().any(|&(_, id)| id == c.id()));
        }
        if !known {
            seen.forget_units();
            self.champ_at.clear();
            for i in 0..sim.entity_count() {
                let Some(e) = sim.entity_at(i) else { continue };
                if e.is_champion() {
                    self.champ_at.push((i, e.id()));
                    if e.is_alive() && e.id() != mid && e.is_targetable() {
                        see(sim, &e, team, watch_casts, &mut seen);
                    }
                }
            }
            #[cfg(ult_press_verify)]
            verify::scanned();
        }
        seen
    }
}

/// 核对版的计数：两种找法得到的场面一样不一样（英雄的先后也算；塔只用来问「附近有没有」，不算先后）、各花多少时间；
/// 新代码提前返回的 tick，原来的代码是不是也什么都不按。
#[cfg(ult_press_verify)]
mod verify {
    use super::{head, wlog, InputV1, Seen, StableSim};
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
    use std::time::{Duration, Instant};

    static LOOKS: AtomicUsize = AtomicUsize::new(0);
    static DIFFER: AtomicUsize = AtomicUsize::new(0);
    static SCANS: AtomicUsize = AtomicUsize::new(0);
    static NS_ALL: AtomicU64 = AtomicU64::new(0);
    static NS_FAST: AtomicU64 = AtomicU64::new(0);
    static THINKS: AtomicUsize = AtomicUsize::new(0);
    static NS_THINK: AtomicU64 = AtomicU64::new(0);
    static SKIPS: AtomicUsize = AtomicUsize::new(0);
    static SKIP_PRESSED: AtomicUsize = AtomicUsize::new(0);
    /// a summary line this often, and at most DETAILS lines of each kind of difference: the first verify build wrote
    /// 41 MB in two minutes (a difference every tick, every 50th logged) and slowed the user's game to a crawl
    const EVERY: usize = 500_000;
    const DETAILS: usize = 30;

    fn summary() {
        let n = LOOKS.load(Relaxed).max(1) as u64;
        let (all, fast, think) = (NS_ALL.load(Relaxed), NS_FAST.load(Relaxed), NS_THINK.load(Relaxed));
        let thinks = THINKS.load(Relaxed).max(1) as u64;
        wlog(format!(
            "VERIFY {} looks, {} differ (every entity vs the champions in their table slots), {} whole scans; a look {} ns the old way, {} ns the new way; a think {} ns besides the looks over {} thinks; {} early returns, {} where the old way pressed",
            LOOKS.load(Relaxed),
            DIFFER.load(Relaxed),
            SCANS.load(Relaxed),
            all / n,
            fast / n,
            think.saturating_sub(all + fast) / thinks,
            thinks,
            SKIPS.load(Relaxed),
            SKIP_PRESSED.load(Relaxed)
        ));
    }

    /// 塔：只用在 `.any()` 里，先后不影响判断。
    fn tower_set(s: &Seen) -> Vec<(u64, u64)> {
        let mut v: Vec<(u64, u64)> = s.towers.iter().map(|&(x, y)| (x as u64, y as u64)).collect();
        v.sort_unstable();
        v
    }

    pub fn compared(all: &Seen, fast: &Seen, sim: &StableSim<'_>, mid: usize, slots: &[(usize, usize)], t_all: Duration, t_fast: Duration) {
        NS_ALL.fetch_add(t_all.as_nanos() as u64, Relaxed);
        NS_FAST.fetch_add(t_fast.as_nanos() as u64, Relaxed);
        let n = LOOKS.fetch_add(1, Relaxed) + 1;
        let same = all.allies == fast.allies
            && all.enemies == fast.enemies
            && all.held == fast.held
            && all.foe_cds == fast.foe_cds
            && tower_set(all) == tower_set(fast);
        if !same {
            let k = DIFFER.fetch_add(1, Relaxed) + 1;
            if k <= DETAILS {
                let ids = |s: &Seen| {
                    format!(
                        "allies {:?} enemies {:?} held {:?} towers {} cds {:?}",
                        s.allies.iter().map(|u| u.id).collect::<Vec<_>>(),
                        s.enemies.iter().map(|u| u.id).collect::<Vec<_>>(),
                        s.held,
                        s.towers.len(),
                        s.foe_cds.iter().map(|c| c.0).collect::<Vec<_>>()
                    )
                };
                let table: Vec<(usize, usize)> = (0..sim.entity_count())
                    .filter_map(|i| sim.entity_at(i).filter(|e| e.is_champion()).map(|e| (i, e.id())))
                    .collect();
                wlog(format!(
                    "{} VERIFY DIFFER every entity: {} | champions: {} | (slot, champion) in the table {table:?}, kept {slots:?} #{k}",
                    head(sim, mid),
                    ids(all),
                    ids(fast)
                ));
            }
        }
        if n % EVERY == 0 {
            summary();
        }
    }

    pub fn scanned() {
        SCANS.fetch_add(1, Relaxed);
    }

    pub fn thought(t0: Instant) {
        THINKS.fetch_add(1, Relaxed);
        NS_THINK.fetch_add(t0.elapsed().as_nanos() as u64, Relaxed);
    }

    pub fn skipped(skip: Option<String>, out: Option<&InputV1>) {
        if let Some(who) = skip {
            SKIPS.fetch_add(1, Relaxed);
            if let Some(input) = out {
                if SKIP_PRESSED.fetch_add(1, Relaxed) < DETAILS {
                    wlog(format!("{who} VERIFY an early return would have dropped a press (input kind {})", input.kind));
                }
            }
        }
    }
}


/// This think follows his last one (entity `was` at tick `then`) unbroken: the same entity (a respawn is a new one), at
/// most `THINK_GAP` ticks later (there is no think while he is dead). Else the cooldown watches end unread.
pub fn unbroken(was: Option<usize>, then: usize, mid: usize, tick: usize) -> bool {
    was == Some(mid) && tick <= then + THINK_GAP
}

/// AI 这一 tick 是不是在让她原地站：没下命令，或者「走到」她脚下 `HOLD_HERE` 以内。
fn holding(base: Option<InputV1>, me: (f64, f64)) -> bool {
    match base {
        None => true,
        Some(b) => b.kind == InputKindV1::Move.code() && dist((b.x as f64, b.y as f64), me) <= HOLD_HERE,
    }
}

impl StablePlayerAi for UltPress {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:ult")
    }

    fn priority(&self) -> i32 {
        100
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        !slots_of(&init.champion_name).is_empty() || is_holder(&init.champion_name)
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        #[cfg(ult_press_verify)]
        let t0 = std::time::Instant::now();
        let out = self.decide(ctx, base);
        #[cfg(ult_press_verify)]
        {
            verify::skipped(self.verify_skip.take(), out.as_ref());
            verify::thought(t0);
        }
        out
    }
}

impl UltPress {
    fn decide(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        let player = ctx.player_id();
        let tick = ctx.tick();
        // Kog'Maw: a volley open, his saved volleys, and each candidate's (health share, controlled)
        let mut kog: Option<(bool, f64, Vec<(f64, bool)>)> = None;
        // a melee champion the AI holds in lane: the enemy champion to attack, and why
        let mut hold: Option<(usize, String)> = None;
        // the presses in order: the input, its key, the watched slot it goes out of (its SkillSlotV1 code), why
        let (name, cands): (String, Vec<Cand>) = {
            let sim = ctx.sim()?;
            let pl = sim.get_player(player)?;
            let me = pl.champion()?;
            let (mid, team) = (me.id(), me.team());
            let name = me.name().unwrap_or_default();
            // a Yuumi riding an ally is no holder: her "stay" is the ride (0.6.4). 骑乘和 buff 加的普攻距离一遍看完（下面站桩
            // 那段要用后者；一次 think 里 buff 不会变）
            let (riding, range_buff) = ride_and_range(&me);
            let holder = holds(&name, riding);
            let slots = slots_of(&name);
            if slots.is_empty() && !holder {
                return None;
            }
            let my_at = at(&me);
            let still = self.last_pos == Some(my_at);
            self.still_ticks = if still { self.still_ticks + 1 } else { 0 };
            if tick < self.last_tick || self.volley_tick > tick {
                self.best_grade = 0;
                self.last_grade = 0;
                self.s_times = 0;
                self.volleys = 1.0;
                self.volley_tick = tick;
                self.engage = None;
                self.walk_ticks = 0;
                self.open_ticks = 0;
                self.neglect_noted = false;
                self.last_hit_until = 0;
                self.poke_at = None;
                self.pokes = 0;
                self.poke_hits = 0;
                self.recalling = false;
                self.armed_at = None;
                self.arm_cut = None;
                self.foe_cds.clear();
                self.towers = None;
                self.champ_at.clear();
            }
            self.volleys = (self.volleys + (tick - self.volley_tick) as f64 / KOG_VOLLEY_EVERY as f64).min(KOG_VOLLEYS_MAX);
            self.volley_tick = tick;
            let vol_open = name == KOGMAW && has_buff(&me, KOG_VOLLEY);
            // the watches below compare this think with the last one, and there is none while he is dead (he comes back
            // as a new entity): over a death an armed ult's cooldown ran on by the whole wait, which read as a refund
            // (2026-10-30: 171 of 199 "refunded" lines had N above ARM_WATCH, up to 3300), and Twisted Fate's respawn
            // would read as a teleport. Those watches end here, unread - they only log, no press reads them
            if !unbroken(self.last_mid, self.last_tick, mid, tick) {
                self.arm_cut = None;
                if let Some(t0) = self.armed_at.take() {
                    if let Some(k) = counted(format!("{name} arm unread"), on_screen(&sim)) {
                        let why = match self.last_mid {
                            Some(was) if was != mid => "died while armed".to_string(),
                            _ => format!("no think for {} ticks", tick.saturating_sub(self.last_tick)),
                        };
                        wlog(format!("{} R ARMED {} ticks before: {why} (not read) #{k}", head(&sim, mid), tick - t0));
                    }
                }
                self.cast_at = None;
            }
            self.last_mid = Some(mid);
            self.last_tick = tick;
            let grade = if name == SAMIRA { samira_grade(&me) } else { 0 };
            if grade > self.best_grade {
                self.best_grade = grade;
                if grade >= 4 {
                    if let Some(k) = counted(format!("{name} style {grade}"), on_screen(&sim)) {
                        wlog(format!("{} STYLE {} reached #{k}", head(&sim, mid), grade_name(grade)));
                    }
                }
            }
            if grade == SAMIRA_GRADES.len() && self.last_grade < grade {
                self.s_times += 1;
                if let Some(k) = counted(format!("{name} at S"), on_screen(&sim)) {
                    wlog(format!("{} STYLE S #{} this match (from {}) #{k}", head(&sim, mid), self.s_times,
                                 grade_name(self.last_grade)));
                }
            }
            self.last_grade = grade;
            // a watched slot went out when its cooldown starts: the press behind it, or the AI's own (the watch only logs:
            // an armed ult the hook never presses is watched too, 0.6.1)
            for ps in watched_iter(&name) {
                let i = ps.slot.code() as usize;
                let remaining = me.cooldown(ps.slot).map(|c| c.remaining);
                if let (Some(prev), Some(c)) = (self.last_cds[i], remaining) {
                    if prev == 0 && c > 0 {
                        let why = match self.orders[i].take().filter(|o| tick <= o.tick + ORDER_FRESH) {
                            Some(o) => format!("pressed {} ticks before: {}", tick - o.tick, o.why),
                            None => "by the AI itself".to_string(),
                        };
                        let style = if name == SAMIRA { format!(" [style {}]", grade_name(grade)) } else { String::new() };
                        if let Some(k) = counted(format!("{name} {} cast", ps.key), on_screen(&sim)) {
                            wlog(format!("{} {} CAST {why}{style} #{k}", head(&sim, mid), ps.key));
                        }
                        if ps.slot == SkillSlotV1::Ult {
                            if name == SAMIRA || name == TF {
                                self.cast_at = Some(tick);
                            }
                            // Kog'Maw's first shell opens a volley: one saved volley spent
                            if name == KOGMAW && !self.vol_prev {
                                self.volleys = (self.volleys - 1.0).max(0.0);
                            }
                            if is_armed_ult(&name) {
                                self.armed_at = Some(tick);
                                self.arm_cut = None;
                            }
                        }
                    } else if let Some(t0) = self.armed_at.filter(|_| ps.slot == SkillSlotV1::Ult) {
                        // an armed ult the data did not use gives its cooldown back at once (a 3-tick cooldown buff): a
                        // cut with that buff on him (0.6.4: a cut without it is something else, noted on the closing line)
                        let refunded = refund_seen(prev, c, ult_cut_mult(&me));
                        if !refunded && prev > c + 10 && self.arm_cut.is_none() {
                            self.arm_cut = Some((tick - t0, prev - c));
                        }
                        if refunded || tick > t0 + ARM_WATCH {
                            let what = if refunded { "refunded (not used)" } else { "kept (used)" };
                            let cut = match self.arm_cut.take() {
                                Some((dt, by)) if !refunded => {
                                    format!(" (its cooldown cut by {by} {dt} ticks in, no refund buff)")
                                }
                                _ => String::new(),
                            };
                            if let Some(k) = counted(format!("{name} arm {what}"), on_screen(&sim)) {
                                wlog(format!("{} R ARMED {} ticks before: {what}{cut} #{k}", head(&sim, mid), tick - t0));
                            }
                            self.armed_at = None;
                        }
                    }
                }
                self.last_cds[i] = remaining;
            }
            self.vol_prev = vol_open;
            // what the press led to: Samira's real R (S grade), Twisted Fate's jump
            if let Some(t0) = self.cast_at {
                if tick > t0 + WATCH_AFTER {
                    self.cast_at = None;
                } else if name == SAMIRA {
                    if has_buff(&me, SAMIRA_R_ON) && !self.r_on {
                        if let Some(k) = counted(format!("{name} fired"), on_screen(&sim)) {
                            wlog(format!("{} R FIRED (S grade) {} ticks after the press #{k}", head(&sim, mid), tick - t0));
                        }
                    }
                } else if name == TF {
                    if let Some(p) = self.last_pos.filter(|p| dist(*p, my_at) >= TF_JUMP) {
                        if let Some(k) = counted(format!("{name} teleport"), on_screen(&sim)) {
                            wlog(format!("{} R TELEPORT {:.0} {} ticks after the press #{k}", head(&sim, mid), dist(p, my_at), tick - t0));
                        }
                        self.cast_at = None;
                    }
                }
            }
            self.r_on = name == SAMIRA && has_buff(&me, SAMIRA_R_ON);
            self.last_pos = Some(my_at);
            let ready_of = |s: SkillSlotV1| me.cooldown(s).is_some_and(|c| c.unlocked && c.remaining == 0);
            let ready = [SkillSlotV1::Attack, SkillSlotV1::Skill, SkillSlotV1::Skill2, SkillSlotV1::Ult].map(ready_of);
            let any_ready = slots.iter().any(|ps| ready[ps.slot.code() as usize]);
            // a held melee champion's attack went out: what she was told to do is done
            let atk_ready = ready[0];
            if self.atk_ready_prev && !atk_ready {
                self.engage = None;
                // 0.6.5: the attack a neglected marksman was told to make went out
                if self.poke_at.take().is_some_and(|t| tick <= t + ORDER_FRESH) {
                    self.poke_hits += 1;
                }
            }
            self.atk_ready_prev = atk_ready;
            // recalling: nothing pressed and no hold - when to go home (and buy) is the AI's call (game 0.6.5)
            self.recalling = still_recalling(self.recalling, base);
            if self.recalling {
                self.still_ticks = 0;
                self.walk_ticks = 0;
                self.engage = None;
                return None;
            }
            // casting or being moved: nothing to press, and standing in a channel is no hold
            if busy(&me) {
                self.still_ticks = 0;
                self.walk_ticks = 0;
                return None;
            }
            // Samira presses E / Q too, so her R need not be ready; a held champion may attack
            if !me.is_alive() || controlled(&me) || (!any_ready && name != SAMIRA && !holder) {
                return None;
            }
            // a held champion with no pressed slot ready and her attack not ready: below, plan() presses only ready
            // slots of slots_of and the hold only a ready attack, so nothing can come out - skip looking round. Not
            // Samira: her E / Q go out while her R cools down
            let skip = holder && !atk_ready && !any_ready && name != SAMIRA;
            // the verify build only notes it and goes on the 0.4.0 way (think() checks nothing was pressed)
            #[cfg(ult_press_verify)]
            let skip = {
                self.verify_skip = skip.then(|| head(&sim, mid));
                false
            };
            if skip {
                self.walk_ticks = 0;
                return None;
            }
            // Sivir's spell shield waits for an enemy champion's cast: a skill cooldown that starts
            let watch_casts = name == SIVIR;
            let seen = self.look(&sim, mid, team, watch_casts);
            for &(id, cds) in &seen.foe_cds {
                let entry = self.foe_cds.entry(id).or_insert((cds, None));
                if cds.iter().zip(entry.0.iter()).any(|(now, was)| *now > *was + 3) {
                    entry.1 = Some(tick);
                }
                entry.0 = cds;
            }
            let (allies, enemies, held, towers) = (&seen.allies, &seen.enemies, &seen.held, &seen.towers);
            let fresh: Vec<usize> = self
                .foe_cds
                .iter()
                .filter(|(_, v)| v.1.is_some_and(|t0| tick.saturating_sub(t0) <= SIVIR_FRESH))
                .map(|(id, _)| *id)
                .collect();
            if holder && atk_ready {
                let engaged = self.engage.filter(|&(_, until)| tick <= until).map(|(t, _)| t);
                let reach = hold_reach_with(&name, range_buff);
                let stretched = range_buff > 0.0;
                // held with a range buff: a champion a little past the stretched reach counts too (the AI parks them there)
                let look_reach = if stretched { (reach.0 + STRETCH_LOOK, reach.1 + STRETCH_LOOK) } else { reach };
                // walking with an enemy champion in reach and not away from him (Kha'Zix follows and never attacks)
                let near =
                    nearest_in(my_at, look_reach.0, &enemies).and_then(|t| enemies.iter().find(|u| u.id == t)).map(|u| u.at);
                let walking = match (base, near) {
                    (Some(b), Some(p)) if b.kind == InputKindV1::Move.code() => {
                        !walking_away(my_at, (b.x as f64, b.y as f64), p)
                    }
                    (None, Some(_)) => true,
                    _ => false,
                };
                self.walk_ticks = if walking { self.walk_ticks + 1 } else { 0 };
                let (still_t, walk_t) = hold_waits(&name, range_buff > 0.0);
                let still_held = holding(base, my_at) && self.still_ticks >= still_t;
                let walk_held = self.walk_ticks >= walk_t;
                // the AI's attack at a minion, a monster or a tower: is it the one shot that kills it (a last hit)?
                let swing = base
                    .filter(|b| b.kind == InputKindV1::Attack.code())
                    .filter(|b| InputTargetKindV1::from_code(b.target.kind) == Some(InputTargetKindV1::Target))
                    .and_then(|b| sim.get_entity(b.target.target_id))
                    .map(|t| (t.is_champion(), t.hp().0 <= me.stat().attack));
                if swing.is_some_and(|(c, l)| stretched_retarget(stretched, c, l)) {
                    if let Some(t) = poke_target(my_at, hp_share(me.hp()), &enemies, reach, engaged) {
                        if engaged != Some(t) {
                            self.engage = Some((t, tick + ENGAGE_TICKS));
                        }
                        let d = enemies.iter().find(|u| u.id == t).map_or(f64::NAN, |u| dist(my_at, u.at));
                        hold = Some((t, format!("on a minion or tower with {} {d:.0} away in the stretched reach ({:.0})",
                                                who(&sim, t), reach.0)));
                    }
                } else if !holding(base, my_at) && !walking {
                    // the AI does something else (an attack, a skill, a walk away, a recall): its call
                    if base.is_some_and(|b| b.kind == InputKindV1::Move.code()) {
                        self.engage = None;
                    }
                } else if still_held || walk_held || engaged.is_some() {
                    let ranged = attack_range(&name).is_some_and(|r| r > MELEE_RANGE);
                    let pick = if stretched {
                        poke_target(my_at, hp_share(me.hp()), &enemies, look_reach, engaged)
                    } else if ranged {
                        ranged_poke(my_at, hp_share(me.hp()), &enemies, &towers, reach, engaged)
                    } else {
                        hold_target(my_at, hp_share(me.hp()), &allies, &enemies, &towers, reach, engaged)
                    };
                    match pick {
                        Some(t) => {
                            if engaged != Some(t) {
                                self.engage = Some((t, tick + ENGAGE_TICKS));
                            }
                            let d = enemies.iter().find(|u| u.id == t).map_or(f64::NAN, |u| dist(my_at, u.at));
                            let how = if still_held || !walk_held {
                                format!("held {} ticks", self.still_ticks)
                            } else {
                                format!("walking without attacking {} ticks", self.walk_ticks)
                            };
                            hold = Some((t, format!("{how}, {} {d:.0} away", who(&sim, t))));
                        }
                        None => self.engage = None,
                    }
                }
                // 0.6.5: a marksman the AI never has attack champions (her own range, no range buff)
                if is_marksman(&name) && !stretched {
                    let range = reach.0;
                    let ai_on_champion = swing.is_some_and(|(c, _)| c);
                    let in_range = nearest_in(my_at, range, &enemies).is_some();
                    self.open_ticks = neglect_ticks(self.open_ticks, in_range, ai_on_champion);
                    if self.open_ticks < NEGLECT_T {
                        self.neglect_noted = false;
                    } else if !self.neglect_noted {
                        self.neglect_noted = true;
                        if let Some(k) = counted(format!("{name} neglected"), on_screen(&sim)) {
                            wlog(format!("{} NEGLECTED: {NEGLECT_T} ticks with an enemy champion in her range ({range:.0}), her \
                                          attack ready and no attack order of the AI's at a champion (each of its own pays \
                                          {NEGLECT_PAID}) - she pokes whoever stands in her range #{k}", head(&sim, mid)));
                        }
                    }
                    // the AI's cast, recall or last hit is its call; so is its own attack at a champion
                    let ai_busy = base.is_some_and(|b| {
                        [InputKindV1::Skill, InputKindV1::Skill2, InputKindV1::Ult, InputKindV1::Return].iter().any(|k| b.kind == k.code())
                    });
                    // its last hit on a minion or monster stands until it is out (the AI orders once, the wind-up follows)
                    if swing.is_some_and(|(c, l)| !c && l) {
                        self.last_hit_until = tick + LAST_HIT_TICKS;
                    }
                    let last_hit = tick <= self.last_hit_until;
                    if hold.is_none() && self.open_ticks >= NEGLECT_T && !ai_busy && !last_hit && !ai_on_champion {
                        if let Some(t) = neglect_poke(my_at, hp_share(me.hp()), &allies, &enemies, &towers, range) {
                            let d = enemies.iter().find(|u| u.id == t).map_or(f64::NAN, |u| dist(my_at, u.at));
                            // a new round of presses (the hook presses every tick until the attack is out)
                            if self.poke_at.is_none_or(|t0| tick > t0 + 3) {
                                self.pokes += 1;
                            }
                            self.poke_at = Some(tick);
                            hold = Some((t, format!("neglected by the AI, {} {d:.0} away in her range (poke {} of this match, {} \
                                                     attacks out after the ones before)", who(&sim, t), self.pokes, self.poke_hits)));
                        }
                    }
                }
            } else {
                self.walk_ticks = 0;
            }
            let press = |kind: InputKindV1, t: usize| InputV1::action(kind, InputTargetV1::target(t));
            let (ult, skill2) = (Some(SkillSlotV1::Ult.code() as usize), Some(SkillSlotV1::Skill2.code() as usize));
            // 0.5.0 (game 0.6.5: its AI decides retreats, disperses and tower dives better): nothing at a champion the AI
            // walks away from, and a dash at one under an enemy tower only when he is nearly dead (engage_targets' rule)
            let unit = |t: usize| enemies.iter().find(|u| u.id == t);
            let away_from = |t: usize| match (base, unit(t)) {
                (Some(b), Some(u)) if b.kind == InputKindV1::Move.code() => walking_away(my_at, (b.x as f64, b.y as f64), u.at),
                _ => false,
            };
            let dive_ok = |t: usize| unit(t).is_some_and(|u| u.hp <= DIVE_HP || !towers.iter().any(|&w| dist(w, u.at) <= TOWER_REACH));
            let mut cands = match name.as_str() {
                SAMIRA => {
                    let ready3 = [ready[1], ready[2], ready[3]];
                    let last_q = has_buff(&me, SAMIRA_LAST_Q);
                    // the minions and monsters round her only when a Q could go out (a whole scan of the table; `look`
                    // sees champions only)
                    let blockers = if ready3[0] && !last_q && nearest_in(my_at, sk(SAMIRA_Q_RANGE), &enemies).is_some() {
                        samira_blockers(&sim, team, my_at, sk(SAMIRA_Q_RANGE) + sk(SAMIRA_Q_LANE))
                    } else {
                        Vec::new()
                    };
                    let plan = samira_plan(my_at, hp_share(me.hp()), ready3, last_q, &allies, &enemies, grade, &blockers);
                    let mut v = Vec::new();
                    for (k, t) in plan {
                        if away_from(t) || (k == 'E' && !dive_ok(t)) {
                            continue;
                        }
                        let why = format!("{} [style {}]", who(&sim, t), grade_name(grade));
                        match k {
                            'R' => v.push((press(InputKindV1::Ult, t), "R", ult, why)),
                            'E' => v.push((press(InputKindV1::Skill2, t), "E", None, why)),
                            _ => {
                                // Q is a Direction cast: at him, else at his spot, else toward him
                                let p = enemies.iter().find(|u| u.id == t).map_or(my_at, |u| u.at);
                                let q = |target| InputV1::action(InputKindV1::Skill, target);
                                v.push((q(InputTargetV1::target(t)), "Q", None, why.clone()));
                                v.push((q(InputTargetV1::pos(p.0.max(0.0) as u64, p.1.max(0.0) as u64)), "Q", None, why.clone()));
                                v.push((q(InputTargetV1::dir((p.0 - my_at.0) as i64, (p.1 - my_at.1) as i64)), "Q", None, why));
                            }
                        }
                    }
                    v
                }
                CAMILLE if ready[2] => match nearest_in(my_at, sk(CAMILLE_RANGE), &enemies) {
                    Some(t) if !away_from(t) && dive_ok(t) => vec![(press(InputKindV1::Skill2, t), "E", skill2, format!("{} within {:.0}", who(&sim, t), sk(CAMILLE_RANGE)))],
                    _ => Vec::new(),
                },
                // Kog'Maw's and Twisted Fate's R only when ready (unlocked and cooled down), as before 0.4.0: since every
                // champion is held (0.4.0) the early return above no longer stops them, and the engine takes an R pressed
                // before level 5 - the game's own AI then reads a None for that champion's ult and panics
                // (game-ai battle.rs:447 / act_gates.rs:111), the match never ends and the day stops (2026-10-18)
                KOGMAW if ready[3] => {
                    let v = kog_targets(my_at, &enemies);
                    let info: Vec<(f64, bool)> = v
                        .iter()
                        .map(|t| (enemies.iter().find(|u| u.id == *t).map_or(1.0, |u| u.hp), held.contains(t)))
                        .collect();
                    let c = v
                        .iter()
                        .zip(&info)
                        .map(|(&t, &(hp, cc))| {
                            let ctl = if cc { ", in crowd control" } else { "" };
                            (press(InputKindV1::Ult, t), "R", ult, format!("{} at {:.0}%{ctl}", who(&sim, t), hp * 100.0))
                        })
                        .collect();
                    kog = Some((vol_open, self.volleys, info));
                    c
                }
                TF if ready[3] => match tf_fight(my_at, hp_share(me.hp()), &allies, &enemies) {
                    Some((e, a)) if !away_from(e) => {
                        let far = allies.iter().find(|u| u.id == a).map_or(f64::NAN, |u| dist(my_at, u.at));
                        vec![(press(InputKindV1::Ult, e), "R", ult, format!("{} fighting {} {far:.0} away, nobody near him", who(&sim, a), who(&sim, e)))]
                    }
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            // the slots the AI hardly presses (plan): not over its own cast of that slot, nothing offensive (`dive`)
            // while it walks away from the target (a recall returned above already)
            if base.is_none_or(|b| b.kind != InputKindV1::Return.code()) {
                let scene = Scene {
                    me: my_at,
                    id: mid,
                    hp: hp_share(me.hp()),
                    allies: &allies,
                    enemies: &enemies,
                    towers: &towers,
                    held: &held,
                };
                // only Kalista's plan reads this, and it walks all her buffs
                let marks = Marks {
                    kalista_rend: name == KALISTA && has_buff(&me, KALISTA_E_OK) && !has_buff(&me, KALISTA_E_CD),
                    fresh,
                };
                let unit_of = |t: usize| enemies.iter().chain(allies.iter()).find(|u| u.id == t).copied();
                for p in plan(&name, &scene, ready, &marks) {
                    let kind = input_kind(p.slot);
                    if base.is_some_and(|b| b.kind == kind.code()) {
                        continue;
                    }
                    let spot = match p.aim {
                        Aim::Unit(t) => unit_of(t).map(|u| u.at),
                        Aim::Spot(at) => Some(at),
                    };
                    if let (true, Some(b), Some(to)) = (p.dive, base, spot) {
                        if b.kind == InputKindV1::Move.code() && walking_away(my_at, (b.x as f64, b.y as f64), to) {
                            continue;
                        }
                    }
                    let (input, about) = match p.aim {
                        Aim::Unit(t) => {
                            let hp = unit_of(t).map_or(hp_share(me.hp()), |u| u.hp);
                            (press(kind, t), format!("{} at {:.0}%", who(&sim, t), hp * 100.0))
                        }
                        Aim::Spot((x, y)) => (
                            InputV1::action(kind, InputTargetV1::pos(x.max(0.0) as u64, y.max(0.0) as u64)),
                            format!("the spot ({x:.0}, {y:.0})"),
                        ),
                    };
                    cands.push((input, p.key, Some(p.slot.code() as usize), format!("{about} - {}", p.why)));
                }
            }
            (name, cands)
        };
        // the first press the engine takes (Kog'Maw's R: only champions his side hit lately; Samira: R, else E, else Q)
        let pressed = match kog {
            // Kog'Maw: the targets the engine takes, then the pacing (kog_pick) picks one - or none yet
            Some((open, volleys, info)) => {
                let ok: Vec<usize> = (0..cands.len()).filter(|&i| ctx.is_valid_input(&cands[i].0)).collect();
                let valid: Vec<(f64, bool)> = ok.iter().map(|&i| info[i]).collect();
                kog_pick(open, volleys, &valid).and_then(|(j, reason)| {
                    let (input, key, slot, why) = cands.into_iter().nth(ok[j])?;
                    Some((input, key, slot, format!("{why} - {reason} ({volleys:.1} volleys saved)")))
                })
            }
            None => cands.into_iter().find(|(i, _, _, _)| ctx.is_valid_input(i)),
        };
        // nothing to press: a held melee champion attacks the enemy champion in front of her
        let (input, key, slot, why) = match pressed {
            Some(p) => p,
            None => {
                let (t, why) = hold?;
                let attack = InputV1::action(InputKindV1::Attack, InputTargetV1::target(t));
                if !ctx.is_valid_input(&attack) {
                    self.engage = None;
                    return None;
                }
                (attack, "A", None, why)
            }
        };
        if let Some(i) = slot {
            if self.orders[i].as_ref().is_none_or(|o| tick > o.tick + ORDER_FRESH) {
                self.orders[i] = Some(Order { tick, why: why.clone() });
            }
        }
        // one ORDER line a burst (the engine may take a few ticks; the hook presses again every tick meanwhile)
        if self.last_order.is_none_or(|(k0, t0)| k0 != key || tick > t0 + ORDER_FRESH) {
            // which sim, like every other line (the seed left out: these lines are many); the match on screen: every one
            let (which, shown) = ctx.sim().map_or((String::new(), false), |s| (format!("[{}] ", run(&s)), on_screen(&s)));
            if let Some(k) = counted(format!("player {player} {key} order"), shown) {
                wlog(format!("{which}t={tick} player {player} {name} {key} ORDER: {why} #{k}"));
            }
        }
        self.last_order = Some((key, tick));
        Some(input)
    }
}

// ===================== 注册 =====================

/// Everything this add-on registers, into `module`: its own DLL's (`init`) or league_addons' (all add-ons in one).
pub fn register(host: &StableHost, module: &mut StableMod) {
    *LOG_FILE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (presses for the AI: Samira R, Twisted Fate R, Kog'Maw R, Camille E, Zed W, Gwen E, Viego E, Katarina W and R, Orianna E and R, Sivir E, Sona W, Zilean E, Kalista E, the R of Janna, Syndra, Xerath, Kayle, Jhin, Karma, Evelynn, Fiddlesticks, Ryze, Aphelios, Vladimir, Swain and Renata; held champions attack: all {} League champions, the {} melee within {}, the ranged within their own attack range; a marksman the AI never has attack champions pokes whoever stands in her range; nothing while casting or moved) loaded: game {}.{}.{} abi {} log={} ===",
        ATTACK_RANGE.len(),
        ATTACK_RANGE.iter().filter(|(_, r)| *r <= MELEE_RANGE).count(),
        HOLD_REACH,
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_player_input_ai(UltPress::default());
    host.log(LogLevel::Info, "league_ult_press loaded (presses the slots game 0.6.4's AI hardly presses, for 24 heroes; breaks holds for every champion).");
}

#[cfg_attr(league_bundle, allow(dead_code))]
fn init(host: &StableHost) -> StableMod {
    let mut module = StableMod::new(ID);
    register(host, &mut module);
    module
}

// league_addons compiles this file as one of its modules and registers it with the others
#[cfg(not(league_bundle))]
declare_stable_mod!(init, requires = 9);

#[cfg(test)]
mod tests {
    use super::*;

    /// 不是 UTF-8 的名字（name() 给 ""）：按字节比也对不上任何常量。
    fn garbled(name: &str) -> BuffV1 {
        let mut b = BuffV1::named(name);
        b.name_buf[2] = 0xFF;
        b
    }

    #[test]
    fn buff_names_compare_as_before() {
        // 0.6.x 以前用 b.name() == 常量；按字节比给同样的答案（常量都是非空 ASCII）
        let buffs = [BuffV1::named(YUUMI_RIDE), BuffV1::named(SAMIRA_GRADES[5]), BuffV1::named("x"), BuffV1::named(""),
                     garbled(KOG_VOLLEY)];
        for b in &buffs {
            for want in [YUUMI_RIDE, KOG_VOLLEY, SAMIRA_R_ON, SAMIRA_GRADES[5], "x"] {
                assert_eq!(name_of(b) == want.as_bytes(), b.name() == want, "{:?} vs {want}", b.name());
            }
        }
    }

    // ---- 假的游戏：一张单位表，给 look_fast 用 ----
    #[derive(Clone, Default)]
    struct FakeUnit {
        id: usize,
        champion: bool,
        tower: bool,
        team: usize,
        alive: bool,
        targetable: bool,
        /// 对面看不看得见它
        shown: bool,
        at: (u64, u64),
        hp: (usize, usize),
        stunned: bool,
        cds: [usize; 3],
    }

    #[derive(Default)]
    struct FakeWorld {
        tick: usize,
        /// 游戏自己的先后（不按编号）
        units: Vec<FakeUnit>,
        /// 每个玩家的英雄（单位编号）
        champs: Vec<Option<usize>>,
        /// 问过几次「是不是英雄」：只有整表看的时候才问
        kind_asks: std::cell::Cell<usize>,
    }

    mod fake {
        use super::{FakeUnit, FakeWorld};
        use mod_api_stable::*;
        use std::ffi::c_void;

        unsafe fn world<'a>(s: *const c_void) -> &'a FakeWorld {
            &*(s as *const FakeWorld)
        }
        unsafe fn unit<'a>(s: *const c_void, h: EntityHandleV1) -> Option<&'a FakeUnit> {
            let id = h.id()?;
            world(s).units.iter().find(|u| u.id == id)
        }
        pub unsafe extern "C" fn tick(s: *const c_void) -> usize {
            world(s).tick
        }
        pub unsafe extern "C" fn seed(_: *const c_void) -> u64 {
            77
        }
        pub unsafe extern "C" fn entity_count(s: *const c_void) -> usize {
            world(s).units.len()
        }
        pub unsafe extern "C" fn entity_at(s: *const c_void, i: usize) -> EntityHandleV1 {
            world(s).units.get(i).map_or(EntityHandleV1::NULL, |u| EntityHandleV1::from_id(u.id))
        }
        pub unsafe extern "C" fn valid(s: *const c_void, h: EntityHandleV1) -> bool {
            unit(s, h).is_some()
        }
        pub unsafe extern "C" fn team(s: *const c_void, h: EntityHandleV1) -> usize {
            unit(s, h).map_or(0, |u| u.team)
        }
        pub unsafe extern "C" fn alive(s: *const c_void, h: EntityHandleV1) -> bool {
            unit(s, h).is_some_and(|u| u.alive)
        }
        pub unsafe extern "C" fn champion(s: *const c_void, h: EntityHandleV1) -> bool {
            let w = world(s);
            w.kind_asks.set(w.kind_asks.get() + 1);
            unit(s, h).is_some_and(|u| u.champion)
        }
        pub unsafe extern "C" fn tower(s: *const c_void, h: EntityHandleV1) -> bool {
            unit(s, h).is_some_and(|u| u.tower)
        }
        pub unsafe extern "C" fn targetable(s: *const c_void, h: EntityHandleV1) -> bool {
            unit(s, h).is_some_and(|u| u.targetable)
        }
        pub unsafe extern "C" fn pos(s: *const c_void, h: EntityHandleV1, x: *mut u64, y: *mut u64) -> bool {
            let Some(u) = unit(s, h) else { return false };
            (*x, *y) = u.at;
            true
        }
        pub unsafe extern "C" fn hp(s: *const c_void, h: EntityHandleV1, now: *mut usize, max: *mut usize) -> bool {
            let Some(u) = unit(s, h) else { return false };
            (*now, *max) = u.hp;
            true
        }
        pub unsafe extern "C" fn visible(s: *const c_void, team: usize, id: usize) -> bool {
            world(s).units.iter().find(|u| u.id == id).is_some_and(|u| u.team == team || u.shown)
        }
        pub unsafe extern "C" fn cc_count(s: *const c_void, h: EntityHandleV1) -> usize {
            unit(s, h).map_or(0, |u| u.stunned as usize)
        }
        pub unsafe extern "C" fn cc_at(s: *const c_void, h: EntityHandleV1, i: usize, out: *mut CcV1) -> bool {
            if i != 0 || !unit(s, h).is_some_and(|u| u.stunned) {
                return false;
            }
            (*out).kind = CcKindV1::Stun.code();
            true
        }
        pub unsafe extern "C" fn cooldown(s: *const c_void, h: EntityHandleV1, slot: u32, out: *mut CooldownV1) -> bool {
            let Some(u) = unit(s, h).filter(|u| u.champion) else { return false };
            let at = [SkillSlotV1::Skill, SkillSlotV1::Skill2, SkillSlotV1::Ult].iter().position(|k| k.code() == slot);
            (*out).remaining = at.map_or(0, |i| u.cds[i]);
            true
        }
        pub unsafe extern "C" fn player_count(s: *const c_void) -> usize {
            world(s).champs.len()
        }
        pub unsafe extern "C" fn player_at(s: *const c_void, i: usize) -> PlayerHandleV1 {
            if i < world(s).champs.len() {
                PlayerHandleV1::from_id(i)
            } else {
                PlayerHandleV1::NULL
            }
        }
        pub unsafe extern "C" fn player_valid(s: *const c_void, h: PlayerHandleV1) -> bool {
            h.id().is_some_and(|i| i < world(s).champs.len())
        }
        pub unsafe extern "C" fn player_champion(s: *const c_void, h: PlayerHandleV1) -> EntityHandleV1 {
            let c = h.id().and_then(|i| world(s).champs.get(i).copied().flatten());
            c.map_or(EntityHandleV1::NULL, EntityHandleV1::from_id)
        }
    }

    fn in_world<R>(w: &FakeWorld, f: impl FnOnce(&StableSim<'_>) -> R) -> R {
        let mut vt: SimVtableV1 = unsafe { std::mem::zeroed() };
        vt.size = std::mem::size_of::<SimVtableV1>();
        vt.tick = Some(fake::tick);
        vt.seed = Some(fake::seed);
        vt.entity_count = Some(fake::entity_count);
        vt.entity_at = Some(fake::entity_at);
        vt.entity_is_valid = Some(fake::valid);
        vt.entity_team = Some(fake::team);
        vt.entity_is_alive = Some(fake::alive);
        vt.entity_is_champion = Some(fake::champion);
        vt.entity_is_tower = Some(fake::tower);
        vt.entity_is_targetable = Some(fake::targetable);
        vt.entity_pos = Some(fake::pos);
        vt.entity_hp = Some(fake::hp);
        vt.is_visible = Some(fake::visible);
        vt.entity_cc_count = Some(fake::cc_count);
        vt.entity_cc_at = Some(fake::cc_at);
        vt.entity_cooldown = Some(fake::cooldown);
        vt.player_count = Some(fake::player_count);
        vt.player_at = Some(fake::player_at);
        vt.player_is_valid = Some(fake::player_valid);
        vt.player_champion = Some(fake::player_champion);
        let mut ctx = SimCtxV1 {
            size: std::mem::size_of::<SimCtxV1>(),
            sim: &vt,
            frame: std::ptr::null(),
            state: w as *const FakeWorld as *mut std::ffi::c_void,
        };
        let sim = unsafe { StableSim::from_raw(&mut ctx) }.expect("a simulation context");
        f(&sim)
    }

    /// 提速第 7 轮之前的 look_fast，原样留着对照：先把记着的位置上的英雄收进一个列表，核完了再一个个看。
    fn look_was(old: &mut UltPress, sim: &StableSim<'_>, mid: usize, team: usize, watch_casts: bool) -> Seen {
        let towers = old.towers.get_or_insert_with(|| {
            (0..sim.entity_count())
                .filter_map(|i| sim.entity_at(i))
                .filter(|e| e.is_tower() && e.team() != team)
                .map(|e| (e.id(), at(&e)))
                .collect()
        });
        let mut seen = Seen::default();
        seen.towers = towers.iter().filter(|(id, _)| sim.get_entity(*id).is_some_and(|e| e.is_alive())).map(|t| t.1).collect();
        let mut champs = Vec::with_capacity(old.champ_at.len());
        for &(i, id) in &old.champ_at {
            match sim.entity_at(i) {
                Some(e) if e.id() == id => champs.push(e),
                _ => break,
            }
        }
        let known = !old.champ_at.is_empty()
            && champs.len() == old.champ_at.len()
            && (0..sim.player_count())
                .filter_map(|i| sim.player_at(i).and_then(|p| p.champion()))
                .all(|c| old.champ_at.iter().any(|&(_, id)| id == c.id()));
        if !known {
            champs.clear();
            old.champ_at.clear();
            for i in 0..sim.entity_count() {
                let Some(e) = sim.entity_at(i) else { continue };
                if e.is_champion() {
                    old.champ_at.push((i, e.id()));
                    champs.push(e);
                }
            }
        }
        for e in &champs {
            if e.is_alive() && e.id() != mid && e.is_targetable() {
                see(sim, e, team, watch_casts, &mut seen);
            }
        }
        seen
    }

    /// 提速第 7 轮：look_fast 不再把英雄先收进一个新列表、场面用的几块内存接着用。得到的场面、记下的位置、什么时候整表
    /// 重看，都和原来一样——位置没变、英雄阵亡复活成新单位、表里的位置挪了、多出不属于玩家的英雄、玩家换了英雄都过一遍。
    #[test]
    fn the_scene_is_the_one_the_old_look_saw() {
        let unit = |id: usize, team: usize| FakeUnit {
            id,
            team,
            alive: true,
            targetable: true,
            shown: true,
            at: (id as u64 * 1_000, 500 + id as u64),
            hp: (100 + id, 400),
            ..FakeUnit::default()
        };
        let mut w = FakeWorld::default();
        for id in 1..=6 {
            w.units.push(FakeUnit { tower: true, ..unit(id, (id > 3) as usize) });
        }
        for id in 7..=20 {
            w.units.push(unit(id, id % 2));
        }
        for id in 30..=39 {
            w.units.push(FakeUnit { champion: true, ..unit(id, (id >= 35) as usize) });
            w.champs.push(Some(id));
        }
        // 游戏自己的先后不按编号
        w.units.reverse();
        w.units.swap(3, 17);
        // 每个英雄有自己的一份钩子；一半还要看对面的冷却（希维尔）
        let eyes = [(30, 0, false), (33, 0, true), (35, 1, false), (39, 1, true)];
        let mut hooks: Vec<(UltPress, UltPress)> = eyes.iter().map(|_| (UltPress::default(), UltPress::default())).collect();
        let mut scans = Vec::new();
        let look = |w: &FakeWorld, hooks: &mut Vec<(UltPress, UltPress)>, scans: &mut Vec<usize>| {
            in_world(w, |sim| {
                let mut scanned = 0;
                for (&(mid, team, casts), (new, old)) in eyes.iter().zip(hooks.iter_mut()) {
                    let was = look_was(old, sim, mid, team, casts);
                    let asks = w.kind_asks.get();
                    let now = new.look_fast(sim, mid, team, casts);
                    scanned += (w.kind_asks.get() > asks) as usize;
                    assert_eq!(now, was, "tick {} seen by #{mid}", w.tick);
                    assert_eq!(new.champ_at, old.champ_at, "tick {} seen by #{mid}", w.tick);
                    assert_eq!(new.towers, old.towers);
                    assert!(!now.allies.is_empty() && !now.towers.is_empty());
                }
                scans.push(scanned);
            });
        };
        let at = |w: &mut FakeWorld, id: usize| w.units.iter().position(|u| u.id == id).expect("the unit");
        // 1：第一次，整表看；2：位置没变
        w.tick = 1;
        look(&w, &mut hooks, &mut scans);
        w.tick = 2;
        look(&w, &mut hooks, &mut scans);
        // 3：死了的、选不中的、对面看不见的、被控住的、技能在冷却的
        w.tick = 3;
        for (id, change) in [(36, 0), (37, 1), (38, 2), (39, 3), (31, 3), (35, 4)] {
            let i = at(&mut w, id);
            let u = &mut w.units[i];
            match change {
                0 => u.alive = false,
                1 => u.targetable = false,
                2 => u.shown = false,
                3 => u.stunned = true,
                _ => u.cds = [5, 0, 9],
            }
        }
        look(&w, &mut hooks, &mut scans);
        // 4：36 号阵亡、复活成 60 号：记着的位置走到一半对不上（前面几个已经看过，要作废）
        w.tick = 4;
        let i = at(&mut w, 36);
        w.units.remove(i);
        w.units.insert(2, FakeUnit { champion: true, ..unit(60, 1) });
        w.champs[6] = Some(60);
        look(&w, &mut hooks, &mut scans);
        // 5：编号最小的小兵没了，英雄在表里的位置全挪了一格
        w.tick = 5;
        let i = at(&mut w, 7);
        w.units.remove(i);
        look(&w, &mut hooks, &mut scans);
        // 6：多了一个不属于任何玩家的英雄（分身）：位置都还对，不整表看，这一次两种找法都看不到它
        w.tick = 6;
        w.units.push(FakeUnit { champion: true, ..unit(70, 0) });
        look(&w, &mut hooks, &mut scans);
        // 7：一座塔倒了
        w.tick = 7;
        let i = at(&mut w, 4);
        w.units[i].alive = false;
        look(&w, &mut hooks, &mut scans);
        // 8：2 号玩家换成了新单位 80 号，原来的 32 号还在：位置全对得上，核到最后才发现有玩家的英雄不在里面
        w.tick = 8;
        w.units.insert(0, FakeUnit { champion: true, ..unit(80, 0) });
        w.champs[2] = Some(80);
        look(&w, &mut hooks, &mut scans);
        // 9：80 号没了（表里最后一个）：最后一个位置才对不上
        w.tick = 9;
        let i = at(&mut w, 80);
        w.units.remove(i);
        w.champs[2] = Some(32);
        look(&w, &mut hooks, &mut scans);
        // 10：没变
        w.tick = 10;
        look(&w, &mut hooks, &mut scans);
        let all = eyes.len();
        assert_eq!(scans, [all, 0, 0, all, all, 0, 0, all, all, 0], "which looks went through the whole table");
    }

    #[test]
    fn ride_and_range_are_the_old_two_lookups() {
        // 原来：has_buff(YUUMI_RIDE) 一遍，buff_range = .map(|b| b.range as f64).sum() 三遍。逐位一样（含一个 buff 都没有）
        let with = |name: &str, range| {
            let mut b = BuffV1::named(name);
            b.range = range;
            b
        };
        let sets: Vec<Vec<BuffV1>> = vec![
            vec![],
            vec![with("x", 0)],
            vec![with("x", 27_500), with(YUUMI_RIDE, 0), with("y", 10_000)],
            vec![with(YUUMI_RIDE, 5), garbled(YUUMI_RIDE)],
            vec![garbled(YUUMI_RIDE), with("z", 1), with("z", 2), with("z", 3)],
        ];
        for bs in &sets {
            let old_range: f64 = bs.iter().map(|b| b.range as f64).sum();
            let old_ride = bs.iter().any(|b| b.name() == YUUMI_RIDE);
            let (ride, range) = ride_and_range_of(bs.iter().copied());
            assert_eq!(ride, old_ride);
            assert_eq!(range.to_bits(), old_range.to_bits(), "{range} vs {old_range}");
        }
    }

    #[test]
    fn attack_range_lookup_is_the_old_find() {
        let old = |name: &str| ATTACK_RANGE.iter().find(|(n, _)| *n == name).map(|&(_, r)| r);
        for &(n, _) in ATTACK_RANGE.iter() {
            assert_eq!(attack_range(n), old(n), "{n}");
        }
        for n in ["", "league_", "league_garen ", "monk", "LEAGUE_GAREN", "league_garen\0"] {
            assert_eq!(attack_range(n), old(n), "{n:?}");
        }
    }

    #[test]
    fn samira_grade_is_the_old_downward_search() {
        // 原来：SAMIRA_GRADES 从 S 往下找第一档身上有的（rposition）。每种组合、正着倒着、夹着别的 buff 都一样
        let old = |bs: &[BuffV1]| SAMIRA_GRADES.iter().rposition(|g| bs.iter().any(|b| b.name() == *g)).map_or(0, |i| i + 1);
        for mask in 0..64u32 {
            let mut bs: Vec<BuffV1> = vec![BuffV1::named("league_samira_l_q"), garbled(SAMIRA_GRADES[0])];
            bs.extend((0..6).filter(|i| mask & (1 << i) != 0).map(|i| BuffV1::named(SAMIRA_GRADES[i])));
            assert_eq!(grade_in(bs.iter().copied()), old(&bs), "mask {mask:06b}");
            bs.reverse();
            assert_eq!(grade_in(bs.iter().copied()), old(&bs), "mask {mask:06b} reversed");
        }
    }

    #[test]
    fn watched_slots_are_the_old_list() {
        // 原来：slots_of 的拷贝，备好式大招的 R 不在里面就补在最后
        let old = |name: &str| {
            let mut v = slots_of(name).to_vec();
            if is_armed_ult(name) && !v.iter().any(|s| s.slot == SkillSlotV1::Ult) {
                v.push(P_R);
            }
            v
        };
        for h in [SAMIRA, TF, KOGMAW, JANNA, SYNDRA, XERATH, KAYLE, JHIN, KARMA, EVELYNN, FIDDLESTICKS, RYZE, APHELIOS,
                  VLADIMIR, SWAIN, RENATA, WUKONG, YONE, CAMILLE, GWEN, VIEGO, SIVIR, ZILEAN, KALISTA, ORIANNA, KATARINA,
                  SONA, RELL, LULU, TRYNDAMERE, "league_ahri", ""] {
            assert_eq!(watched_iter(h).collect::<Vec<_>>(), old(h), "{h}");
        }
    }

    fn u(id: usize, x: f64, y: f64, hp: f64) -> Unit {
        Unit { id, at: (x, y), hp }
    }

    #[test]
    fn the_hold_reach_follows_her_range_buffs() {
        assert_eq!(hold_reach_with(KAYLE, 0.0), hold_reach(KAYLE));
        assert_eq!(hold_reach_with(KAYLE, 27_500.0), (52_500.0, 62_500.0));
        assert_eq!(hold_reach_with(KAYLE, 37_500.0), (62_500.0, 72_500.0));
    }

    #[test]
    fn samira_and_camille_press_on_the_nearest_in_range() {
        let enemies = [u(1, 40_000.0, 0.0, 1.0), u(2, 20_000.0, 0.0, 1.0), u(3, 60_000.0, 0.0, 1.0)];
        assert_eq!(nearest_in((0.0, 0.0), SAMIRA_RANGE, &enemies), Some(2));
        assert_eq!(nearest_in((0.0, 0.0), SAMIRA_RANGE, &[u(3, 60_000.0, 0.0, 1.0)]), None); // out of R's range
        assert_eq!(nearest_in((0.0, 0.0), CAMILLE_RANGE, &[u(3, 60_000.0, 0.0, 1.0)]), Some(3)); // E reaches 60000
        assert_eq!(nearest_in((0.0, 0.0), SAMIRA_RANGE, &[]), None);
    }

    #[test]
    fn twisted_fate_presses_only_alone_with_a_fight_far_away() {
        let allies = [u(10, 200_000.0, 0.0, 1.0)];
        let fight = [u(20, 230_000.0, 0.0, 1.0)];
        assert_eq!(tf_fight((0.0, 0.0), 0.9, &allies, &fight), Some((20, 10)));
        // an enemy champion next to him
        assert_eq!(tf_fight((0.0, 0.0), 0.9, &allies, &[u(20, 230_000.0, 0.0, 1.0), u(21, 60_000.0, 0.0, 1.0)]), None);
        // low on health
        assert_eq!(tf_fight((0.0, 0.0), 0.3, &allies, &fight), None);
        // the ally is not fighting (the enemy 80000 from him)
        assert_eq!(tf_fight((0.0, 0.0), 0.9, &allies, &[u(20, 280_000.0, 0.0, 1.0)]), None);
        // the fight is out of R's reach
        assert_eq!(tf_fight((0.0, 0.0), 0.9, &[u(10, 400_000.0, 0.0, 1.0)], &[u(20, 420_000.0, 0.0, 1.0)]), None);
        // the ally is close by: no need to teleport
        assert_eq!(tf_fight((0.0, 0.0), 0.9, &[u(10, 80_000.0, 0.0, 1.0)], &[u(20, 110_000.0, 0.0, 1.0)]), None);
    }

    #[test]
    fn twisted_fate_picks_the_nearest_fight() {
        let allies = [u(10, 300_000.0, 0.0, 1.0), u(11, 0.0, 150_000.0, 1.0)];
        let enemies = [u(20, 320_000.0, 0.0, 1.0), u(21, 0.0, 170_000.0, 1.0)];
        assert_eq!(tf_fight((0.0, 0.0), 1.0, &allies, &enemies), Some((21, 11)));
    }

    #[test]
    fn a_stretched_reach_takes_the_champion_over_a_minion_unless_it_is_a_last_hit() {
        // 「大嘴好像没法平a英雄只能a小怪和塔」: W's range buff on, the AI on a minion
        assert!(stretched_retarget(true, false, false));
        assert!(!stretched_retarget(true, false, true), "a last hit stays");
        assert!(!stretched_retarget(true, true, false), "already on a champion");
        assert!(!stretched_retarget(false, false, false), "no range buff: the old rules");
    }

    #[test]
    fn a_stretched_reach_pokes_champions_by_their_tower_and_outnumbered() {
        // 「大嘴W只打小兵塔这问题不解决吗」: the enemy carry by her tower with her support, his own support away. Kog'Maw's W
        // has no range buff since 2026-11-07 (the main pack folded it into his attack): Twitch's R (+30000) stands in
        let me = (0.0, 0.0);
        let enemies = [Unit { id: 7, at: (80_000.0, 0.0), hp: 0.9 }, Unit { id: 8, at: (90_000.0, 5_000.0), hp: 0.9 }];
        let towers = [(120_000.0, 0.0)];
        let reach = hold_reach_with("league_twitch", 30_000.0);
        assert_eq!(reach.0, 85_000.0);
        assert_eq!(hold_target(me, 0.9, &[], &enemies, &towers, reach, None), None, "the old rule: by her tower");
        assert_eq!(poke_target(me, 0.9, &enemies, reach, None), Some(7));
        assert_eq!(poke_target(me, 0.2, &enemies, reach, None), None, "too hurt");
        assert_eq!(poke_target(me, 0.9, &enemies[1..], reach, None), None, "out of the stretched reach");
        assert_eq!(poke_target(me, 0.9, &enemies, reach, Some(8)), Some(8), "kept on the one he is on");
    }

    #[test]
    fn samira_weaves_r_then_e_then_q() {
        let one = [u(1, 40_000.0, 0.0, 0.4)];
        // all ready, one hurt champion at 40000: R first (fires at S, else arms), then E, then Q
        assert_eq!(samira_plan((0.0, 0.0), 0.9, [true, true, true], false, &[], &one, 0, &[]), vec![('R', 1), ('E', 1), ('Q', 1)]);
        // the last hit was a Q: another Q would not climb
        assert_eq!(samira_plan((0.0, 0.0), 0.9, [true, true, false], true, &[], &one, 0, &[]), vec![('E', 1)]);
        // low on health: no dash in
        assert_eq!(samira_plan((0.0, 0.0), 0.45, [true, true, false], false, &[], &one, 0, &[]), vec![('Q', 1)]);
        // three champions around the target: no dash into them
        let crowd = [u(1, 40_000.0, 0.0, 0.3), u(2, 60_000.0, 0.0, 1.0), u(3, 50_000.0, 20_000.0, 1.0)];
        assert_eq!(samira_plan((0.0, 0.0), 0.9, [false, true, false], false, &[], &crowd, 0, &[]), vec![]);
        // out of E's reach (65000), in Q's (70000)
        assert_eq!(samira_plan((0.0, 0.0), 0.9, [true, true, true], false, &[], &[u(1, 65_000.0, 0.0, 0.3)], 0, &[]), vec![('Q', 1)]);
        assert_eq!(samira_plan((0.0, 0.0), 0.9, [true, true, true], false, &[], &[], 0, &[]), vec![]);
    }

    #[test]
    fn samira_no_longer_dashes_alone_at_a_healthy_champion() {
        // 「莎米拉无脑乱上」: a full-health tank alone - no E (Q still pokes)
        let tank = [u(1, 40_000.0, 0.0, 1.0)];
        assert_eq!(samira_plan((0.0, 0.0), 1.0, [true, true, false], false, &[], &tank, 0, &[]), vec![('Q', 1)]);
        // an ally already on him (30000 from him): she goes in
        let ally = [u(10, 70_000.0, 0.0, 1.0)];
        assert_eq!(samira_plan((0.0, 0.0), 1.0, [false, true, false], false, &ally, &tank, 0, &[]), vec![('E', 1)]);
        // an ally far away (100000 from him) does not count
        let far = [u(10, -60_000.0, 0.0, 1.0)];
        assert_eq!(samira_plan((0.0, 0.0), 1.0, [false, true, false], false, &far, &tank, 0, &[]), vec![]);
        // two in reach: the weaker one, not the nearer one
        let two = [u(1, 20_000.0, 0.0, 0.45), u(2, 50_000.0, 10_000.0, 0.2)];
        assert_eq!(samira_plan((0.0, 0.0), 1.0, [false, true, false], false, &[], &two, 0, &[]), vec![('E', 2)]);
    }

    #[test]
    fn samira_q_waits_for_a_shot_that_reaches_a_champion() {
        // 「莎弥拉：她的评分永远达不到S级」: her Q went into the minions (slashed them, or the bullet stopped on one)
        let me = (0.0, 0.0);
        let champ = (50_000.0, 0.0);
        assert!(samira_q_reaches(me, champ, &[]), "nothing in the way: the bullet");
        assert!(!samira_q_reaches(me, champ, &[(40_000.0, 3_000.0)]), "a minion on the line stops the bullet");
        assert!(samira_q_reaches(me, champ, &[(40_000.0, 30_000.0)]), "one off the line does not");
        assert!(samira_q_reaches(me, champ, &[(60_000.0, 0.0)]), "nor one behind him");
        assert!(!samira_q_reaches(me, champ, &[(-20_000.0, 0.0)]), "a minion by her makes it a slash, he is out of the cone");
        assert!(samira_q_reaches(me, (30_000.0, 0.0), &[(-20_000.0, 0.0)]), "a slash still reaches him at 30000");
        assert!(samira_q_reaches(me, (20_000.0, 0.0), &[(10_000.0, 0.0)]), "he is close: the slash is his");
        // the plan: Q at the one it reaches, not the nearest
        let two = [u(1, 50_000.0, 0.0, 1.0), u(2, 0.0, 60_000.0, 1.0)];
        let wave = [(40_000.0, 2_000.0)];
        assert_eq!(samira_plan(me, 1.0, [true, false, false], false, &[], &two, 0, &wave), vec![('Q', 2)]);
        assert_eq!(samira_plan(me, 1.0, [true, false, false], false, &[], &two[..1], 0, &wave), vec![]);
    }

    #[test]
    fn samira_dashes_in_to_climb_and_keeps_q_for_after_r() {
        let tank = [u(1, 40_000.0, 0.0, 1.0)];
        // a full-health champion alone: no E below C, E from C on (E and its W are two grades)
        assert_eq!(samira_plan((0.0, 0.0), 1.0, [false, true, false], false, &[], &tank, 2, &[]), vec![]);
        assert_eq!(samira_plan((0.0, 0.0), 1.0, [false, true, false], false, &[], &tank, SAMIRA_E_GRADE, &[]), vec![('E', 1)]);
        // at S with R ready: R, and the Q waits for the climb after it
        assert_eq!(samira_plan((0.0, 0.0), 1.0, [true, false, true], false, &[], &tank, 6, &[]), vec![('R', 1)]);
        assert_eq!(samira_plan((0.0, 0.0), 1.0, [true, false, false], false, &[], &tank, 6, &[]), vec![('Q', 1)]);
    }

    #[test]
    fn held_with_a_range_buff_looks_a_little_past_it() {
        // 「伊芙琳、克格莫、德莱文：他们拒绝攻击敌方英雄」: Evelynn in Shade (24000 + 20000) parked 48-50k from champions
        let reach = hold_reach_with(EVELYNN, 20_000.0);
        assert_eq!(reach, (44_000.0, 54_000.0));
        let look = (reach.0 + STRETCH_LOOK, reach.1 + STRETCH_LOOK);
        let foes = [u(1, 49_000.0, 0.0, 1.0)];
        assert_eq!(poke_target((0.0, 0.0), 0.9, &foes, reach, None), None, "the stretched reach alone misses him");
        assert_eq!(poke_target((0.0, 0.0), 0.9, &foes, look, None), Some(1));
        assert_eq!(poke_target((0.0, 0.0), 0.9, &[u(1, 60_000.0, 0.0, 1.0)], look, None), None, "too far still");
    }

    #[test]
    fn a_held_marksman_trades_in_lane_but_not_under_their_tower() {
        // Draven in lane: the enemy by his own tower (hold_target's tower rule never let him), Draven well out of its reach
        let reach = hold_reach("league_draven");
        let foe = [u(1, 50_000.0, 0.0, 0.9)];
        let tower = [(110_000.0, 0.0)];
        assert_eq!(hold_target((0.0, 0.0), 0.9, &[], &foe, &tower, reach, None), None, "the old rule");
        assert_eq!(ranged_poke((0.0, 0.0), 0.9, &foe, &tower, reach, None), Some(1));
        // he himself under their tower: no
        assert_eq!(ranged_poke((40_000.0, 0.0), 0.9, &[u(1, 90_000.0, 0.0, 0.9)], &tower, reach, None), None);
        // out of his own attack range: not his to poke (no walking in)
        assert_eq!(ranged_poke((0.0, 0.0), 0.9, &[u(1, 60_000.0, 0.0, 0.9)], &tower, reach, None), None);
        assert_eq!(ranged_poke((0.0, 0.0), 0.2, &foe, &tower, reach, None), None, "too hurt");
    }

    #[test]
    fn a_held_melee_champion_attacks_only_when_safe() {
        let lane = [u(1, 29_000.0, 0.0, 0.9)];
        // the lane opponent 29k away, she is healthy, no tower, 1 v 1: attack him
        assert_eq!(hold_target((0.0, 0.0), 0.8, &[], &lane, &[], (HOLD_REACH, HOLD_KEEP), None), Some(1));
        // low on health
        assert_eq!(hold_target((0.0, 0.0), 0.4, &[], &lane, &[], (HOLD_REACH, HOLD_KEEP), None), None);
        // he stands under his tower
        assert_eq!(hold_target((0.0, 0.0), 0.8, &[], &lane, &[(90_000.0, 0.0)], (HOLD_REACH, HOLD_KEEP), None), None);
        // two enemy champions round him and she is alone; with an ally by her it is even
        let two = [u(1, 29_000.0, 0.0, 0.9), u(2, 60_000.0, 0.0, 0.9)];
        assert_eq!(hold_target((0.0, 0.0), 0.8, &[], &two, &[], (HOLD_REACH, HOLD_KEEP), None), None);
        assert_eq!(hold_target((0.0, 0.0), 0.8, &[u(9, -10_000.0, 0.0, 1.0)], &two, &[], (HOLD_REACH, HOLD_KEEP), None), Some(1));
        // out of reach (40k); the one she is on is kept up to 45k
        assert_eq!(hold_target((0.0, 0.0), 0.8, &[], &[u(1, 40_000.0, 0.0, 0.9)], &[], (HOLD_REACH, HOLD_KEEP), None), None);
        assert_eq!(hold_target((0.0, 0.0), 0.8, &[], &[u(1, 40_000.0, 0.0, 0.9)], &[], (HOLD_REACH, HOLD_KEEP), Some(1)), Some(1));
        assert_eq!(hold_target((0.0, 0.0), 0.8, &[], &[u(1, 50_000.0, 0.0, 0.9)], &[], (HOLD_REACH, HOLD_KEEP), Some(1)), None);
        // a ranged champion (Draven, 55000): the lane opponent 50k off is in reach, 60k off is not unless she is on him
        let ranged = hold_reach("league_draven");
        assert_eq!(hold_target((0.0, 0.0), 0.8, &[], &[u(1, 50_000.0, 0.0, 0.9)], &[], ranged, None), Some(1));
        assert_eq!(hold_target((0.0, 0.0), 0.8, &[], &[u(1, 60_000.0, 0.0, 0.9)], &[], ranged, None), None);
        assert_eq!(hold_target((0.0, 0.0), 0.8, &[], &[u(1, 60_000.0, 0.0, 0.9)], &[], ranged, Some(1)), Some(1));
        assert_eq!(hold_target((0.0, 0.0), 0.8, &[], &[u(1, 70_000.0, 0.0, 0.9)], &[], ranged, Some(1)), None);
    }

    #[test]
    fn the_ai_holds_her_with_no_order_or_a_walk_to_her_own_spot() {
        assert!(holding(None, (100_000.0, 100_000.0)));
        assert!(holding(Some(InputV1::move_to(101_000, 100_000)), (100_000.0, 100_000.0)));
        assert!(!holding(Some(InputV1::move_to(130_000, 100_000)), (100_000.0, 100_000.0)));
        assert!(!holding(Some(InputV1::action(InputKindV1::Attack, InputTargetV1::target(3))), (100_000.0, 100_000.0)));
    }

    #[test]
    fn kogmaw_paces_his_volleys() {
        let full = [(0.9, false)];
        // a volley open: keep firing whatever is saved
        assert_eq!(kog_pick(true, 0.0, &full), Some((0, "volley open")));
        // nothing saved: no new volley
        assert_eq!(kog_pick(false, 0.7, &[(0.2, true)]), None);
        // one saved: only at a good moment
        assert_eq!(kog_pick(false, 1.0, &full), None);
        assert_eq!(kog_pick(false, 1.0, &[(0.4, false)]), Some((0, "low health")));
        assert_eq!(kog_pick(false, 1.0, &[(0.8, false), (0.9, true)]), Some((1, "in crowd control")));
        assert_eq!(kog_pick(false, 1.0, &[(0.8, false), (0.9, false)]), Some((0, "two or more in reach")));
        // saved up: any target
        assert_eq!(kog_pick(false, KOG_VOLLEYS_MAX, &full), Some((0, "volleys saved up")));
        // nobody the engine takes
        assert_eq!(kog_pick(true, 2.0, &[]), None);
    }

    #[test]
    fn kogmaw_asks_the_lowest_first_within_range() {
        let enemies = [u(1, 50_000.0, 0.0, 0.8), u(2, 120_000.0, 0.0, 0.3), u(3, 140_000.0, 0.0, 0.1), u(4, 10_000.0, 0.0, 0.5)];
        // #3 is lowest but out of range
        assert_eq!(kog_targets((0.0, 0.0), &enemies), vec![2, 4, 1]);
        assert!(kog_targets((0.0, 0.0), &[u(3, 140_000.0, 0.0, 0.1)]).is_empty());
        let many: Vec<Unit> = (0..8).map(|i| u(i, 1_000.0 * i as f64, 0.0, 1.0 - 0.1 * i as f64)).collect();
        assert_eq!(kog_targets((0.0, 0.0), &many).len(), KOG_ASK);
    }

    /// 0.6.5: the marksman the AI neglects. The counter runs only while a champion stands in her range with her attack
    /// ready and the AI is not attacking a champion; one attack order of the AI's own at a champion clears it (Varus,
    /// Jinx: never neglected); past NEGLECT_T she pokes the nearest in her range - never one outside it, not under an
    /// enemy tower, not too hurt, not badly outnumbered.
    #[test]
    fn a_neglected_marksman_pokes_in_her_own_range() {
        // the watched game's Kai'Sa: an enemy in range and her attack ready tick after tick, the AI walking her away
        let mut open = 0;
        for _ in 0..NEGLECT_T {
            open = neglect_ticks(open, true, false);
        }
        assert_eq!(open, NEGLECT_T);
        // out of range: the count waits; an attack order of the AI's own at a champion pays NEGLECT_PAID of it
        assert_eq!(neglect_ticks(open, false, false), NEGLECT_T);
        assert_eq!(neglect_ticks(open, true, true), NEGLECT_T - NEGLECT_PAID);
        assert_eq!(neglect_ticks(7, false, true), 0);
        // it stops at the cap, so a champion the AI starts attacking with leaves after a few of its orders
        let mut full = open;
        for _ in 0..10_000 {
            full = neglect_ticks(full, true, false);
        }
        assert_eq!(full, NEGLECT_CAP);
        let orders = (0..).scan(full, |o, _| { *o = neglect_ticks(*o, true, true); Some(*o) }).position(|o| o < NEGLECT_T).unwrap() + 1;
        assert!(orders <= 4, "{orders} orders of the AI's own to leave");
        // Varus in the watched game: an order of the AI's own every 15 open ticks - never neglected
        let mut varus = 0;
        for k in 0..6_000 {
            varus = neglect_ticks(varus, true, k % 15 == 0);
            assert!(varus < NEGLECT_T);
        }
        // Kai'Sa there: one every 123 open ticks - neglected after 3 s of them, and stays
        let (mut kaisa, mut since) = (0, None);
        for k in 0..2_220 {
            kaisa = neglect_ticks(kaisa, true, k % 123 == 122);
            if kaisa >= NEGLECT_T && since.is_none() {
                since = Some(k);
            }
        }
        assert!(since.is_some_and(|k| k < 400) && kaisa >= NEGLECT_T, "{since:?} {kaisa}");
        let u = |id: usize, x: f64, hp: f64| Unit { id, at: (x, 0.0), hp };
        let far_tower = [(400_000.0, 0.0)];
        let foes = [u(1, 50_000.0, 0.9), u(2, 30_000.0, 0.9), u(3, 58_000.0, 0.2)];
        // the nearest inside her 55000; the one at 58000 is never chased
        assert_eq!(neglect_poke((0.0, 0.0), 0.9, &[], &foes[..2], &far_tower, 55_000.0), Some(2));
        assert_eq!(neglect_poke((0.0, 0.0), 0.9, &[], &foes[2..], &far_tower, 55_000.0), None);
        // one against two she still shoots; one against three she does not; with a friend beside her she does
        assert_eq!(neglect_poke((0.0, 0.0), 0.9, &[], &foes, &far_tower, 55_000.0), None);
        assert_eq!(neglect_poke((0.0, 0.0), 0.9, &[u(9, 10_000.0, 1.0)], &foes, &far_tower, 55_000.0), Some(2));
        // too hurt, or standing under an enemy tower: the AI's retreat stands
        assert_eq!(neglect_poke((0.0, 0.0), 0.25, &[], &foes[..2], &far_tower, 55_000.0), None);
        assert_eq!(neglect_poke((0.0, 0.0), 0.9, &[], &foes[..2], &[(60_000.0, 0.0)], 55_000.0), None);
        // marksmen only: the mages and the melee keep the held rules
        assert!(is_marksman("league_kaisa") && is_marksman("league_draven") && is_marksman("league_varus"));
        assert!(!is_marksman("league_orianna") && !is_marksman("league_nilah") && !is_marksman("league_garen"));
    }

    #[test]
    fn marksmen_match_the_data() {
        // every hero of the main pack whose category is Range and whose attack is ranged, and nothing else
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../league/champion");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&dir).expect("league/champion") {
            let path = entry.unwrap().path();
            if path.extension().and_then(|x| x.to_str()) != Some("data_champion") {
                continue;
            }
            let raw = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
            let raw = raw.trim_start_matches('\u{feff}');
            let id = raw
                .lines()
                .find_map(|l| l.strip_prefix("  \"id\": \""))
                .map(|r| r.trim_end_matches(',').trim_end_matches('"').to_string())
                .expect("id");
            let range = raw.lines().any(|l| l == "  \"category\": \"Range\",");
            if range && attack_range(&id).is_some_and(|r| r > MELEE_RANGE) {
                found.push(id);
            }
        }
        found.sort();
        let mut listed: Vec<String> = MARKSMEN.iter().map(|n| n.to_string()).collect();
        listed.sort();
        assert_eq!(listed, found, "MARKSMEN must list every ranged hero of category Range in league/champion");
    }

    #[test]
    fn attack_ranges_match_the_data() {
        // every hero of the main pack with its attack range, and nothing else: a new hero fails this until it is added to
        // ATTACK_RANGE (the engine's API cannot read an attack range at run time)
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../league/champion");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&dir).expect("league/champion") {
            let path = entry.unwrap().path();
            if path.extension().and_then(|x| x.to_str()) != Some("data_champion") {
                continue;
            }
            let raw = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
            let raw = raw.trim_start_matches('\u{feff}');
            let id = raw
                .lines()
                .find_map(|l| l.strip_prefix("  \"id\": \""))
                .map(|r| r.trim_end_matches(',').trim_end_matches('"').to_string())
                .expect("id");
            let range: u64 = raw
                .lines()
                .skip_while(|l| *l != "  \"attack\": {")
                .skip(1)
                .take_while(|l| !l.starts_with("  }"))
                .find_map(|l| l.strip_prefix("    \"range\": "))
                .map(|r| r.trim_end_matches(',').parse().unwrap())
                .unwrap_or_else(|| panic!("no attack range in {}", path.display()));
            found.push((id, range));
        }
        assert!(found.len() > 100, "read only {} heroes from {}", found.len(), dir.display());
        found.sort();
        let mut listed: Vec<(String, u64)> = ATTACK_RANGE.iter().map(|&(n, r)| (n.to_string(), r)).collect();
        listed.sort();
        assert_eq!(listed, found, "ATTACK_RANGE must list every hero of league/champion with its attack range");
    }

    #[test]
    fn every_league_champion_is_held_within_its_reach() {
        for name in ["league_garen", "league_malphite", "league_rakan", "league_senna", "league_draven", "league_karma", CAMILLE] {
            assert!(is_holder(name), "{name}");
        }
        for name in ["priest", "monk", "league_nobody"] {
            assert!(!is_holder(name), "{name}");
        }
        // the ranged (and a stretched melee) wait half as long before they count as held
        assert_eq!(hold_waits("league_draven", false), (HOLD_STILL_RANGED, HOLD_WALKING_RANGED));
        assert_eq!(hold_waits("league_kogmaw", false), (HOLD_STILL_RANGED, HOLD_WALKING_RANGED));
        assert_eq!(hold_waits("league_garen", false), (HOLD_STILL, HOLD_WALKING));
        assert_eq!(hold_waits("league_kayle", true), (HOLD_STILL_RANGED, HOLD_WALKING_RANGED));
        // melee step up to HOLD_REACH; the ranged shoot from where they stand, within their own attack range
        assert_eq!(hold_reach("league_garen"), (HOLD_REACH, HOLD_KEEP));
        assert_eq!(hold_reach("league_draven"), (55_000.0, 65_000.0));
        assert_eq!(hold_reach("league_rakan"), (40_000.0, 50_000.0));
        assert_eq!(hold_reach("league_jinx"), (64_500.0, 74_500.0));
        assert_eq!(hold_reach("monk"), (HOLD_REACH, HOLD_KEEP));
    }
    #[test]
    fn a_walk_counts_unless_it_clearly_backs_off() {
        let (me, him) = ((0.0, 0.0), (30_000.0, 0.0));
        assert!(!walking_away(me, (40_000.0, 0.0), him)); // at him
        assert!(!walking_away(me, (0.0, 20_000.0), him)); // alongside: 36k from him, within 30k + HOLD_AWAY
        assert!(!walking_away(me, (-5_000.0, 0.0), him)); // a short step back
        assert!(walking_away(me, (-20_000.0, 0.0), him)); // backing off
        assert!(walking_away(me, (-15_000.0, -15_000.0), him)); // backing off on a slant
    }

    /// A scene at the origin: he is #100 with `hp`.
    fn scene<'a>(hp: f64, allies: &'a [Unit], enemies: &'a [Unit], towers: &'a [(f64, f64)], held: &'a [usize]) -> Scene<'a> {
        Scene { me: (0.0, 0.0), id: 100, hp, allies, enemies, towers, held }
    }

    #[test]
    fn engage_picks_the_lowest_safe_target_in_range() {
        // #1 and #2 on either side of him (70k apart: each alone); #3 is out of W's range
        let foes = [u(1, 30_000.0, 0.0, 0.9), u(2, -40_000.0, 0.0, 0.5), u(3, 70_000.0, 0.0, 0.1)];
        // #2 is lower than #1
        assert_eq!(engage_targets(&scene(0.8, &[], &foes[..2], &[], &[]), KATARINA_W_RANGE), vec![2, 1]);
        assert_eq!(engage_targets(&scene(0.8, &[], &[foes[2]], &[], &[]), KATARINA_W_RANGE), Vec::<usize>::new());
        // too hurt to go in
        assert!(engage_targets(&scene(0.3, &[], &foes, &[], &[]), KATARINA_W_RANGE).is_empty());
        // under his tower only when nearly dead
        let tower = [(40_000.0, 50_000.0)];
        assert_eq!(engage_targets(&scene(0.8, &[], &[u(2, 40_000.0, 0.0, 0.5)], &tower, &[]), KATARINA_W_RANGE), Vec::<usize>::new());
        assert_eq!(engage_targets(&scene(0.8, &[], &[u(2, 40_000.0, 0.0, 0.2)], &tower, &[]), KATARINA_W_RANGE), vec![2]);
        // two of them together against him alone: no; with an ally by him: yes
        let pair = [u(1, 40_000.0, 0.0, 0.6), u(2, 45_000.0, 10_000.0, 0.7)];
        assert!(engage_targets(&scene(0.8, &[], &pair, &[], &[]), KATARINA_W_RANGE).is_empty());
        assert_eq!(engage_targets(&scene(0.8, &[u(9, 5_000.0, 0.0, 1.0)], &pair, &[], &[]), KATARINA_W_RANGE), vec![1, 2]);
    }

    #[test]
    fn katarina_spins_on_two_or_a_low_one() {
        let one = [u(1, 20_000.0, 0.0, 0.8)];
        assert!(katarina_r(&scene(0.8, &[], &one, &[], &[])).is_empty()); // one healthy champion
        assert_eq!(katarina_r(&scene(0.8, &[], &[u(1, 20_000.0, 0.0, 0.4)], &[], &[])), vec![1]); // a low one
        let two = [u(1, 20_000.0, 0.0, 0.8), u(2, 45_000.0, 0.0, 0.9)];
        assert_eq!(katarina_r(&scene(0.8, &[], &two, &[], &[])), vec![1]); // #2 in the ring, not in reach
        assert!(katarina_r(&scene(0.2, &[], &two, &[], &[])).is_empty()); // too hurt
        assert!(katarina_r(&scene(0.8, &[], &two, &[(0.0, 60_000.0)], &[])).is_empty()); // she stands under a tower
        assert!(katarina_r(&scene(0.8, &[], &[u(1, 28_000.0, 0.0, 0.3)], &[], &[])).is_empty()); // out of reach
    }

    #[test]
    fn fiddlesticks_drops_on_the_biggest_crowd() {
        let foes = [u(1, 60_000.0, 0.0, 0.9), u(2, 70_000.0, 10_000.0, 0.8), u(3, 30_000.0, -40_000.0, 0.9)];
        // #1 and #2 stand together; #2 is lower
        assert_eq!(fiddle_r(&scene(0.8, &[u(9, 40_000.0, 0.0, 1.0)], &foes, &[], &[])), Some((2, (70_000.0, 10_000.0), 2)));
        // a lone healthy one: no; a lone low one: yes
        assert_eq!(fiddle_r(&scene(0.8, &[], &[foes[2]], &[], &[])), None);
        assert_eq!(fiddle_r(&scene(0.8, &[], &[u(3, 30_000.0, -40_000.0, 0.3)], &[], &[])), Some((3, (30_000.0, -40_000.0), 1)));
        // under their tower, or him too hurt
        assert_eq!(fiddle_r(&scene(0.8, &[], &foes[..2], &[(80_000.0, 40_000.0)], &[])), None);
        assert_eq!(fiddle_r(&scene(0.3, &[], &foes[..2], &[], &[])), None);
        // three there against him alone (and nobody of his there)
        let three = [u(1, 60_000.0, 0.0, 0.9), u(2, 70_000.0, 10_000.0, 0.8), u(4, 75_000.0, -10_000.0, 0.9)];
        assert_eq!(fiddle_r(&scene(0.8, &[], &three, &[], &[])), None);
    }

    #[test]
    fn channels_only_from_safety_on_low_or_fought_targets() {
        let far = [u(1, 120_000.0, 0.0, 0.4), u(2, 100_000.0, 0.0, 0.9)];
        assert_eq!(channel_targets(&scene(0.8, &[], &far, &[], &[]), XERATH_R_REACH), vec![1]);
        // an ally fighting #2 makes it a target too (lowest first)
        let ally = [u(9, 90_000.0, 0.0, 0.7)];
        assert_eq!(channel_targets(&scene(0.8, &ally, &far, &[], &[]), XERATH_R_REACH), vec![1, 2]);
        // an enemy champion close to him: never
        let close = [u(1, 120_000.0, 0.0, 0.4), u(3, 30_000.0, 0.0, 1.0)];
        assert!(channel_targets(&scene(0.8, &[], &close, &[], &[]), XERATH_R_REACH).is_empty());
        // too hurt to stand still; out of reach
        assert!(channel_targets(&scene(0.3, &[], &far, &[], &[]), XERATH_R_REACH).is_empty());
        assert!(channel_targets(&scene(0.8, &[], &[u(1, 150_000.0, 0.0, 0.2)], &[], &[]), JHIN_R_REACH).is_empty());
    }

    #[test]
    fn syndra_bursts_low_held_or_crowded() {
        assert!(syndra_r(&scene(0.8, &[], &[u(1, 50_000.0, 0.0, 0.9)], &[], &[])).is_empty());
        assert_eq!(syndra_r(&scene(0.8, &[], &[u(1, 50_000.0, 0.0, 0.5)], &[], &[])), vec![1]);
        assert_eq!(syndra_r(&scene(0.8, &[], &[u(1, 50_000.0, 0.0, 0.9)], &[], &[1])), vec![1]);
        let two = [u(1, 50_000.0, 0.0, 0.9), u(2, 60_000.0, 0.0, 0.8)];
        assert_eq!(syndra_r(&scene(0.8, &[], &two, &[], &[])), vec![2, 1]);
        assert!(syndra_r(&scene(0.8, &[], &[u(1, 80_000.0, 0.0, 0.1)], &[], &[])).is_empty()); // out of range
    }

    #[test]
    fn janna_heals_when_someone_is_about_to_fall() {
        let foe = [u(1, 30_000.0, 0.0, 1.0)];
        // nobody hurt
        assert!(janna_r(&scene(0.9, &[u(9, 20_000.0, 0.0, 0.8)], &foe, &[], &[])).is_empty());
        // an ally at 30% with the enemy on him: him first, then her
        assert_eq!(janna_r(&scene(0.9, &[u(9, 20_000.0, 0.0, 0.3)], &foe, &[], &[])), vec![9, 100]);
        // she herself at 30%
        assert_eq!(janna_r(&scene(0.3, &[], &foe, &[], &[])), vec![100]);
        // two at half health in a fight
        assert_eq!(janna_r(&scene(0.5, &[u(9, 20_000.0, 0.0, 0.55)], &foe, &[], &[])), vec![100, 9]);
        // the hurt ally is out of her heal; no enemy anywhere near
        assert!(janna_r(&scene(0.9, &[u(9, 50_000.0, 0.0, 0.2)], &foe, &[], &[])).is_empty());
        assert!(janna_r(&scene(0.3, &[], &[u(1, 90_000.0, 0.0, 1.0)], &[], &[])).is_empty());
    }

    #[test]
    fn sona_zilean_and_sivir_wait_for_their_moment() {
        let foe = [u(1, 60_000.0, 0.0, 1.0)];
        assert!(sona_w(&scene(0.9, &[u(9, 30_000.0, 0.0, 0.9)], &foe, &[], &[])).is_empty());
        assert_eq!(sona_w(&scene(0.9, &[u(9, 30_000.0, 0.0, 0.6)], &foe, &[], &[])), vec![1]);
        assert_eq!(sona_w(&scene(0.5, &[], &foe, &[], &[])), vec![1]);
        // Zilean: nobody in contact and nobody low -> nothing; an ally 30k from the enemy -> the slow on him
        assert!(zilean_e(&scene(0.9, &[], &foe, &[], &[])).is_empty());
        assert_eq!(zilean_e(&scene(0.9, &[u(9, 40_000.0, 0.0, 0.9)], &foe, &[], &[])), vec![1]);
        assert_eq!(zilean_e(&scene(0.9, &[], &[u(1, 60_000.0, 0.0, 0.3)], &[], &[])), vec![1]); // chase a low one
        // Sivir: a fresh cast within 60k, the caster first; desperate when low with one close
        let two = [u(1, 30_000.0, 0.0, 1.0), u(2, 55_000.0, 0.0, 1.0)];
        assert!(sivir_e(&scene(0.9, &[], &two, &[], &[]), &[]).is_empty());
        assert_eq!(sivir_e(&scene(0.9, &[], &two, &[], &[]), &[2]), vec![2, 1]);
        assert!(sivir_e(&scene(0.9, &[], &[u(2, 64_000.0, 0.0, 1.0)], &[], &[]), &[2]).is_empty()); // cast too far
        assert_eq!(sivir_e(&scene(0.3, &[], &two, &[], &[]), &[]), vec![1, 2]);
    }

    #[test]
    fn vladimir_clouds_a_low_one_or_two_together() {
        assert!(vladimir_r(&scene(0.8, &[], &[u(1, 40_000.0, 0.0, 0.9)], &[], &[])).is_empty());
        assert_eq!(vladimir_r(&scene(0.8, &[], &[u(1, 40_000.0, 0.0, 0.4)], &[], &[])), vec![1]);
        let two = [u(1, 40_000.0, 0.0, 0.9), u(2, 55_000.0, 10_000.0, 0.8)];
        assert_eq!(vladimir_r(&scene(0.8, &[], &two, &[], &[])), vec![2, 1]); // 18k apart: both in one cloud
        assert!(vladimir_r(&scene(0.8, &[], &[u(1, 65_000.0, 0.0, 0.1)], &[], &[])).is_empty()); // out of range
    }

    #[test]
    fn ryze_flees_low_or_joins_a_far_fight() {
        assert_eq!(ryze_r(&scene(0.3, &[], &[u(1, 40_000.0, 0.0, 1.0)], &[], &[])), Some((1, "low on health")));
        assert_eq!(ryze_r(&scene(0.3, &[], &[u(1, 90_000.0, 0.0, 1.0)], &[], &[])), None);
        let allies = [u(9, 200_000.0, 0.0, 1.0)];
        let fight = [u(1, 230_000.0, 0.0, 1.0)];
        assert_eq!(ryze_r(&scene(0.9, &allies, &fight, &[], &[])), Some((1, "an ally fights far away")));
        assert_eq!(ryze_r(&scene(0.9, &[], &fight, &[], &[])), None);
    }

    #[test]
    fn plan_follows_readiness_and_the_main_packs_marks() {
        let foe = [u(1, 40_000.0, 0.0, 0.5)];
        let s = scene(0.8, &[], &foe, &[], &[]);
        let marks = |kalista_rend| Marks { kalista_rend, fresh: Vec::new() };
        let keys = |v: Vec<Plan>| v.into_iter().map(|p| (p.key, p.slot, p.aim)).collect::<Vec<_>>();
        let all = [true; 4];
        // Zed's W is league_zed_mark's combo hook since 0.6.0: nothing here
        assert!(plan(ZED, &s, all, &marks(false)).is_empty());
        // Kalista's rend only with the spears' mark
        assert!(plan(KALISTA, &s, all, &marks(false)).is_empty());
        assert_eq!(keys(plan(KALISTA, &s, all, &marks(true))), vec![("E", SkillSlotV1::Skill2, Aim::Unit(1))]);
        // Orianna: R before E (E needs a fight: the enemy is 40k from her, within FIGHT_CONTACT)
        assert_eq!(
            keys(plan(ORIANNA, &s, all, &marks(false))),
            vec![("R", SkillSlotV1::Ult, Aim::Unit(1)), ("E", SkillSlotV1::Skill2, Aim::Unit(1))]
        );
        // armed ults press on anyone near; not when the slot is down
        assert_eq!(keys(plan(EVELYNN, &scene(0.8, &[], &[u(1, 40_000.0, 0.0, 1.0)], &[], &[]), all, &marks(false))).len(), 1);
        assert!(plan(KARMA, &s, [true, true, true, false], &marks(false)).is_empty());
        assert_eq!(keys(plan(APHELIOS, &s, all, &marks(false))), vec![("R", SkillSlotV1::Ult, Aim::Unit(1))]);
        // Swain arms the demon on anyone within the slot's range; not beyond it, not with R down
        assert_eq!(keys(plan(SWAIN, &s, all, &marks(false))), vec![("R", SkillSlotV1::Ult, Aim::Unit(1))]);
        assert!(plan(SWAIN, &scene(0.8, &[], &[u(1, 60_000.0, 0.0, 1.0)], &[], &[]), all, &marks(false)).is_empty());
        assert!(plan(SWAIN, &s, [true, true, true, false], &marks(false)).is_empty());
        // Renata arms the takeover the same way, within her slot's 75000
        assert_eq!(keys(plan(RENATA, &s, all, &marks(false))), vec![("R", SkillSlotV1::Ult, Aim::Unit(1))]);
        assert!(plan(RENATA, &scene(0.8, &[], &[u(1, 80_000.0, 0.0, 1.0)], &[], &[]), all, &marks(false)).is_empty());
        assert!(plan(RENATA, &s, [true, true, true, false], &marks(false)).is_empty());
        // Wukong arms the cyclone on anyone within 40000 (the spin needs one within 28000 at an attack); not with R down
        // (still locked at a low level or on cooldown)
        assert_eq!(keys(plan(WUKONG, &s, all, &marks(false))), vec![("R", SkillSlotV1::Ult, Aim::Unit(1))]);
        assert!(plan(WUKONG, &scene(0.8, &[], &[u(1, 50_000.0, 0.0, 1.0)], &[], &[]), all, &marks(false)).is_empty());
        assert!(plan(WUKONG, &s, [true, true, true, false], &marks(false)).is_empty());
        let low = [u(1, 40_000.0, 0.0, 0.4)];
        assert_eq!(keys(plan(VLADIMIR, &scene(0.8, &[], &low, &[], &[]), all, &marks(false))), vec![("R", SkillSlotV1::Ult, Aim::Unit(1))]);
        assert!(plan(VLADIMIR, &s, all, &marks(false)).is_empty()); // one at half health, alone: not yet
        // Fiddlesticks aims at the spot first, then at the unit
        let pair = [u(1, 60_000.0, 0.0, 0.9), u(2, 70_000.0, 10_000.0, 0.8)];
        let f = plan(FIDDLESTICKS, &scene(0.8, &[u(9, 40_000.0, 0.0, 1.0)], &pair, &[], &[]), all, &marks(false));
        assert_eq!(f.iter().map(|p| p.aim).collect::<Vec<_>>(), vec![Aim::Spot((70_000.0, 10_000.0)), Aim::Unit(2)]);
        assert!(f.iter().all(|p| p.dive));
        // 0.5.0: what waits while the AI walks away - the attacks; shields, heals and the escape do not
        let flag = |h: &str, sc: &Scene| plan(h, sc, all, &marks(true)).first().map(|p| p.dive);
        let near = [u(1, 20_000.0, 0.0, 0.4), u(2, 22_000.0, 3_000.0, 0.4)];
        assert_eq!(flag(KATARINA, &scene(0.8, &[], &near, &[], &[])), Some(true));
        for h in [SYNDRA, EVELYNN, APHELIOS, SWAIN, ORIANNA, WUKONG] {
            assert_eq!(flag(h, &scene(0.8, &[], &near, &[], &[])), Some(true), "{h}");
        }
        for h in [KAYLE, KARMA, RENATA, KALISTA] {
            assert_eq!(flag(h, &scene(0.8, &[], &near, &[], &[])), Some(false), "{h}");
        }
        assert_eq!(flag(RYZE, &scene(0.2, &[], &near, &[], &[])), Some(false)); // the escape
        // a hero this list does not know
        assert!(plan("league_garen", &s, all, &marks(true)).is_empty());
    }

    #[test]
    fn a_recall_lasts_until_the_ai_orders_something_else() {
        let ret = Some(InputV1::return_home());
        let walk = Some(InputV1::move_to(1, 2));
        assert!(still_recalling(false, ret));
        // the ticks between its orders: still recalling (0.4.x took them for standing still and attacked)
        assert!(still_recalling(true, None));
        assert!(!still_recalling(false, None));
        assert!(!still_recalling(true, walk));
        assert!(!still_recalling(true, Some(InputV1::action(InputKindV1::Attack, InputTargetV1::target(3)))));
    }

    #[test]
    fn yone_cuts_a_crowd_a_low_one_or_into_a_fight() {
        // a lone healthy champion with nobody of ours on him: not worth the ult
        let lone = [u(1, 50_000.0, 0.0, 1.0)];
        assert!(yone_r(&scene(0.9, &[], &lone, &[], &[])).is_empty());
        // two of them together (an ally by him, so not two against one): the lower of the pair first
        let two = [u(1, 50_000.0, 0.0, 1.0), u(2, 60_000.0, 0.0, 0.9)];
        assert_eq!(yone_r(&scene(0.9, &[u(9, 5_000.0, 0.0, 1.0)], &two, &[], &[])), vec![2, 1]);
        // the same pair with him alone: two against one, no
        assert!(yone_r(&scene(0.9, &[], &two, &[], &[])).is_empty());
        // a low one alone
        assert_eq!(yone_r(&scene(0.9, &[], &[u(1, 50_000.0, 0.0, 0.4)], &[], &[])), vec![1]);
        // an ally on him
        assert_eq!(yone_r(&scene(0.9, &[u(9, 60_000.0, 0.0, 1.0)], &lone, &[], &[])), vec![1]);
        // too far, or Yone hurt
        assert!(yone_r(&scene(0.9, &[], &[u(1, 95_000.0, 0.0, 0.2)], &[], &[])).is_empty());
        assert!(yone_r(&scene(0.3, &[], &[u(1, 50_000.0, 0.0, 0.2)], &[], &[])).is_empty());
        assert_eq!(slots_of(YONE), &[P_R]);
        assert!(!is_armed_ult(YONE));
    }

    #[test]
    fn yone_r_range_is_the_slot_range() {
        let src = include_str!("../../../league/champion/league_yone.data_champion");
        let ult = &src[src.find("\"action_name\": \"ult\"").expect("ult")..];
        assert!(ult[..600].contains(&format!("\"range\": {}", YONE_R_RANGE as u64)));
    }

    #[test]
    fn each_pressed_hero_watches_its_slots() {
        assert!(slots_of(ZED).is_empty(), "Zed's W is league_zed_mark's combo hook");
        assert_eq!(slots_of(ORIANNA).len(), 2);
        assert_eq!(slots_of(KATARINA).iter().map(|p| p.slot).collect::<Vec<_>>(), vec![SkillSlotV1::Ult, SkillSlotV1::Skill2]);
        for h in [SAMIRA, TF, KOGMAW, JANNA, SYNDRA, XERATH, KAYLE, JHIN, KARMA, EVELYNN, FIDDLESTICKS, RYZE, APHELIOS, VLADIMIR, SWAIN, RENATA, WUKONG, YONE] {
            assert_eq!(slots_of(h), &[P_R], "{h}");
        }
        for h in [CAMILLE, GWEN, VIEGO, SIVIR, ZILEAN, KALISTA] {
            assert_eq!(slots_of(h), &[P_E2], "{h}");
        }
        assert!(slots_of("league_garen").is_empty());
        assert!(is_armed_ult(KAYLE) && is_armed_ult(APHELIOS) && is_armed_ult(SWAIN) && is_armed_ult(RENATA) && is_armed_ult(WUKONG) && !is_armed_ult(JANNA) && !is_armed_ult(VLADIMIR));
    }

    #[test]
    fn armed_ults_the_hook_does_not_press_are_watched_only() {
        // 0.6.1: Rell, Lulu, Tryndamere's refunds (fixed 11-05) had no R ARMED line - their R slot was never watched
        for h in [RELL, LULU, TRYNDAMERE] {
            assert!(is_armed_ult(h), "{h}");
            assert!(slots_of(h).is_empty(), "{h}: nothing pressed");
            assert_eq!(watched_slots(h), vec![P_R], "{h}");
            assert!(is_holder(h), "{h}: the hook runs for every main-pack hero");
        }
        // the pressed ones watch what they press, an armed R once
        assert_eq!(watched_slots(ORIANNA), slots_of(ORIANNA).to_vec());
        assert_eq!(watched_slots(KAYLE), vec![P_R]);
        assert_eq!(watched_slots(KATARINA), slots_of(KATARINA).to_vec());
        assert_eq!(watched_slots(SIVIR), vec![P_E2]);
        assert!(watched_slots("league_garen").is_empty());
    }

    #[test]
    fn a_death_ends_the_armed_watch_unread() {
        // every tick while he lives
        assert!(unbroken(Some(139), 19_445, 139, 19_446));
        // dead in between: no think, and he is back as a new entity (2026-10-30: such "refunds" 961-3300 ticks on)
        assert!(!unbroken(Some(139), 19_445, 1214, 21_800));
        // no think for longer than the refund test's margin, the same entity
        assert!(!unbroken(Some(139), 19_445, 139, 19_445 + THINK_GAP + 1));
        assert!(!unbroken(None, 0, 139, 30), "his first think");
    }

    #[test]
    fn a_riding_yuumi_is_no_holder() {
        // 11-08, on screen m=4156: 8 of 10 A ORDERs to Yuumi while she rode ("held 19 ticks, league_rakan 48604 away")
        assert!(holds("league_yuumi", false));
        assert!(!holds("league_yuumi", true));
        assert!(holds("league_garen", false) && !holds("someone_elses_hero", false));
        // the buff league_yuumi puts on her while she rides
        let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../league_yuumi/src/lib.rs")).unwrap();
        assert!(src.contains(&format!("pub const RIDING: &str = \"{YUUMI_RIDE}\";")), "league_yuumi rides on another buff");
    }

    #[test]
    fn only_the_datas_refund_buff_is_a_refund() {
        // the data's refund: a 3-tick buff with ult_cooldown_mult 4900 (Aphelios: 300) cuts the cooldown to about a second
        assert!(refund_seen(2103, 60, 4900));
        assert!(refund_seen(1140, 375, 300));
        // 11-08: Tryndamere's real rage, then his cooldown cut 4 / 12 ticks on with no such buff: no refund
        assert!(!refund_seen(2996, 2496, 0));
        assert!(!refund_seen(2996, 2496, 20), "a little cooldown reduction");
        // no cut beyond the tick's own count
        assert!(!refund_seen(2996, 2995, 4900) && !refund_seen(100, 90, 4900));
        // the smallest refund buff of an armed ult: Aphelios's r_reset
        let kit = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/kit/build_aphelios.py")).unwrap();
        assert!(kit.contains(&format!("\"r_reset\": {REFUND_MULT},")), "Aphelios's r_reset is not {REFUND_MULT}");
    }

    /// The action-level `"range"` of a slot in the main pack's data (four spaces in, like `melee_list_matches_the_data`).
    fn data_range(hero: &str, slot: &str) -> u64 {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../league/champion/{hero}.data_champion"));
        let raw = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let head = format!("  \"{slot}\": {{");
        raw.lines()
            .skip_while(|l| *l != head)
            .skip(1)
            .take_while(|l| !l.starts_with("  }"))
            .find_map(|l| l.strip_prefix("    \"range\": "))
            .map(|r| r.trim_end_matches(',').parse().unwrap())
            .unwrap_or_else(|| panic!("no {slot} range in {}", path.display()))
    }

    #[test]
    fn ranges_and_marks_match_the_data() {
        for (hero, slot, range) in [
            (GWEN, "skill2", GWEN_E_RANGE),
            (VIEGO, "skill2", VIEGO_E_RANGE),
            (KATARINA, "skill2", KATARINA_W_RANGE),
            (ORIANNA, "skill2", ORI_E_RANGE),
            (SIVIR, "skill2", SIVIR_E_RANGE),
            (SONA, "skill2", SONA_W_RANGE),
            (ZILEAN, "skill2", ZILEAN_E_RANGE),
            (KALISTA, "skill2", KALISTA_E_RANGE),
            (JANNA, "ult", JANNA_R_RANGE),
            (SYNDRA, "ult", SYNDRA_R_RANGE),
            (FIDDLESTICKS, "ult", FIDDLE_R_RANGE),
            (VLADIMIR, "ult", VLAD_R_RANGE),
            (SWAIN, "ult", SWAIN_R_NEAR),
            (RENATA, "ult", RENATA_R_NEAR),
        ] {
            assert_eq!(data_range(hero, slot) as f64, range, "{hero} {slot}");
        }
        // the shorter reaches stay inside the slot's range
        for (hero, reach) in [
            (KATARINA, KAT_R_REACH),
            (ORIANNA, ORI_R_NEAR),
            (XERATH, XERATH_R_REACH),
            (JHIN, JHIN_R_REACH),
            (KAYLE, KAYLE_R_NEAR),
            (KARMA, KARMA_R_NEAR),
            (EVELYNN, EVELYNN_R_NEAR),
            (RYZE, TF_REACH),
            (APHELIOS, APHELIOS_R_NEAR),
            (WUKONG, WUKONG_R_NEAR),
        ] {
            assert!(reach <= data_range(hero, "ult") as f64, "{hero}");
        }
        let has = |hero: &str, mark: &str| {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../league/champion/{hero}.data_champion"));
            std::fs::read_to_string(path).unwrap().contains(&format!("\"{mark}\""))
        };
        assert!(has(KALISTA, KALISTA_E_OK) && has(KALISTA, KALISTA_E_CD));
    }
}
