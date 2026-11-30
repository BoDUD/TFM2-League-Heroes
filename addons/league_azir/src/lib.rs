//! 阿兹尔附加包：数据做不到的三件事（用户选的方案 C：「太阳圆盘」做附加包；大招禁军用侧面，朝左朝右按冲锋方向；沙兵
//! 「沙兵没攻击动作 你想办法补吧 不让codex了 还有不面向敌人」）。
//!
//! `mod.override_info` 把主包的阿兹尔换成 `override/` 里的副本（tools/kit/build_azir.py --native）：技能和主包一模一样，只是
//! - 被动挂本包的 `league_azir:disc`（参数在英雄数据的 `passive.params` 里）：**太阳圆盘**（英雄联盟的「恕瑞玛的传承」）。
//!   开局记下我方每座防御塔的位置；每局一次，某座塔倒了、阿兹尔走到它的废墟 `d_near` 内、废墟 `d_range` 内有敌方单位时，
//!   圆盘从沙里升起（`d_rise`、`disc_rise` 画面和声音），立 `d_life` tick：每 `d_per` tick 打 `d_range` 内最近的敌人一下
//!   （先打英雄，没有英雄再打小兵和野怪），`d_dmg` + `d_ap`% 法强的魔法伤害（太阳光束 `d_beam`），每 `s_step` tick 重新盖一次
//!   圆盘和脚下光环的画面。圆盘不跟着阿兹尔死，立满时间才消失。
//! - 大招的禁军墙出墙那一刻调本包的 `league_azir:r_wall`（拿到大招的目标）：数据看不到墙往哪边冲，主包的禁军永远朝右；
//!   本包按阿兹尔到目标的方向算出墙的路线，在数据那道墙每一跳停下的地方、停下的那个 tick（`r_len` 分 `r_stamps` 跳，速度
//!   `r_speed`）盖上朝冲锋方向的禁军（朝右 `r_guards_a/b`，朝左 `r_guards_la/lb`，两步轮流）和脚下的沙尘。伤害还是数据那道墙的
//!   （推人见 v1.5）。
//! - v1.4（用户 2026-10-28：「沙皇推开别人后 别人马上就回到那位置」「反推也推不回去」「退完后沙兵秒消失和lol不一样 不卡住位置」）：
//!   **墙立住**：数据那道墙冲到头就没了，被推开的人 0.3 秒就走回来。本包让墙在最后一跳停下的地方再立 `r_hold` tick（英雄联盟
//!   3 秒），横向 `r_half` 宽，禁军一直站着；敌方英雄走不过去（走进墙里就放回他那一边的墙面外，`entity_set_pos`），正在被推、
//!   在冲刺的不挡。**反推绕对方向**：数据的 RushMoveToBack 是冲到目标「背对他自己」的那边，E 冲过了头或从侧面冲上去时墙就推歪、
//!   推反（日志：21 次反推 7 次推向敌方）；副本改调本包的 `league_azir:r_behind`：冲到目标背对他的队伍（`HOME_R` 内的我方英雄，
//!   没有就最近的我方塔）`r_behind` 远的地方，墙从那里把人推回他的队伍。
//! - v1.5（用户 2026-10-29：「压根推不走人也推不回来人」）：**墙把打中的人带到墙外**。数据的击退从被打中的地方推
//!   `r_kb_speed` x `r_kb`（0 到 54000），墙却冲 `r_len`（60000）才立住：经典模拟器里 24 次打中英雄有 12 次停在立住的墙前面
//!   （阿兹尔这边），正推的人就站在墙这边直接走回来，反推的人落在墙线上、被墙放回哪边全看运气。副本把击退换成本包的
//!   `league_azir:r_carry`：墙打中谁，就用强制位移把他带到墙停下的地方再往外 `WALL_THICK` + `CARRY_PAST`（横向不动），
//!   墙立住时刚好到，之后墙挡着他回不来（正推：推离阿兹尔；反推：推进阿兹尔的队伍里）；免疫控制的不带。**反推的冲刺不再冲过头**：
//!   强制位移走的是「速度 x tick」，原来要冲 10770 实际冲了 16000，现在按距离算速度。日志：屏幕上那场的 `WALL` / `CARRY` /
//!   `WALL DOWN` / `BEHIND` 每条都记（预模拟照旧限条数），`WALL DOWN` 写出被带走的英雄最后在墙的哪边。
//! - v1.6（用户 2026-10-29：「沙皇的大还是有问题啊 看日志」）：v1.5 装进游戏后两场 104 道墙，日志里 `CARRY` 一条都没有、
//!   `WALL DOWN` 全是 `carried []`：`r_carry` 一次都没被调到，而击退已经换掉了，墙就一个人都没推动。v1.5 还把 `r_wall`
//!   挪到了墙的最前面（之前一直在最后，那时墙打人、推人都是好的），这两处哪一处让它没调到，日志分不出来。现在不靠它：
//!   **本包自己扫墙的路线**（他的被动每 tick 算一遍：圆心和数据那道墙一样从他站的地方每 tick `r_speed` 走，半径 `r_w`），
//!   扫到的敌方单位 `SWEEP_LAG`（2）tick 后带到墙外（`sweep`；先让数据那道墙打中他，伤害在它身上）；`r_wall` 放回最后；`r_carry` 还留着当第二条路，一道墙只带一次（`take`）。
//!   日志的 `CARRY` 写出是哪条路带的（`by the sweep` / `by the wall's hit`），`WALL DOWN` 写出带走了几个单位。
//! - **沙兵从侧面画，朝敌人，出手时刺**：数据分不出左右，主包的沙兵正面朝镜头、刺的时候不动。副本里每个槽位的沙兵升起、
//!   每个检查点、每次刺都调本包的 `rise_<槽>` / `sold_<槽>` / `stab_<槽>`（拿到沙兵站的地方、被刺的单位）；本包自己画：
//!   升起放侧面的 `ss_rise`，之后每 `ss_stand` tick 盖一次站着的 `ss_stand`，朝它 `FACE_R` 内最近的敌人（先英雄）；
//!   刺过以后下一次改放 `ss_stab`（`ss_stab` tick），朝被刺的那个。每个槽位按 `SLOT_AT` 错开一点（三个站一处时分得开）。
//!   狂沙猛攻把沙兵挪走时新的升起换一条盖章链，旧的那条自己停；检查点不来了（沙兵到时间、换代）就不再盖。
//!   谁放的都画（佛耶戈附身阿兹尔时也一样），不靠被动。
//! - v1.7（用户 2026-10-30：「沙皇和召唤的士兵之间没连接线 LOL是有的」）：**他和沙兵之间连一条流沙线**。英雄联盟从阿兹尔到
//!   牵引半径内（Arise! 的 TETHER RADIUS 660，V7.19 起的指挥距离）的每个沙兵拉一道流沙光束（Azir_Base_W_SoldierIndicator）。
//!   被动每 tick 给每个站着的沙兵（升起完、盖章链还接着）放一段投射物画面 `tether_<像素>`，从他到沙兵画的地方：两头都抬高
//!   `TETHER_LIFT`、各往里收 `TETHER_INSET`（身体盖住两头），游戏把图转向它飞的方向；离得超过 `TETHER_R`（660 x 100）不连。
//!   沙粒每 `FLOW_T` tick 朝沙兵挪一像素。图是本包自己的 `effects/league_azir_tether`（tools/art/fx_azir_tether.py），主包不动。
//!   线靠被动画：沙兵只有阿兹尔自己放（佛耶戈附身用的是五套通用招式，召不出沙兵）。
//! - 0.2.0（用户 2026-11-04：「召唤的小兵和阿兹尔之间还是没有连接线」「和英雄不一样的话」）：
//!   **线看不见的原因**：投射物在生成的那个 tick 就走第一步（投射物在效果、被动之后才动：经典引擎的画面事件里每个投射物的
//!   `ProjectileSpawnData` 和第一个 `ProjectileMove` 在同一个 tick），`Linear` 的走到头的那一 tick 就删掉（同一份记录：每个都在
//!   最后一步的 tick 删）；0.1.7 的每一段以每 tick 1000 飞 1000，生成、走完、删掉都在一个 tick 里，屏幕在同一帧收到生成、移动、
//!   删除，什么都没画（剑魔 W「活了 0 tick」的锁链也从来没人看见；游戏里看得见的投射物都活过一个 tick）。现在每段飞
//!   `TETHER_MOVES`（2）步、每步 `TETHER_STEP`（500）：从画的地方往回半步出发，第一步落到画的地方，这一 tick 结束时还在飞，
//!   下一 tick 才到头（那时下一段已经接上）。被动每 tick 先看上一 tick 的几段还在不在（`TETHER LIVE` / `TETHER DIED`）。
//!   **英雄联盟的 660**：牵引半径（`SoldierDeactivationRange` 660）外的沙兵不攻击、过一会儿塌掉。数据的刺击先问他在不在刺击区
//!   中心 `s_tie` 内（从投射物量、再加他的半径：66000），本包按同一个距离连线；离开超过 `CRUMBLE_T` tick 的沙兵塌成一堆沙
//!   （`s_spawn`），他身上挂 `league_azir_x<槽>`，数据不再让它刺、不让狂沙猛攻挪它、流沙移形不把它算作沙兵，这个槽位下一个
//!   沙兵升起时数据摘掉。英雄联盟的沙兵在敌方塔的射程里老得快一倍：本包在塔下按两倍算，提前到 `s_life` 就塌。墙立 5 秒
//!   （`r_hold` 300，英雄联盟 V10.1 起 5 秒）。太阳圆盘改成英雄联盟的 90 秒冷却（`d_cd`），敌方基地外倒下的敌方塔也能立。
//! - 0.2.3（2026-11-08 夜里的日志）：升起中的沙兵在他够不着的地方也挂 `league_azir_o<槽>`（狂沙猛攻刚挪过去、还在升起的一组
//!   照样刺了：`STAB CHECK FAILED` 19 次）；他死时留下的圆盘按（模拟、玩家）记，复活后的新身体拿得回来（`DISC BACK`）；
//!   死后的脉冲每次死亡只记开始、结束两行（`PULSE START` / `PULSE END`，带次数），沙兵盖章、流沙线只记前几条和 10、20、50、100……条。
//! - 0.2.4（用户 2026-11-11：「沙皇R的大招推起来像是有三排士兵」）：**禁军站成一排**。一张禁军图里是前后错开的三个兵（rig_azir.py
//!   `GUARDS`：沿冲锋方向错 6 像素、纵深错 14 像素，只照朝右冲画），立着的墙又在横向 ±`STAND_SPREAD`（18 像素）各盖一张：横着冲时
//!   九个兵的盾牌错成三列，竖着冲时是三乘三的方阵，一张图本身也是前后三个。现在主包的禁军图多了单个禁军的帧
//!   （`one_<r|l>_<a|b>`），副本登记成 `r_one_*` 画面；每一跳和立着的墙都是 `GUARD_COUNT`（7，英雄联盟 R 二级的人数）个单个的
//!   禁军，站在过墙中点、垂直于冲锋方向的一条线上，横向排满墙宽（`r_half` 两边，和挡人的宽度一样），后面的先画（`guard_line`）。
//!   副本里没有这几个画面（存档里留着的旧副本）就照旧盖三个兵一张的图（日志 `OLD COPY`）。
//! - 0.2.5（用户 2026-11-13：「沙皇的反推 好像推不到人 整体检查一下各个推的逻辑」）：**墙一直带到墙外**。日志里墙倒的时候被带走
//!   的英雄大多还在阿兹尔这边几万远，一次都没被墙挡过：强制位移没把他带到墙外，他落在墙这边，墙反倒把他挡在阿兹尔这边。
//!   强制位移会半路停：被别人的控制按住（眩晕、定身、击飞……）、他自己的位移技能把它顶掉。现在墙记着带的每个人
//!   （`Ride`：落点、要走的路），被动每 tick 看一眼（`ride_tick`）：还在位移、被按住就等；走完了还没到墙外那条线就把剩下的路
//!   再推一次（`next_push`），直到到了、推不动了（`PUSH_GAIN`：撞到地形）、往回跑出去很远（闪现、冲刺，不追）、推满
//!   `MAX_PUSHES` 次或者墙倒了。每个人第一次落地记一行 `LANDED`（带了多远、还差多远、身上的韧性、为什么），补推过的
//!   结束时记一行 `RIDE`。
//! - 0.2.6（用户 2026-11-13 晚：「还有沙皇的大招推人没效果」）：**0.2.5 把带人按韧性放长是错的，撤了。** 那一版照「引擎按韧性
//!   缩短每种控制，强制位移也一样」把带人和反推的冲刺都放长了；装进游戏后 70 次带人的 `LANDED` 说明引擎根本不缩短强制位移：
//!   没被打断的带人，实际走的路 / 计划的路正好是 1 / (1 - 韧性)（韧性 10 是 1.13，30 是 1.45，50 是 2.00，65 是 2.84）——
//!   带韧性的人被推过头，韧性高的推出去两三倍远。落点短一截的那三成（韧性 0 的也有）是别的原因（被控住、被顶掉），补推照旧
//!   管它。另外：大招的目标在墙出来之前没了（死了），原来本包直接不记这道墙（没有立着的墙、不带人、没有禁军的画面）；现在
//!   朝反推冲刺时看到他的位置出墙（`LAST_TARGET`，日志 `the target is gone`）。
//! - 0.3.0（用户 2026-11-17：「我们的沙皇是不是不能移动沙兵？」「感觉有些机制还能和英雄联盟里面不一样 没完全还原」，选了三条）：
//!   1. **狂沙猛攻：沙兵真的冲过去**（「Q 沙兵真的冲过去」）。英雄联盟的 Q 是所有沙兵冲到目标点，沿途每个沙兵打中路过的敌人
//!      （魔法伤害、25% 减速 1 秒，每个敌人一次施放只吃一次）。数据只能「换一代」：旧的沙兵在下一个检查点消失、新的在目标处
//!      从沙里升起（像瞬移），而且只在目标是英雄时才动（控制器认不出 Q 打的是谁）。现在副本的技能调本包的
//!      `league_azir:q_go`（有沙兵可动：不放沙浪）/ `q_wave`（没有沙兵、或这条命还没有控制器：照旧放沙浪），记下 Q 打的单位；
//!      控制器把 Q 射程内的每个敌人交给 `league_azir:q_pick`，它在 Q 打的那个（死了就是离它原来位置 `ANCHOR_R` 内最近的敌人）
//!      身上那一次给他挂 1 tick 的 `league_azir_qt`，数据就朝它扔那颗看不见的抛射物——**不管 Q 打的是英雄、小兵还是野怪**。
//!      抛射物出手时 `league_azir:q_fly` 看他身上的 `m<槽>`（这次挪哪几个；`qn`：一个都没有，就在那里召一个），每个要挪的沙兵
//!      `q_travel` tick 内从原地**滑到**落点（`dash_<槽>` 每 `ss_dash` tick 盖一张冲刺的图 `ss_dash_<r|l>`，朝它去的方向），
//!      路上 `q_w`（加单位身体）内的敌人吃 `q_dmg` + `q_ap`% 法强的魔法伤害和 `q_slow`% 减速 `q_slow_t` tick（`q_hit` 画面和声音），
//!      一次施放每个敌人只吃一次，几条路都穿过他也一样。落地时数据的新沙兵调 `rise_<槽>`：冲过来的那个**站着到**（不从沙里升起），
//!      没挪过的新兵（`qn`）照旧升起。落地马上刺（Q → 刺，用户选的连招）只在挪向英雄时（`q_pick` 给他挂 `league_azir_qc` 到落地，
//!      连招照旧；挪向小兵、野怪的不白送一轮刺，英雄联盟的沙兵也只在他普攻时刺）。冲的时候不画旧沙兵、不连线、不算老化和
//!      够不着。不放沙浪的那一下 `AIM_FRESH` tick 内没挪成（控制器没跑、没有能落的单位），被动把 Q 的伤害和减速补在 Q 打的
//!      那个身上（`Q OWED`），Q 不会白放。
//!   2. **刺击刺穿一条线**（「沙兵刺击穿透一条线」）。数据的刺击还是刺它挑的那一个（先英雄）；`stab_<槽>` 拿到被刺的单位后，
//!      本包从沙兵画的位置穿过它拉一条 `s_r` 长（至少到它）的线，线上 `s_line`（加身体）内的**其他**敌人也吃一下 `s_dmg` +
//!      `s_ap`% 法强的魔法伤害（技能类型的伤害：一条线的人不各吃一次普攻的附带效果），每人身上放一个 `s_stab`。被刺的那个只吃数据那一下。
//!   3. 召兵位置和时长（数据，主包一起改）：沙兵在目标附近升起、站 10 秒（`build_azir.py`）。
//!   0.3.0 以前的副本（存档里留着的旧定义，没有 `s_line`）：不穿透、不冲（`lined`）。
//! - 0.3.1（用户 2026-11-20：「改成联盟的」）：**Q 挪过去的沙兵不再重新算 10 秒。** 联盟的沙兵从召出来起就是 10 秒，挪到哪都
//!   不续；以前数据每挪一次就换一代新兵，又是整整 10 秒。现在数据挪的时候不续槽位的 `b<槽>`，挪过去的那个只活到原来的 10 秒
//!   （`build_azir.py` 的 `lives`），快到头、不够冲一次的不挪。本包让冲到的兵接着原来的出生时刻和年龄算（塔下老得快照旧算），
//!   画面也只画到那时候（`life_end`）。日志：`ARRIVES` 写出还剩几 tick，画面到头时记 `ENDS`。
//! - 0.3.3（用户 2026-11-29：「沙皇的太阳圆盘现在会在防御塔没被推掉前就提前释放 小地图大地图都是」）：**圆盘只在真的倒了的塔上
//!   升起。** 以前只认开局记下的编号：那个编号没了、死了就算废墟。可塔的实体会被换掉——峡谷地图把倒了的召唤水晶过 600 秒用新编号
//!   重建，塔复活时游戏造的也是新实体、新编号——立着的新塔就被当成废墟，圆盘在它脚下升起。现在还要那个位置 [`SAME_SPOT`] 内没有
//!   活着的塔（[`standing_at`]），被这条拦下时记一行 `NOT A RUIN`；还活着的塔每 [`TRACK_EVERY`] tick 更新一次位置（开局后挪过塔的
//!   地图，废墟在它倒下的地方）。`DISC RISES` 多写这座塔为什么算倒了：编号还在不在、血量、离废墟最近的活塔多远。
//!
//! 数字从英雄数据的 `passive.params` 来（`make_override.py` 从参数表 P 写进去），本包不另记一份。服务端预模拟和你看的那场各算各的
//! （被动是每个阿兹尔一份；墙的路线只用施放那一刻的位置）。日志：`%APPDATA%\TeamSamoyed\TeamfightManager2\data\league_azir.log`，
//! 每次启动游戏重写。

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

// 写死的技能距离 / 速度在大地图版跟着乘 1.3
use game_places::skill_scale::sk;
use mod_api_stable::*;
use push_rules::{held, toughness};

pub mod combo;

const ID: &str = "league_azir";
/// 附加包自己的版本（mod.mod_info）：编进 league_addons 时 CARGO_PKG_VERSION 是合集的，合集的 build.rs 把每个附加包的
/// mod.mod_info 版本给它（ADDON_VERSION_<id>）。
const VERSION: &str = match option_env!("ADDON_VERSION_league_azir") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
/// The disc_rise tag's length (tools/art/rig_azir.py: four sinking frames of 90 ms and one of 200): its standing stamps
/// start after it.
const RISE_TICKS: usize = 34;
const LOG_FIRST: usize = 30;
const LOG_EVERY: usize = 50;

fn az(x: &str) -> String {
    format!("{ID}_{x}")
}

// ===================== 日志 =====================

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
static COUNTS: LazyLock<Mutex<HashMap<&'static str, usize>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("LEAGUE_AZIR_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        if dir.is_dir() {
            return dir.join("league_azir.log");
        }
    }
    PathBuf::from("league_azir.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

fn wlog(msg: impl AsRef<str>) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // the file stays open (league_olaf_rage's lesson: opening it for every line stalled the simulation thread)
    let mut file = LOG_FILE.lock().unwrap_or_else(|e| e.into_inner());
    if file.is_none() {
        *file = OpenOptions::new().create(true).append(true).open(&*LOG_PATH).ok();
    }
    if let Some(f) = file.as_mut() {
        let _ = f.write_all(format!("{}\n", msg.as_ref()).as_bytes());
    }
}

/// Lets go of the log file: each load starts a fresh one (renamed to .prev.log first), the tests delete it between runs.
fn close_log() {
    *LOG_FILE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// One more of a kind: its count.
fn bump(kind: &'static str) -> usize {
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.entry(kind).or_insert(0);
    *n += 1;
    *n
}

/// The first LOG_FIRST of a kind, then every LOG_EVERY-th: the count, or None (not logged).
fn counted(kind: &'static str) -> Option<usize> {
    let n = bump(kind);
    (n <= LOG_FIRST || n % LOG_EVERY == 0).then_some(n)
}

/// How many of a kind so far this launch (0 for none).
fn count_of(kind: &'static str) -> usize {
    COUNTS.lock().unwrap_or_else(|e| e.into_inner()).get(kind).copied().unwrap_or(0)
}

/// 0.2.3: the lines of a kind that comes by the million (a soldier's stamps, the line's pieces: 1.5 and 5.7 million in the
/// 11-08 launch - every 500th / 5000th was still 3118 / 1136 lines): the first `SPARSE_FIRST`, then 10, 20, 50, 100, 200,
/// 500, ... - each line's number keeps the count.
pub const SPARSE_FIRST: usize = 6;

pub fn sparse(k: usize) -> bool {
    if k <= SPARSE_FIRST {
        return true;
    }
    let mut d: usize = 10;
    loop {
        if k == d || k == 2 * d || k == 5 * d {
            return true;
        }
        if d > k / 10 {
            return false;
        }
        d *= 10;
    }
}

/// Like `counted`, but every one in the match on screen (watched, spectated or replayed): the server's pre-simulations
/// run the same match many times over, the one the user watches is the one to read.
fn tally(sim: &StableSim<'_>, kind: &'static str) -> Option<usize> {
    let on_screen = sim.sim_origin().and_then(|o| SimOriginKindV1::from_code(o.kind)).is_some_and(|k| {
        matches!(k, SimOriginKindV1::ClientMatchView | SimOriginKindV1::ClientSpectate | SimOriginKindV1::ClientReplay)
    });
    let n = bump(kind);
    (on_screen || n <= LOG_FIRST || n % LOG_EVERY == 0).then_some(n)
}

fn head(sim: &StableSim<'_>, id: usize) -> String {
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
    format!("[{kind} m={} s={}] t={} #{id}", m(o.match_id), m(o.set_index), sim.tick())
}

// ===================== 参数 =====================

/// 主包参数表 P 里本包用到的数字（`passive.params`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    /// 太阳圆盘：立多少 tick、隔多少 tick 打一下、打多远、伤害（固定 + 法强百分比）、阿兹尔离废墟多近才立。
    pub d_life: usize,
    pub d_per: usize,
    pub d_range: usize,
    pub d_dmg: usize,
    pub d_ap: usize,
    pub d_near: usize,
    /// 禁军墙：速度、冲多远、分几跳（和数据那道墙一样）。
    pub r_speed: usize,
    pub r_len: usize,
    pub r_stamps: usize,
    /// 圆盘的画面隔多少 tick 重新盖一次（`disc` 那一段的长度）；沙兵的检查点也是这个间隔。
    pub s_step: usize,
    /// 侧面沙兵：站着的一次、升起、刺各多少 tick（`league_azir_soldier_side` 那几段的长度）。
    pub ss_stand: usize,
    pub ss_rise: usize,
    pub ss_stab: usize,
    /// 反推：冲刺速度、冲到目标身后多远。
    pub r_rush: usize,
    pub r_behind: usize,
    /// 墙立住多少 tick、横向半宽。
    pub r_hold: usize,
    pub r_half: usize,
    /// 冲锋的墙（数据那道线）的半径：本包扫墙的路线时用（v1.6）。
    pub r_w: usize,
    /// 0.2.0：沙兵站多少 tick（数据的 `s_life`：落地起刺击区开这么久；本包按它算沙兵在敌方塔下老得多快）。
    pub s_life: usize,
    /// 0.2.0：英雄联盟沙兵现身的牵引半径 660（`SoldierDeactivationRange`）减去他的身体：数据的刺击问「他在不在刺击区中心
    /// `s_tie` 内」（`RandomTarget` 从投射物量，再加他的半径），本包按同一个距离（`s_tie` + 他的半径）决定连不连线、沙兵塌不塌。
    pub s_tie: usize,
    /// 0.2.0：太阳圆盘的冷却（英雄联盟 90 秒），升起后这么多 tick 才能再立一个（原来一局一次）。
    pub d_cd: usize,
    /// 0.3.0：沙兵刺一下的伤害（固定 + 法强百分比，和数据的刺击一样）、够多远（数据刺击区的半径 `s_r`）、刺穿的那条线的
    /// 半宽（`s_line`，再加被刺的单位的身体）。
    pub s_dmg: usize,
    pub s_ap: usize,
    pub s_r: usize,
    pub s_line: usize,
    /// 0.3.0：狂沙猛攻：伤害（固定 + 法强百分比）、沙兵冲过去的路径半宽（`q_w`，再加单位的身体）、减速（百分比、tick）、
    /// 冲过去要多少 tick（数据那颗看不见的抛射物飞多久）。
    pub q_dmg: usize,
    pub q_ap: usize,
    pub q_w: usize,
    pub q_slow: usize,
    pub q_slow_t: usize,
    pub q_travel: usize,
    /// 0.3.0：冲刺的一张图多少 tick（`league_azir_soldier_side` 的 `dash`）：每这么多 tick 盖一张。
    pub ss_dash: usize,
    /// 0.2.0：英雄数据里有没有 `s_tie`。没有就是 0.2.0 以前的数据（生涯存档里留着的旧副本：存档不刷新英雄定义），它的刺击
    /// 不问半径、也不认塌掉的标记：本包就不让沙兵塌（不然看不见的沙兵还在刺），只照半径连线。
    pub tied: bool,
    /// 0.3.0：英雄数据里有没有 `s_line`。没有就是 0.3.0 以前的副本：刺击不穿透（它的平衡是按刺一个人定的），它的狂沙猛攻
    /// 也不调本包（照旧沙浪）。
    pub lined: bool,
}

impl Default for Params {
    fn default() -> Self {
        Self { d_life: 2700, d_per: 60, d_range: 45000, d_dmg: 50, d_ap: 35, d_near: 60000, r_speed: 3000, r_len: 60000,
               r_stamps: 5, s_step: 40, ss_stand: 4, ss_rise: 20, ss_stab: 16, r_rush: 8000, r_behind: 15000,
               r_hold: 300, r_half: 30000, r_w: 20000, s_life: 600, s_tie: 56000, d_cd: 5400, s_dmg: 52, s_ap: 65,
               s_r: 42000, s_line: 5000, q_dmg: 80, q_ap: 44, q_w: 9000, q_slow: 25, q_slow_t: 60, q_travel: 18,
               ss_dash: 2, tied: false, lined: false }
    }
}

/// `{"d_life":2700,...}` -> 参数；缺的键用默认值，认不得的键忽略。
pub fn parse_params(json: &str) -> Params {
    let mut p = Params::default();
    let body = json.trim().trim_start_matches('{').trim_end_matches('}');
    for pair in body.split(',') {
        let Some((k, v)) = pair.split_once(':') else { continue };
        let k = k.trim().trim_matches('"');
        let Ok(v) = v.trim().parse::<usize>() else { continue };
        match k {
            "d_life" => p.d_life = v,
            "d_per" => p.d_per = v.max(1),
            "d_range" => p.d_range = v,
            "d_dmg" => p.d_dmg = v,
            "d_ap" => p.d_ap = v,
            "d_near" => p.d_near = v,
            "r_speed" => p.r_speed = v.max(1),
            "r_len" => p.r_len = v,
            "r_stamps" => p.r_stamps = v.max(1),
            "s_step" => p.s_step = v.max(1),
            "ss_stand" => p.ss_stand = v.max(1),
            "ss_rise" => p.ss_rise = v.max(1),
            "ss_stab" => p.ss_stab = v.max(1),
            "r_rush" => p.r_rush = v.max(1),
            "r_behind" => p.r_behind = v,
            "r_hold" => p.r_hold = v,
            "r_half" => p.r_half = v,
            "r_w" => p.r_w = v,
            "s_life" => p.s_life = v.max(1),
            "s_tie" => {
                p.s_tie = v;
                p.tied = true;
            }
            "d_cd" => p.d_cd = v,
            "s_dmg" => p.s_dmg = v,
            "s_ap" => p.s_ap = v,
            "s_r" => p.s_r = v,
            "s_line" => {
                p.s_line = v;
                p.lined = true;
            }
            "q_dmg" => p.q_dmg = v,
            "q_ap" => p.q_ap = v,
            "q_w" => p.q_w = v,
            "q_slow" => p.q_slow = v,
            "q_slow_t" => p.q_slow_t = v,
            "q_travel" => p.q_travel = v.max(1),
            "ss_dash" => p.ss_dash = v.max(1),
            _ => {}
        }
    }
    p
}

/// Each Azir's params (by entity id: the server's pre-simulation and the match on screen use the same numbers), for the
/// wall's native effect, which has no passive of its own.
static PARAMS: LazyLock<Mutex<HashMap<usize, Params>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn params_of(me: usize) -> Params {
    PARAMS.lock().unwrap_or_else(|e| e.into_inner()).get(&me).copied().unwrap_or_default()
}

// ===================== 计算 =====================

pub fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn at_of(e: &StableEntity<'_, '_>) -> (f64, f64) {
    let (x, y) = e.pos();
    (x as f64, y as f64)
}

fn ux(v: f64) -> u64 {
    v.round().max(0.0) as u64
}

fn pos_input(p: (f64, f64)) -> InputTargetV1 {
    InputTargetV1::pos(ux(p.0), ux(p.1))
}

fn pt(p: (f64, f64)) -> String {
    format!("({:.0},{:.0})", p.0, p.1)
}

/// The disc's damage: d_dmg + d_ap% of his ability power.
pub fn disc_damage(p: &Params, ap: usize) -> usize {
    p.d_dmg + p.d_ap * ap / 100
}

/// The wall's hops: for each of the r_stamps stops, (where it stops, the tick it stops on after the launch). The data's
/// hidden bolts fly r_len * i / r_stamps at r_speed a tick from where he stands toward the target.
pub fn wall_stops(p: &Params, from: (f64, f64), to: (f64, f64)) -> Vec<((f64, f64), usize)> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let d = (dx * dx + dy * dy).sqrt();
    let (ux_, uy_) = if d > 1.0 { (dx / d, dy / d) } else { (1.0, 0.0) };
    (1..=p.r_stamps)
        .map(|i| {
            let s = (p.r_len * i / p.r_stamps) as f64;
            ((from.0 + ux_ * s, from.1 + uy_ * s), ((s / p.r_speed as f64).round() as usize).max(1))
        })
        .collect()
}

/// Which way the guards face: to the right unless the wall runs to the left (a wall straight up or down keeps the side
/// his team charges toward: the blue side's right).
pub fn faces_right(from: (f64, f64), to: (f64, f64), team: usize) -> bool {
    let dx = to.0 - from.0;
    if dx.abs() > 500.0 {
        dx > 0.0
    } else {
        team == 0
    }
}

// ===================== 被动：太阳圆盘 =====================

#[derive(Clone, Copy, Debug)]
struct Up {
    at: (f64, f64),
    until: usize,
    next_shot: usize,
    next_stamp: usize,
}

/// 0.2.0：敌方基地里的塔（离他们水晶这么近）倒了也不能立圆盘（英雄联盟：敌方基地外倒下的塔）。经典地图上水晶两座塔离水晶
/// 约 81000，最近的一座路上的塔约 204000。
pub const BASE_R: f64 = 120_000.0;

/// 0.3.3：记下的塔那里这么近以内还有活着的塔，就没倒（[`standing_at`]）。重建、复活的塔照原来的坐标摆（峡谷地图的召唤水晶
/// 按开局的模板、复活按尸体的位置），两座塔之间远比这远。
pub const SAME_SPOT: f64 = 8_000.0;
/// 0.3.3：每这么多 tick 把记下的、还活着的塔的位置更新一次（[`Disc::track`]）。
pub const TRACK_EVERY: usize = 60;

/// 0.3.3：`at` 那里 [`SAME_SPOT`] 内有没有活着的塔（`standing`：这一刻每座活着的塔的位置）。只认开局的编号时，编号换了的
/// 塔（重建的召唤水晶、复活的塔）立着也算废墟（用户 2026-11-29：「沙皇的太阳圆盘现在会在防御塔没被推掉前就提前释放」）。
pub fn standing_at(at: (f64, f64), standing: &[(f64, f64)]) -> bool {
    standing.iter().any(|s| dist(*s, at) <= SAME_SPOT)
}

/// 每个阿兹尔一份：参数、开局记下的塔（编号、位置、是不是我方的）、下一个圆盘最早哪个 tick 能立、立着的圆盘。
#[derive(Clone, Default)]
struct Disc {
    p: Params,
    towers: Vec<(usize, (f64, f64), bool)>,
    /// 0.2.0: League's 90-second cooldown (d_cd) from a rise, in place of once a game.
    next_ok: usize,
    up: Option<Up>,
    /// This simulation's number (`SIM_TAG`), drawn at his first spawn.
    sim: u64,
}

/// Each simulation's number (0.1.8, the 2026-11-01 review; league_teemo_shrooms' and league_galio's way): his passive
/// draws one at his first spawn and hangs it on him at every spawn. The server runs two presims of a set side by side with
/// the same seed, origin, match, set and entity ids, so the walls and soldiers keyed by those were shared between them (one
/// sim could carry an enemy twice through one wall, the other find him "already carried", or find no wall at all).
static NEXT_SIM: AtomicU64 = AtomicU64::new(1);
pub const SIM_TAG: &str = "league_azir_sim:";

/// The mark on a number borrowed by a caster without his tag (0.2.2): never one of a tagged Azir's own rows (drawn numbers
/// never reach it).
pub const BORROWED: u64 = 1 << 63;

/// The number a caster without his tag goes by: the first of `tags` (the numbers on this simulation's units in their
/// order, 0 for one without) marked [`BORROWED`]; 0 when none has one. The units' order is the same in every run of a
/// match and a number belongs to one simulation, so the row stays that simulation's.
pub fn borrowed(tags: impl IntoIterator<Item = u64>) -> u64 {
    tags.into_iter().find(|&n| n != 0).map_or(0, |n| n | BORROWED)
}

/// The number hung on a unit (0: none).
fn tag_on(e: &StableEntity<'_, '_>) -> u64 {
    (0..e.buff_count()).filter_map(|i| e.buff_at(i))
        .find_map(|b| b.name().strip_prefix(SIM_TAG).and_then(|v| v.parse().ok()))
        .unwrap_or(0)
}

/// The simulation number `id` goes by: the one hung on him; a caster without it (an earlier life's queued stamp - a
/// respawn is a new entity - or another champion casting the copy's skill) borrows the first tagged unit's ([`borrowed`]:
/// 0.2.2; before, 0 - one row (0, id) for every simulation running); 0 when no unit of the simulation has one.
fn sim_no(sim: &StableSim<'_>, id: usize) -> u64 {
    match sim.get_entity(id).map_or(0, |e| tag_on(&e)) {
        0 => borrowed((0..sim.entity_count()).filter_map(|i| sim.entity_at(i)).map(|e| tag_on(&e))),
        n => n,
    }
}

/// The nearest enemy of `team` within r of `at`: champions first, then minions and monsters (never a tower or the nexus):
/// (its id, a champion, where it stands).
fn nearest(sim: &StableSim<'_>, team: usize, at: (f64, f64), r: f64) -> Option<(usize, bool, (f64, f64))> {
    let mut best_c: Option<(f64, usize, (f64, f64))> = None;
    let mut best_u: Option<(f64, usize, (f64, f64))> = None;
    for k in 0..sim.entity_count() {
        let Some(u) = sim.entity_at(k) else { continue };
        if u.team() == team || !u.is_alive() || !u.is_targetable() || u.is_tower() {
            continue;
        }
        if matches!(u.kind(), Some(EntityKindV1::Nexus | EntityKindV1::Tower)) {
            continue;
        }
        let there = at_of(&u);
        let d = dist(there, at);
        if d > r {
            continue;
        }
        let slot = if u.is_champion() { &mut best_c } else { &mut best_u };
        if slot.map_or(true, |(bd, _, _)| d < bd) {
            *slot = Some((d, u.id(), there));
        }
    }
    best_c.map(|(_, id, p)| (id, true, p)).or(best_u.map(|(_, id, p)| (id, false, p)))
}

impl Disc {
    /// The nearest enemy within d_range of the disc: champions first, then minions and monsters (never a tower).
    fn target(&self, sim: &StableSim<'_>, team: usize, at: (f64, f64)) -> Option<(usize, bool)> {
        nearest(sim, team, at, self.p.d_range as f64).map(|(id, champ, _)| (id, champ))
    }

    /// The towers whose ruins can hold a disc (League: an allied or enemy turret destroyed outside the enemy base): every
    /// tower of his, and the enemy's farther than `BASE_R` from their nexus (0.2.0; before, his own only).
    fn snapshot(&mut self, sim: &StableSim<'_>, team: usize) {
        let nexus: Vec<(f64, f64)> = (0..sim.entity_count()).filter_map(|i| sim.entity_at(i))
            .filter(|u| u.team() != team && matches!(u.kind(), Some(EntityKindV1::Nexus)))
            .map(|u| at_of(&u))
            .collect();
        let towers: Vec<(usize, (f64, f64), bool)> = (0..sim.tower_count())
            .filter_map(|k| sim.get_entity(sim.tower_id_at(k)))
            .filter(|t| t.is_alive())
            .map(|t| (t.id(), at_of(&t), t.team() == team))
            .collect();
        self.towers = disc_towers(&towers, &nexus);
    }

    /// A fallen tower (of the snapshot) whose ruin he stands by with an enemy in the disc's reach: where the disc rises,
    /// whether it was his, and why it counts as fallen (for `DISC RISES`). 0.3.3: its id gone or dead is not enough - no
    /// tower may stand there now ([`standing_at`]: a tower rebuilt or revived under a new id); such a spot is logged once
    /// in a while (`NOT A RUIN`).
    fn ruin(&self, sim: &StableSim<'_>, me: usize, team: usize, here: (f64, f64)) -> Option<((f64, f64), bool, String)> {
        let near: Vec<(usize, (f64, f64), bool)> = self.towers.iter().copied()
            .filter(|(id, at, _)| dist(*at, here) <= self.p.d_near as f64 && sim.get_entity(*id).map_or(true, |t| !t.is_alive()))
            .collect();
        if near.is_empty() {
            return None;
        }
        let standing: Vec<(usize, (f64, f64))> = (0..sim.tower_count())
            .filter_map(|k| sim.get_entity(sim.tower_id_at(k)))
            .filter(|t| t.is_alive())
            .map(|t| (t.id(), at_of(&t)))
            .collect();
        let spots: Vec<(f64, f64)> = standing.iter().map(|s| s.1).collect();
        for (id, at, his) in near {
            if standing_at(at, &spots) {
                if let Some(k) = counted("not_a_ruin") {
                    let (by, d) = nearest_tower(&standing, at);
                    wlog(format!("{} NOT A RUIN #{k}: tower #{id} at {} is {}, but tower #{by} stands {d:.0} from it - no disc there",
                                 head(sim, me), pt(at), gone_how(sim, id)));
                }
                continue;
            }
            if self.target(sim, team, at).is_some() {
                let (by, d) = nearest_tower(&standing, at);
                let why = format!("tower #{id} {}, the nearest standing tower #{by} {d:.0} away", gone_how(sim, id));
                return Some((at, his, why));
            }
        }
        None
    }

    /// 0.3.3: the towers he recorded that are alive move with their entity (a map that places its towers after his spawn);
    /// a fallen one stays where it fell.
    fn track(&mut self, sim: &StableSim<'_>) {
        for t in self.towers.iter_mut() {
            if let Some(e) = sim.get_entity(t.0).filter(|e| e.is_alive()) {
                t.1 = at_of(&e);
            }
        }
    }
}

/// 0.3.3: how a recorded tower's id reads now (for the log): gone, or dead with its health.
fn gone_how(sim: &StableSim<'_>, id: usize) -> String {
    match sim.get_entity(id) {
        None => "gone".to_string(),
        Some(e) => format!("dead (hp {})", e.hp().0),
    }
}

/// 0.3.3: the standing tower nearest `at` (id, distance); (usize::MAX, inf) without any.
fn nearest_tower(standing: &[(usize, (f64, f64))], at: (f64, f64)) -> (usize, f64) {
    standing.iter().map(|(id, s)| (*id, dist(*s, at)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((usize::MAX, f64::INFINITY))
}

/// The towers a disc may rise on (`(id, where, his)`): his, and the enemy's outside their base (farther than `BASE_R` from
/// every nexus of theirs; no nexus found: all of theirs).
pub fn disc_towers(towers: &[(usize, (f64, f64), bool)], enemy_nexus: &[(f64, f64)]) -> Vec<(usize, (f64, f64), bool)> {
    towers.iter().copied()
        .filter(|(_, at, his)| *his || enemy_nexus.iter().all(|n| dist(*at, *n) > BASE_R))
        .collect()
}

/// May a disc rise on `tick`: League's cooldown `d_cd` from the last rise (`next_ok`, 0 before the first one).
pub fn disc_ready(next_ok: usize, tick: usize) -> bool {
    tick >= next_ok
}

impl StablePassive for Disc {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        if self.sim == 0 {
            self.sim = NEXT_SIM.fetch_add(1, Ordering::Relaxed);
        }
        let tag = format!("{SIM_TAG}{}", self.sim);
        sim.entity_remove_buff(me, &tag);
        sim.add_buff(me, &BuffV1::named(&tag));
        PARAMS.lock().unwrap_or_else(|e| e.into_inner()).insert(me, self.p);
        let (team, body) = sim.get_entity(me).map_or((0, 0), |e| (e.team(), e.radius()));
        if self.towers.is_empty() {
            self.snapshot(sim, team);
        }
        let his = self.towers.iter().filter(|t| t.2).count();
        let disc = if disc_ready(self.next_ok, sim.tick()) { "ready".to_string() } else { format!("again from tick {}", self.next_ok) };
        let old = if self.p.tied { "" } else {
            "; WARNING: his data has no s_tie (an older copy - the career save's? tools/save/refresh_save_heroes.py): its \
             stabs do not ask his reach, so no soldier crumbles"
        };
        wlog(format!("{} SPAWN: the add-on's Azir (player {player}, team {team}), ruins to raise the disc on: {his} towers of \
                      his, {} of the enemy's outside their base; disc {disc}; soldiers within {} of him command (League's 660: \
                      s_tie {} + his body {body}){old}, {:?}",
                     head(sim, me), self.towers.len() - his, reach_of(&self.p, body), self.p.s_tie, self.p));
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, player: usize, me: usize) {
        let tick = sim.tick();
        let Some(e) = sim.get_entity(me) else { return };
        let team = e.team();
        let here = at_of(&e);
        let alive = e.is_alive();
        let ap = e.stat().magic_power;
        let reach = reach_of(&self.p, e.radius());
        walls_tick(sim, me, team, tick, &self.p);
        q_owed(sim, me, team, tick);
        if alive {
            // 0.2.0: soldiers out of his reach stop (no line; the data's stab asks the same distance) and crumble, and
            // age twice as fast by an enemy tower - only with data that knows (`tied`: an older copy would go on stabbing
            // with a crumbled soldier); then the line to the ones that stand
            if self.p.tied {
                soldiers_tick(sim, me, team, tick, here, reach, &self.p);
            }
            tethers(sim, me, team, tick, here, reach);
        }
        if self.towers.is_empty() && tick < 600 {
            self.snapshot(sim, team);
        }
        if tick % TRACK_EVERY == 0 {
            self.track(sim);
        }
        // 0.2.1: the disc the pulse kept while he was dead comes back to the passive - 0.2.3: kept by his player (a respawn
        // is a new entity: keyed by his body it never came back, 0 `DISC BACK` in the 11-08 logs)
        if let Some(up) = DEAD_DISCS.lock().unwrap_or_else(|e| e.into_inner()).remove(&disc_key(self.sim, player)) {
            if self.up.is_none() {
                self.up = Some(up);
                wlog(format!("{} DISC BACK with him at {}, {} ticks left", head(sim, me), pt(up.at), up.until.saturating_sub(tick)));
            }
        }
        if let Some(mut up) = self.up {
            if tick >= up.until {
                wlog(format!("{} DISC GONE at {}", head(sim, me), pt(up.at)));
                self.up = None;
                return;
            }
            disc_tick(sim, me, team, tick, ap, &self.p, &mut up, false);
            self.up = Some(up);
            return;
        }
        if !disc_ready(self.next_ok, tick) || !alive {
            return;
        }
        if let Some((at, his, why)) = self.ruin(sim, me, team, here) {
            self.next_ok = tick + self.p.d_cd;
            self.up = Some(Up { at, until: tick + self.p.d_life, next_shot: tick + RISE_TICKS, next_stamp: tick + RISE_TICKS });
            sim.play_view_effect(&az("d_rise"), me, &pos_input(at), 0, 0, 0);
            sim.play_view_effect(&az("disc_rise"), me, &pos_input(at), 0, 0, 0);
            sim.play_sfx(&az("d_rise"), me, &pos_input(at));
            wlog(format!("{} DISC RISES on {} ruin at {} ({:.0} from him; {why}), {} ticks; the next one from tick {}",
                         head(sim, me), if his { "his" } else { "the enemy's" }, pt(at), dist(at, here), self.p.d_life,
                         self.next_ok));
        }
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, player: usize) {
        // the disc stands on (League's does); its cooldown (`next_ok`) is the game's. 0.2.1: a dead champion's passive hooks
        // do not run, so the disc and a standing wall froze till his respawn (11-04 logs: DISC GONE at his SPAWN, walls
        // #8 / #16 without WALL DOWN): a queued native effect (`Pulse`) takes them over tick by tick while he is dead, and
        // on_update takes the disc back when he lives.
        let Some(me) = sim.get_player(player).and_then(|p| p.champion()).map(|e| e.id()) else { return };
        let key = wall_key(sim, me);
        let walls = WALLS.lock().unwrap_or_else(|e| e.into_inner()).get(&key).map_or(0, |w| w.len());
        if self.up.is_none() && walls == 0 {
            return;
        }
        let tick = sim.tick();
        let disc = self.up.map(|up| format!("the disc at {} ({} ticks left)", pt(up.at), up.until.saturating_sub(tick)));
        let queued = pulse(sim, me);
        if queued {
            // the pulse drives it from DEAD_DISCS; refused, it stays with the passive and freezes as before. 0.2.3: kept by
            // (simulation, player), so his next life takes it back
            let dk = disc_key(self.sim, player);
            if let Some(up) = self.up.take() {
                DEAD_DISCS.lock().unwrap_or_else(|e| e.into_inner()).insert(dk, up);
            }
            // this death's pulse (its START / END lines); runs of this simulation that stopped without an end go
            let mut runs = PULSES.lock().unwrap_or_else(|e| e.into_inner());
            prune_runs(&mut runs, key.0, tick);
            runs.insert(key, PulseRun { disc: dk, died: tick, last: tick, n: 0, told: None });
        }
        if let Some(k) = tally(sim, "dead") {
            wlog(format!("{} DEAD #{k}: {}{}{} - the pulse {}", head(sim, me), disc.clone().unwrap_or_default(),
                         if disc.is_some() && walls > 0 { " and " } else { "" },
                         if walls > 0 { format!("{walls} standing walls") } else { String::new() },
                         if queued { "keeps them running" } else { "was REFUSED (queue_effect): they freeze till he respawns" }));
        }
    }
}

/// The disc's key while he is dead: (the simulation's number `SIM_TAG`, his player).
pub type DiscKey = (u64, usize);

pub fn disc_key(sim_no: u64, player: usize) -> DiscKey {
    (sim_no, player)
}

/// 0.2.1: the disc he left standing when he died (the passive's on_update stops with him; [`Pulse`] drives it). 0.2.3: by
/// (sim, his player) - 0.2.1-0.2.2 keyed it by (sim, his body), and a respawn is a new entity: his next life never found
/// it (no `DISC BACK` in the 11-08 logs; the pulse drove it on the corpse to its end, 183 `DISC GONE ... (he is dead)`).
static DEAD_DISCS: LazyLock<Mutex<HashMap<DiscKey, Up>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// 0.2.3: one death's pulse, by (simulation, his body) like his walls: whose disc it drives (`disc`), the tick he died,
/// its last pulse's tick, how many pulses so far, and the number of its START line (its END line goes with it). 0.2.1 wrote
/// a `PULSE` line per launch-wide count (first 30, then every 50th): 7696 lines of 383300 pulses on 11-08.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PulseRun {
    pub disc: DiscKey,
    pub died: usize,
    pub last: usize,
    pub n: usize,
    pub told: Option<usize>,
}

impl PulseRun {
    /// One more pulse at `tick`: whether it is the run's first (its START line).
    pub fn step(&mut self, tick: usize) -> bool {
        self.n += 1;
        self.last = tick;
        self.n == 1
    }
}

static PULSES: LazyLock<Mutex<HashMap<(u64, usize), PulseRun>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The runs of simulation `no` that stopped without their end (its match over mid-pulse) go at `tick` - a running one
/// pulsed on the tick before; other simulations' runs stay.
pub fn prune_runs(runs: &mut HashMap<(u64, usize), PulseRun>, no: u64, tick: usize) {
    runs.retain(|k, r| k.0 != no || r.last + 2 >= tick);
}

/// A death's pulse is over (0.2.3): its END line (when its START was written) with this death's count and the launch's.
fn end_run(sim: &StableSim<'_>, me: usize, key: WallKey, why: &str) {
    let Some(r) = PULSES.lock().unwrap_or_else(|e| e.into_inner()).remove(&key) else { return };
    if let Some(k) = r.told {
        wlog(format!("{} PULSE END #{k}: {} pulses over {} ticks since his death ({why}); {} pulses in all this launch",
                     head(sim, me), r.n, r.last.saturating_sub(r.died), count_of("pulse")));
    }
}

/// One tick of a standing disc: its picture re-stamped every `s_step`, a shot at the nearest enemy every `d_per`.
#[allow(clippy::too_many_arguments)]
fn disc_tick(sim: &mut StableSim<'_>, me: usize, team: usize, tick: usize, ap: usize, p: &Params, up: &mut Up, dead: bool) {
    if tick >= up.next_stamp {
        sim.play_view_effect(&az("disc"), me, &pos_input(up.at), 0, 0, 0);
        sim.play_view_effect(&az("d_glow"), me, &pos_input(up.at), 0, 0, 0);
        up.next_stamp = tick + p.s_step;
    }
    if tick >= up.next_shot {
        if let Some((t, champ, _)) = nearest(sim, team, up.at, p.d_range as f64) {
            let dmg = disc_damage(p, ap);
            sim.deal_damage_typed(me, t, dmg, DamageTypeV1::Ap, AttackTypeV1::Skill);
            sim.play_view_effect(&az("d_beam"), me, &InputTargetV1::target(t), 0, 0, 0);
            sim.play_sfx(&az("d_beam"), me, &InputTargetV1::target(t));
            if let Some(k) = counted("shot") {
                wlog(format!("{} SHOT #{k} the disc at {} -> #{t} ({}) {dmg} magic{}", head(sim, me), pt(up.at),
                             if champ { "champion" } else { "unit" }, if dead { " (he is dead)" } else { "" }));
            }
        }
        up.next_shot = tick + p.d_per;
    }
}

/// Queues the next `Pulse` a tick on (while he is dead).
fn pulse(sim: &mut StableSim<'_>, me: usize) -> bool {
    sim.queue_effect(&format!("{ID}:pulse"), AttackTypeV1::Skill, me, &pos_input((0.0, 0.0)), 1)
}

/// 0.2.1: while he is dead, a tick of the disc and the standing walls (queued effects run for a dead caster; his passive
/// does not): queues the next one as long as either stands. The pulse runs on his body (a respawn is a new entity); his
/// next life takes the disc back (0.2.3), the walls stay the pulse's till they fall.
struct Pulse;

impl StableEffectType for Pulse {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, me: usize, _: InputTargetV1) {
        let tick = sim.tick();
        let key = wall_key(sim, me);
        let Some(e) = sim.get_entity(me) else {
            end_run(sim, me, key, "his body is gone");
            return;
        };
        if e.is_alive() {
            end_run(sim, me, key, "he lives");
            return;
        }
        let (team, ap) = (e.team(), e.stat().magic_power);
        let p = params_of(me);
        // 0.2.3: every pulse counted, one line as a death's pulse starts and one as it ends (was: a line by the launch's
        // count, 7696 of them on 11-08); a run on_dead did not set up (none should) drives his walls only
        let all = bump("pulse");
        let (first, run) = {
            let mut runs = PULSES.lock().unwrap_or_else(|e| e.into_inner());
            let r = runs.entry(key).or_insert(PulseRun { disc: disc_key(key.0, usize::MAX), died: tick, last: tick, n: 0,
                                                         told: None });
            (r.step(tick), *r)
        };
        if first {
            if let Some(k) = tally(sim, "pulse run") {
                if let Some(r) = PULSES.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&key) {
                    r.told = Some(k);
                }
                wlog(format!("{} PULSE START #{k}: the disc and the walls run on while he is dead ({} ticks after his death, \
                              pulse #{all} of the launch)", head(sim, me), tick.saturating_sub(run.died)));
            }
        }
        walls_tick(sim, me, team, tick, &p);
        let mut more = WALLS.lock().unwrap_or_else(|e| e.into_inner()).get(&key).is_some_and(|w| !w.is_empty());
        let disc = DEAD_DISCS.lock().unwrap_or_else(|e| e.into_inner()).get(&run.disc).copied();
        if let Some(mut up) = disc {
            if tick >= up.until {
                DEAD_DISCS.lock().unwrap_or_else(|e| e.into_inner()).remove(&run.disc);
                wlog(format!("{} DISC GONE at {} (he is dead)", head(sim, me), pt(up.at)));
            } else {
                disc_tick(sim, me, team, tick, ap, &p, &mut up, true);
                DEAD_DISCS.lock().unwrap_or_else(|e| e.into_inner()).insert(run.disc, up);
                more = true;
            }
        }
        if !more {
            end_run(sim, me, key, "nothing left to run: the disc gone or back with him, the walls down");
        } else if !pulse(sim, me) {
            wlog(format!("{} queue_effect({ID}:pulse) refused", head(sim, me)));
            end_run(sim, me, key, "queue_effect refused");
        }
    }
}

// ===================== 大招：禁军墙朝冲锋方向 =====================

/// R's wall launching (the native copy's `league_azir:r_wall`, the ult's target as input): the guards stamped where and
/// when each of the data's hidden bolts stops, facing the way the wall runs.
struct Wall;

impl StableEffectType for Wall {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, me: usize, input: InputTargetV1) {
        let Some(e) = sim.get_entity(me) else { return };
        let (from, team) = (at_of(&e), e.team());
        let key0 = wall_key(sim, me);
        let to = match InputTargetKindV1::from_code(input.kind) {
            Some(InputTargetKindV1::Target) => match sim.get_entity(input.target_id) {
                Some(t) => at_of(&t),
                // 0.2.6: the target is gone (dead and removed): toward where the dash behind saw it a moment ago
                None => match last_target(key0, sim.tick()) {
                    Some(at) => {
                        if let Some(k) = tally(sim, "target gone") {
                            wlog(format!("{} WALL: the target is gone - toward where it stood, {} #{k}", head(sim, me), pt(at)));
                        }
                        at
                    }
                    None => return,
                },
            },
            Some(InputTargetKindV1::Pos) => (input.x as f64, input.y as f64),
            _ => return,
        };
        let p = params_of(me);
        let right = faces_right(from, to, team);
        let stops = wall_stops(&p, from, to);
        let up = standing(&p, from, to, sim.tick(), right);
        let (up_mid, up_from) = (up.mid, up.from);
        let key = wall_key(sim, me);
        WALLS.lock().unwrap_or_else(|e| e.into_inner()).entry(key).or_default().push(up);
        for (i, (at, delay)) in stops.iter().enumerate() {
            let name = format!("{ID}:stamp_{}{}", if right { "r" } else { "l" }, if (i + 1) % 2 == 1 { "b" } else { "a" });
            if !sim.queue_effect(&name, AttackTypeV1::Skill, me, &pos_input(*at), *delay) {
                wlog(format!("{} queue_effect({name}) refused", head(sim, me)));
            }
        }
        if let Some(k) = tally(sim, "wall") {
            wlog(format!("{} WALL #{k} from {} toward {}: facing {}, {} stops, stands at {} from tick {}; {GUARD_COUNT} guards \
                          a hop in one line across the charge", head(sim, me), pt(from), pt(to),
                         if right { "right" } else { "left" }, stops.len(), pt(up_mid), up_from));
        }
    }
}

// ===================== 大招：禁军墙立住、挡人；反推绕到身后 =====================

/// 墙的厚度的一半：敌方英雄离墙这么近（沿冲锋方向）就算走进墙里，放回他原来那一边的墙面外。
pub const WALL_THICK: f64 = 6_000.0;
/// 立着的墙隔多少 tick 重新盖一次禁军（一跳的画面长度：r_len / r_stamps / r_speed）。
pub const STAND_STEP: usize = 4;
/// 0.2.4 以前立着的墙除了中间那一组禁军，两边各再盖一组，离中间这么远（横向）：三张三个兵一张的图前后错成三排。现在只给
/// 没有单个禁军画面的旧副本用（`stamp_line`）。
pub const STAND_SPREAD: f64 = 18_000.0;
/// 0.2.4：一排禁军几个（英雄联盟 R 二级的 7 个；一级 6、三级 8），一个一个站在垂直于冲锋方向的一条线上（`guard_line`）。
pub const GUARD_COUNT: usize = 7;
/// 反推找「他的队伍」：这么近的我方英雄（不算他自己），没有就最近的我方防御塔。
pub const HOME_R: f64 = 90_000.0;
/// 墙打中的人带到墙停下的地方再往外：墙的厚度一半（`WALL_THICK`）再多这么远（身体落在墙外，不贴着墙）。
pub const CARRY_PAST: f64 = 4_000.0;
/// 带人最快每 tick 这么远（墙快到头时才打中的，赶不上墙立住也不瞬移过去）。
pub const CARRY_MAX_SPEED: usize = 12_000;
/// 本包扫到一个单位后等这么多 tick 再带走：数据那道墙（伤害在它身上）先打中他，带走以后它追不上（它的圆心还比本包算的
/// 偏一点：经典模拟器里飞行物从他身上 5000 外出发）。
pub const SWEEP_LAG: usize = 2;
/// 0.2.5：离墙外那条落点线（沿冲锋方向）不到这么远就算带到了。
pub const LAND_NEAR: f64 = 1_500.0;
/// 0.2.5：补推一次至少要往前带这么远，不然就是地形挡着（强制位移撞墙会停），不再补。
pub const PUSH_GAIN: f64 = 2_000.0;
/// 0.2.5：比墙打中他时离落点还远这么多：他自己闪现、冲刺跑回去了，不追。
pub const RAN_BACK: f64 = 10_000.0;
/// 0.2.5：一个人最多补推几次（韧性每次都截一截，剩下的路一次比一次短）。
pub const MAX_PUSHES: usize = 6;

pub type Pt = (f64, f64);

fn unit(v: Pt) -> Option<Pt> {
    let d = (v.0 * v.0 + v.1 * v.1).sqrt();
    (d > 1.0).then(|| (v.0 / d, v.1 / d))
}

/// 0.2.4：一排禁军站在哪：过 `mid`、垂直于冲锋方向 `dir` 的线上，从 -`half` 到 `half` 均匀 `n` 个；按 y 从小到大排（后面的
/// 先画，前面的盖在上面）。横着冲是一列（x 都一样），竖着冲是一行（y 都一样），斜着冲是一条斜线：从来不前后错开。
pub fn guard_line(mid: Pt, dir: Pt, half: f64, n: usize) -> Vec<Pt> {
    let d = unit(dir).or_else(|| unit((dir.0 * 1e6, dir.1 * 1e6))).unwrap_or((1.0, 0.0));
    let across = (-d.1, d.0);
    let mut out: Vec<Pt> = (0..n.max(1))
        .map(|i| {
            let s = if n <= 1 { 0.0 } else { -half + 2.0 * half * i as f64 / (n - 1) as f64 };
            (mid.0 + across.0 * s, mid.1 + across.1 * s)
        })
        .collect();
    out.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
    out
}

/// 0.2.4：盖一排单个的禁军（`one`，`r_one_a` 之类）在 `guard_line` 上，返回盖了几个；副本里没有单个禁军的画面（游戏不收：
/// 存档里留着的 0.2.4 以前的副本）就照旧盖三个兵一张的 `group`：中间一张，`spread` 不是 0 时横向两边再各一张，返回 0。
#[allow(clippy::too_many_arguments)]
fn stamp_line(sim: &mut StableSim<'_>, me: usize, one: &str, group: &str, mid: Pt, dir: Pt, half: f64, spread: f64) -> usize {
    let mut shown = 0;
    for at in guard_line(mid, dir, half, GUARD_COUNT) {
        if !sim.play_view_effect(&az(one), me, &pos_input(at), 0, 0, 0) {
            break;
        }
        shown += 1;
    }
    if shown == 0 {
        let n = (-dir.1, dir.0);
        let ks: &[f64] = if spread > 0.0 { &[-1.0, 0.0, 1.0] } else { &[0.0] };
        for &k in ks {
            let at = (mid.0 + n.0 * spread * k, mid.1 + n.1 * spread * k);
            sim.play_view_effect(&az(group), me, &pos_input(at), 0, 0, 0);
        }
        if let Some(k) = tally(sim, "old_copy") {
            wlog(format!("{} OLD COPY #{k}: no single guard ({}) in his data - a copy from before 0.2.4 (refresh the save): \
                          the three-guard stamps", head(sim, me), az(one)));
        }
    }
    shown
}

/// 一道墙：冲锋时（从 `start`、`launch` 那个 tick 起，每 tick `speed`，半径 `reach`）和立住时（中点、冲锋方向的单位向量、
/// 从哪个 tick 立到哪个 tick、禁军朝哪边、每个敌方英雄在墙的哪一边：+1 冲锋方向那边、-1 阿兹尔这边、下一次盖禁军的 tick、
/// 挡回来几次）；被墙带着走的单位（到哪个 tick 落地；落地就去掉）、这道墙带过的所有单位（不清空：一道墙只带一次）、被带走的英雄
/// 和没带走的英雄（日志用）。
#[derive(Clone, Debug)]
pub struct Standing {
    pub start: Pt,
    pub launch: usize,
    pub speed: usize,
    pub reach: f64,
    pub mid: Pt,
    pub dir: Pt,
    pub from: usize,
    pub until: usize,
    pub right: bool,
    pub sides: HashMap<usize, f64>,
    pub next_stamp: usize,
    pub held: usize,
    pub carried: HashMap<usize, usize>,
    pub once: Vec<usize>,
    pub pending: HashMap<usize, usize>,
    pub moved: usize,
    pub took: Vec<usize>,
    pub skipped: Vec<usize>,
    /// 0.2.5：正被带着的单位（`ride_tick` 看他们到没到）。
    pub rides: HashMap<usize, Ride>,
}

/// 0.2.5：墙正带着的一个单位：落点、墙打中他时要走的路、上一次推之前还差多远、补推了几次、哪个 tick 打中的、是不是英雄。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ride {
    pub dest: Pt,
    pub planned: f64,
    pub left: f64,
    pub pushes: usize,
    pub since: usize,
    pub champ: bool,
}

/// 0.2.5：带人的强制位移走完了以后怎么办（`next_push`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// 到墙外了。
    Landed,
    /// 还差一段：再推。
    Push,
    /// 补推了也没往前挪（地形挡着）。
    Stuck,
    /// 比墙打中他时离落点还远：自己跑回去了。
    RanBack,
    /// 推满 `MAX_PUSHES` 次了。
    Spent,
}

/// 墙立在哪：数据那道墙最后一跳停下的地方（从他站的地方朝目标 r_len），r_len / r_speed tick 后立住，再立 r_hold tick。
pub fn standing(p: &Params, from: Pt, to: Pt, tick: usize, right: bool) -> Standing {
    let dir = unit((to.0 - from.0, to.1 - from.1)).unwrap_or((1.0, 0.0));
    let len = p.r_len as f64;
    let up = tick + (p.r_len / p.r_speed.max(1)).max(1);
    Standing { start: from, launch: tick, speed: p.r_speed.max(1), reach: p.r_w as f64,
               mid: (from.0 + dir.0 * len, from.1 + dir.1 * len), dir, from: up, until: up + p.r_hold, right,
               sides: HashMap::new(), next_stamp: up, held: 0, carried: HashMap::new(), once: Vec::new(), pending: HashMap::new(), moved: 0,
               took: Vec::new(), skipped: Vec::new(), rides: HashMap::new() }
}

/// 冲锋的墙在 `tick` 的圆心：和数据那道墙一样从 `start` 每 tick `speed` 朝冲锋方向走，冲到立住的地方停下。
pub fn wall_center(w: &Standing, tick: usize) -> Pt {
    let len = dist(w.start, w.mid);
    let gone = (tick.saturating_sub(w.launch) as f64 * w.speed as f64).min(len);
    (w.start.0 + w.dir.0 * gone, w.start.1 + w.dir.1 * gone)
}

/// 冲锋的墙在 `tick` 扫到了站在 `at`、身体半径 `body` 的单位（墙冲锋的那几 tick：`launch` 到立住的 `from`）。
pub fn swept(w: &Standing, tick: usize, at: Pt, body: f64) -> bool {
    tick >= w.launch && tick <= w.from && dist(wall_center(w, tick), at) <= w.reach + body
}

/// 墙带走一个在 `at` 的单位：一道墙只带一次（本包扫到的、数据那道墙打中的，谁先算谁）；记下他到哪个 tick 落地，英雄再记
/// 「在墙那一边」和被带走（日志用）。返回强制位移的计划（`carry_plan`）；带过了、已经在墙外面就是 None。带过的记在 `once`：
/// `carried` 落地就去掉，原来只看它，数据那道墙先带走、落地以后扫墙到期的那一条又带了一次（2026-11-02 复查 11-01 的日志：31 道墙
/// 有 10 道把同一个英雄带了两次，第二次多一个 1 tick 的强制位移、最多挪 6000）。
pub fn take(w: &mut Standing, id: usize, at: Pt, champ: bool, now: usize) -> Option<(Pt, f64, usize, usize)> {
    if w.carried.contains_key(&id) || w.once.contains(&id) {
        return None;
    }
    let plan = carry_plan(w, at, now, w.speed)?;
    w.carried.insert(id, now + plan.2 + 2);
    w.rides.insert(id, Ride { dest: plan.0, planned: plan.1, left: plan.1, pushes: 0, since: now, champ });
    w.once.push(id);
    w.pending.remove(&id);
    w.moved += 1;
    if champ {
        w.sides.insert(id, 1.0);
        w.took.push(id);
    }
    Some(plan)
}

/// 离墙多远（沿冲锋方向；正数在墙的那一边，负数在阿兹尔这边）。
pub fn along(w: &Standing, at: Pt) -> f64 {
    (at.0 - w.mid.0) * w.dir.0 + (at.1 - w.mid.1) * w.dir.1
}

/// 墙在 `now` 打中一个在 `at` 的敌人：把他带到墙停下的地方再往外 `WALL_THICK` + `CARRY_PAST`（横向不动），墙立住时到
/// （至少墙的速度 `wall_speed`，最快 `CARRY_MAX_SPEED`）。返回（落点、距离、tick 数、速度）：强制位移走的是速度 x tick，
/// 所以速度按 tick 数重新算，走的就是这段距离。已经在那外面了就不带。
pub fn carry_plan(w: &Standing, at: Pt, now: usize, wall_speed: usize) -> Option<(Pt, f64, usize, usize)> {
    let len = WALL_THICK + CARRY_PAST - along(w, at);
    if len < 1.0 {
        return None;
    }
    let lo = wall_speed.max(1);
    let left = w.from.saturating_sub(now).max(1) as f64;
    let fast = ((len / left).ceil() as usize).clamp(lo, sk(CARRY_MAX_SPEED).max(lo));
    let ticks = ((len / fast as f64).ceil() as usize).max(1);
    let speed = (len / ticks as f64).ceil() as usize;
    Some(((at.0 + w.dir.0 * len, at.1 + w.dir.1 * len), len, ticks, speed))
}

/// 0.2.5：在 `at` 的单位离墙外那条落点线还差多远（沿冲锋方向；带到了是 0 或负数）。
pub fn ride_left(w: &Standing, at: Pt) -> f64 {
    WALL_THICK + CARRY_PAST - along(w, at)
}

/// 0.2.5：带人的强制位移走完了，他离落点线还差 `left`，上一次推之前差 `before`，墙打中他时差 `planned`，补推过 `pushes` 次。
/// 第一次落地（`pushes` 是 0）就算一步没动也再推一次（宿主没执行那一下）；补推过的没往前挪 `PUSH_GAIN` 就是地形挡着。
pub fn next_push(left: f64, before: f64, planned: f64, pushes: usize) -> Next {
    if left <= LAND_NEAR {
        Next::Landed
    } else if left > planned + sk(RAN_BACK) {
        Next::RanBack
    } else if pushes >= MAX_PUSHES {
        Next::Spent
    } else if pushes > 0 && before - left < PUSH_GAIN {
        Next::Stuck
    } else {
        Next::Push
    }
}

/// 被带走的人落地后在墙的哪一边：到了墙里或墙外就是墙那一边（+1，之后墙挡着他回不来）；离墙还远（被地形挡住）就是
/// 阿兹尔这边（-1，墙不把他瞬移过去）。
pub fn side_after_carry(w: &Standing, at: Pt) -> f64 {
    if along(w, at) >= -WALL_THICK { 1.0 } else { -1.0 }
}

/// 一个敌方英雄在 `pos`，原来在墙的 `side` 边（没记过就按现在的位置算）：返回他这一边，和他走进墙里、穿过墙时要放回的
/// 位置（他那一边的墙面外，横向不动）。墙两头 `half` 以外绕过去不管，那时按他现在在哪边重新记。
pub fn hold(mid: Pt, dir: Pt, half: f64, pos: Pt, side: Option<f64>) -> (f64, Option<Pt>) {
    let (rx, ry) = (pos.0 - mid.0, pos.1 - mid.1);
    let along = rx * dir.0 + ry * dir.1;
    let n = (-dir.1, dir.0);
    let across = rx * n.0 + ry * n.1;
    let now = if along >= 0.0 { 1.0 } else { -1.0 };
    if across.abs() > half {
        return (now, None);
    }
    let s = side.unwrap_or(now);
    if along * s >= WALL_THICK {
        return (s, None);
    }
    let back = (mid.0 + dir.0 * s * WALL_THICK + n.0 * across, mid.1 + dir.1 * s * WALL_THICK + n.1 * across);
    (s, Some(back))
}

/// 反推时他绕到哪：目标身后、背对他的队伍 r_behind 远（`home` 是他的队伍那边的一点；没有就背对他自己，同数据的
/// RushMoveToBack）。
pub fn behind(p: &Params, me: Pt, target: Pt, home: Option<Pt>) -> Pt {
    let away = home.and_then(|h| unit((target.0 - h.0, target.1 - h.1)))
        .or_else(|| unit((target.0 - me.0, target.1 - me.1)))
        .unwrap_or((1.0, 0.0));
    let b = p.r_behind as f64;
    (target.0 + away.0 * b, target.1 + away.1 * b)
}

type WallKey = (u64, usize);

/// 立着的墙，按（这份模拟的编号 `SIM_TAG`、阿兹尔）分开：服务器的两份预演和屏幕上的比赛同时在跑。
static WALLS: LazyLock<Mutex<HashMap<WallKey, Vec<Standing>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn wall_key(sim: &StableSim<'_>, me: usize) -> WallKey {
    (sim_no(sim, me), me)
}

/// 0.2.6：反推冲刺时看到的大招目标的位置（哪个 tick、在哪）：墙出来时目标没了就朝这里出墙。
static LAST_TARGET: LazyLock<Mutex<HashMap<WallKey, (usize, Pt)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
/// 0.2.6：冲刺到出墙隔 10 tick；过了这么久的不算这一次大招的。
pub const LAST_TARGET_T: usize = 30;

fn last_target(key: WallKey, now: usize) -> Option<Pt> {
    let seen = LAST_TARGET.lock().unwrap_or_else(|e| e.into_inner()).get(&key).copied();
    seen.filter(|(t, _)| fresh_target(*t, now)).map(|(_, at)| at)
}

/// 0.2.6：`seen` 那个 tick 记下的目标位置在 `now` 还算这一次大招的。
pub fn fresh_target(seen: usize, now: usize) -> bool {
    now >= seen && now - seen <= LAST_TARGET_T
}

/// 正在被推、在冲刺的人不挡（被墙推过去的那一下、闪现和突进都能过墙，同英雄联盟）。
fn flying(u: &StableEntity<'_, '_>) -> bool {
    (0..u.cc_count()).any(|i| u.cc_at(i).is_some_and(|c| c.kind == CcKindV1::ForceMove.code() || c.kind == CcKindV1::Airborne.code()))
}

fn immune(u: &StableEntity<'_, '_>) -> bool {
    (0..u.buff_count()).filter_map(|i| u.buff_at(i)).any(|b| b.cc_immune)
}



/// 0.2.5（用户 2026-11-13：「沙皇的反推 好像推不到人」）：墙带着的人每 tick 看一眼（他的被动里，墙立着的时候）。还在强制位移、
/// 被按住就等着；走完了还没到墙外那条落点线就把剩下的路再推一次（`next_push`）：别人的控制打断了、他自己的位移技能
/// 顶掉了（韧性截短的那一截 `push_rules` 已经放长补上），原来都落在墙这边，墙再把他挡在阿兹尔这边。到了、推不动、跑回去、推满了、墙倒了就不带了，`carried` 落地，
/// 墙按他现在在哪边挡他。英雄第一次落地记 `LANDED`，补推过的结束时记 `RIDE`。
fn ride_tick(sim: &mut StableSim<'_>, me: usize, w: &mut Standing, tick: usize) {
    let mut ids: Vec<usize> = w.rides.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        let Some(ride) = w.rides.get(&id).copied() else { continue };
        let Some((at, busy, immune_now, tough)) = sim.get_entity(id).filter(|u| u.is_alive())
            .map(|u| (at_of(&u), flying(&u) || held(&u), immune(&u), toughness(&u))) else {
            w.rides.remove(&id);
            continue;
        };
        let down = tick >= w.until;
        if busy && !down {
            // still moving, or held: he lands later
            w.carried.insert(id, tick + 1);
            continue;
        }
        let left = ride_left(w, at);
        let next = next_push(left, ride.left, ride.planned, ride.pushes);
        let push = next == Next::Push && !immune_now && !down;
        if ride.champ && ride.pushes == 0 {
            if let Some(k) = tally(sim, "land") {
                let why = match next {
                    _ if down => "the wall is down: left where he is".to_string(),
                    _ if immune_now && next == Next::Push => "immune to crowd control now: left there".to_string(),
                    Next::Landed => "past the wall".to_string(),
                    Next::Push => format!("pushed on {left:.0}"),
                    Next::RanBack => "ran back (a dash or a flash): left alone".to_string(),
                    Next::Stuck | Next::Spent => "left there".to_string(),
                };
                wlog(format!("{} LANDED #{k} #{id}: carried {:.0} of {:.0} in {} ticks, {left:.0} short of past the wall \
                              (toughness {tough}): {why}", head(sim, me), ride.planned - left, ride.planned,
                             tick.saturating_sub(ride.since)));
            }
        }
        if push {
            let speed = sk(CARRY_MAX_SPEED).max(w.speed);
            let ticks = ((left / speed as f64).ceil() as usize).max(1);
            let speed = (left / ticks as f64).ceil() as usize;
            let dest = (at.0 + w.dir.0 * left, at.1 + w.dir.1 * left);
            shove(sim, id, at, (dest, left, ticks, speed));
            w.rides.insert(id, Ride { left, pushes: ride.pushes + 1, ..ride });
            w.carried.insert(id, tick + ticks + 2);
            continue;
        }
        w.rides.remove(&id);
        w.carried.insert(id, tick);
        if ride.champ && ride.pushes > 0 {
            if let Some(k) = tally(sim, "ride") {
                let why = match next {
                    _ if down => "the wall is down",
                    Next::Landed => "past the wall",
                    Next::Stuck => "no further: the map in the way",
                    Next::RanBack => "ran back",
                    Next::Spent => "pushed as often as it goes",
                    Next::Push => "immune to crowd control now",
                };
                wlog(format!("{} RIDE #{k} #{id}: {why} after {} more push(es), {left:.0} short (toughness {tough})",
                             head(sim, me), ride.pushes));
            }
        }
    }
}

/// 用强制位移把 `id` 带到计划的落点（`carry_plan`：速度 x tick 就是那段距离）。
fn shove(sim: &mut StableSim<'_>, id: usize, at: Pt, (dest, _, ticks, speed): (Pt, f64, usize, usize)) {
    let mut cc = CcV1::of_kind(CcKindV1::ForceMove, ticks as u64);
    cc.dx = (dest.0 - at.0).round() as i64;
    cc.dy = (dest.1 - at.1).round() as i64;
    cc.speed = speed as u64;
    sim.apply_cc(id, &cc);
}

/// 墙冲锋的那几 tick（每 tick，他的被动里）：本包自己扫墙的路线（`swept`，和数据那道墙一样的圆心、半径、速度），扫到的
/// 敌方单位（英雄、小兵、野怪，不算塔）`SWEEP_LAG` tick 后带到墙外（`take`；先让数据那道墙打中他，伤害在它身上）；免疫控制的
/// 不带。不靠数据那道墙打中时调 `r_carry`：0.1.5 只有那一条路，用户 2026-10-29 的两场里一次都没调到（日志 0 条 CARRY），墙就
/// 一个人都没推动。
fn sweep(sim: &mut StableSim<'_>, me: usize, team: usize, tick: usize, w: &mut Standing) {
    let units: Vec<(usize, Pt, bool, bool, f64)> = (0..sim.entity_count()).filter_map(|i| sim.entity_at(i))
        .filter(|u| u.team() != team && u.is_alive() && u.is_targetable() && !u.is_tower())
        .filter(|u| !matches!(u.kind(), Some(EntityKindV1::Nexus | EntityKindV1::Tower)))
        .map(|u| (u.id(), at_of(&u), u.is_champion(), immune(&u), u.radius() as f64))
        .collect();
    for (id, at, champ, immune, body) in units {
        if w.carried.contains_key(&id) || w.once.contains(&id) || w.skipped.contains(&id) {
            continue;
        }
        match w.pending.get(&id) {
            None => {
                if swept(w, tick, at, body) {
                    w.pending.insert(id, tick + SWEEP_LAG);
                }
                continue;
            }
            Some(&due) if tick < due => continue,
            Some(_) => {
                w.pending.remove(&id);
            }
        }
        if immune {
            w.skipped.push(id);
            if champ {
                if let Some(k) = tally(sim, "carry") {
                    wlog(format!("{} CARRY #{k} #{id} at {}: immune to crowd control, not carried (by the sweep)",
                                 head(sim, me), pt(at)));
                }
            }
            continue;
        }
        let from_wall = along(w, at);
        let Some(plan) = take(w, id, at, champ, tick) else { continue };
        shove(sim, id, at, plan);
        if champ {
            if let Some(k) = tally(sim, "carry") {
                wlog(format!("{} CARRY #{k} #{id} at {} ({from_wall:+.0} from the wall) -> {}: {:.0} in {} ticks (by the sweep)",
                             head(sim, me), pt(at), pt(plan.0), plan.1, plan.2));
            }
        }
    }
}

/// 每 tick（他的被动里）：冲锋的墙扫人、带到墙外（`sweep`）；立着的墙盖禁军、挡敌方英雄，到时候撤掉。
fn walls_tick(sim: &mut StableSim<'_>, me: usize, team: usize, tick: usize, p: &Params) {
    let key = wall_key(sim, me);
    let Some(mut walls) = WALLS.lock().unwrap_or_else(|e| e.into_inner()).remove(&key) else { return };
    let half = p.r_half as f64;
    for w in walls.iter_mut() {
        if tick <= w.from + SWEEP_LAG {
            sweep(sim, me, team, tick, w);
        }
        ride_tick(sim, me, w, tick);
        if tick < w.from {
            continue;
        }
        if tick >= w.next_stamp {
            // 0.2.4: one line of single guards across the charge (was three stamps of three: 「三排士兵」)
            let (one, group) = if w.right { ("r_one_a", "r_guards_a") } else { ("r_one_la", "r_guards_la") };
            stamp_line(sim, me, one, group, w.mid, w.dir, half, STAND_SPREAD);
            w.next_stamp = tick + STAND_STEP;
        }
        let foes: Vec<(usize, Pt, bool)> = (0..sim.entity_count()).filter_map(|i| sim.entity_at(i))
            .filter(|u| u.is_champion() && u.is_alive() && u.team() != team)
            .map(|u| (u.id(), at_of(&u), flying(&u)))
            .collect();
        for (id, at, fly) in foes {
            if let Some(&end) = w.carried.get(&id) {
                if tick < end {
                    continue; // the wall is carrying him past it
                }
                w.carried.remove(&id);
                let side = side_after_carry(w, at);
                w.sides.insert(id, side);
            } else if fly {
                w.sides.remove(&id); // landed: its side is wherever it lands
                continue;
            }
            let (side, back) = hold(w.mid, w.dir, half, at, w.sides.get(&id).copied());
            w.sides.insert(id, side);
            if let Some(b) = back {
                sim.entity_set_pos(id, ux(b.0), ux(b.1));
                w.held += 1;
            }
        }
    }
    let (gone, left): (Vec<Standing>, Vec<Standing>) = walls.into_iter().partition(|w| tick >= w.until);
    for w in gone {
        if let Some(k) = tally(sim, "wall_down") {
            // where the champions it carried are now: + past it (on the far side), - on his side
            let took: Vec<String> = w.took.iter()
                .map(|&id| match sim.get_entity(id).filter(|u| u.is_alive()) {
                    Some(u) => format!("#{id} {:+.0}", along(&w, at_of(&u))),
                    None => format!("#{id} dead"),
                })
                .collect();
            wlog(format!("{} WALL DOWN #{k} at {}: held enemy champions back {} time(s); carried {} unit(s), champions [{}]",
                         head(sim, me), pt(w.mid), w.held, w.moved, took.join(", ")));
        }
    }
    if !left.is_empty() {
        WALLS.lock().unwrap_or_else(|e| e.into_inner()).insert(key, left);
    }
}

/// 反推（数据：E 冲到英雄身上后 R，`r_win` 开着）出墙前调本包的 `league_azir:r_behind`（大招的目标）：他冲到目标身后、
/// 背对他的队伍那一边（我方英雄，没有就最近的我方塔），墙就从那边把人推回他的队伍。数据原来的 RushMoveToBack 只是
/// 「冲到目标背后」——背对的是他自己冲来的方向，E 冲过了头或者从侧面冲上去时就推歪、推反（日志：21 次反推 7 次推向
/// 敌方那边）。
struct Behind;

impl StableEffectType for Behind {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, me: usize, input: InputTargetV1) {
        let Some(e) = sim.get_entity(me) else { return };
        let (here, team) = (at_of(&e), e.team());
        let Some(target) = (match InputTargetKindV1::from_code(input.kind) {
            Some(InputTargetKindV1::Target) => sim.get_entity(input.target_id).map(|t| at_of(&t)),
            Some(InputTargetKindV1::Pos) => Some((input.x as f64, input.y as f64)),
            _ => None,
        }) else { return };
        let p = params_of(me);
        let friends: Vec<Pt> = (0..sim.entity_count()).filter_map(|i| sim.entity_at(i))
            .filter(|u| u.is_champion() && u.is_alive() && u.team() == team && u.id() != me)
            .map(|u| at_of(&u))
            .filter(|at| dist(*at, here) <= sk(HOME_R))
            .collect();
        let home = if friends.is_empty() {
            (0..sim.tower_count()).filter_map(|k| sim.get_entity(sim.tower_id_at(k)))
                .filter(|t| t.team() == team && t.is_alive())
                .map(|t| at_of(&t))
                .min_by(|a, b| dist(*a, here).total_cmp(&dist(*b, here)))
        } else {
            let n = friends.len() as f64;
            Some((friends.iter().map(|f| f.0).sum::<f64>() / n, friends.iter().map(|f| f.1).sum::<f64>() / n))
        };
        LAST_TARGET.lock().unwrap_or_else(|e| e.into_inner()).insert(wall_key(sim, me), (sim.tick(), target));
        let spot = behind(&p, here, target, home);
        let (dx, dy) = (spot.0 - here.0, spot.1 - here.1);
        let len = (dx * dx + dy * dy).sqrt();
        // a forced move goes speed x ticks (dx / dy only aim it): the speed from the ticks, or he overshoots (10770 asked,
        // 16000 gone in the log of 2026-10-29)
        let ticks = ((len / p.r_rush.max(1) as f64).ceil() as u64).max(1);
        let mut cc = CcV1::of_kind(CcKindV1::ForceMove, ticks);
        cc.dx = dx.round() as i64;
        cc.dy = dy.round() as i64;
        cc.speed = ((len / ticks as f64).ceil() as u64).max(1);
        sim.apply_cc(me, &cc);
        // 0.3.4：绕到身后挂上标记，被控时 league_dash_cut 停下这一下（用户 2026-11-30：「先做一二层」）
        push_rules::mark_force_dash(sim, me, cc.speed, ticks as usize);
        if let Some(k) = tally(sim, "behind") {
            wlog(format!("{} BEHIND #{k}: from {} round the target at {} to {} ({:.0} in {ticks} ticks), his team {}",
                         head(sim, me), pt(here), pt(target), pt(spot), len,
                         home.map_or("unknown (away from him)".to_string(), |h| format!("at {}", pt(h)))));
        }
    }
}

/// 墙打中一个敌方单位（副本把数据的击退换成了 `league_azir:r_carry`，墙打中的每个敌方单位一次）：和本包自己扫墙的路线
/// （`sweep`）是两条路，谁先算谁（`take`：一道墙只带一次）。0.1.5 只有这一条，游戏里一次都没调到；它调到了、拿到的输入
/// 不是被打中的单位，日志都记一行（`CARRY ... by the wall's hit` / `r_carry got input kind`），看是哪一环断的。
struct Carry;

impl StableEffectType for Carry {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, me: usize, input: InputTargetV1) {
        if InputTargetKindV1::from_code(input.kind) != Some(InputTargetKindV1::Target) {
            if let Some(k) = tally(sim, "carry input") {
                wlog(format!("{} r_carry got input kind {} (not a unit hit): left to the sweep #{k}", head(sim, me), input.kind));
            }
            return;
        }
        let id = input.target_id;
        let (at, champ, immune) = {
            let Some(u) = sim.get_entity(id) else { return };
            if !u.is_alive() || u.is_tower() || matches!(u.kind(), Some(EntityKindV1::Nexus | EntityKindV1::Tower)) {
                return;
            }
            (at_of(&u), u.is_champion(), immune(&u))
        };
        let now = sim.tick();
        let key = wall_key(sim, me);
        let plan = {
            let mut walls = WALLS.lock().unwrap_or_else(|e| e.into_inner());
            match walls.get_mut(&key).and_then(|v| v.last_mut()) {
                None => Err("no wall of his recorded yet: left to the sweep"),
                Some(w) if w.carried.contains_key(&id) || w.once.contains(&id) => Err("already carried by the sweep"),
                Some(w) if immune => {
                    if !w.skipped.contains(&id) {
                        w.skipped.push(id);
                    }
                    Err("immune to crowd control: not carried (the wall stands all the same)")
                }
                Some(w) => {
                    let from_wall = along(w, at);
                    take(w, id, at, champ, now).map(|plan| (plan, from_wall)).ok_or("already past where the wall stops")
                }
            }
        };
        match plan {
            Ok((plan, from_wall)) => {
                shove(sim, id, at, plan);
                if champ {
                    if let Some(k) = tally(sim, "carry") {
                        wlog(format!("{} CARRY #{k} #{id} at {} ({from_wall:+.0} from the wall) -> {}: {:.0} in {} ticks (by the wall's hit)",
                                     head(sim, me), pt(at), pt(plan.0), plan.1, plan.2));
                    }
                }
            }
            Err(why) => {
                if champ {
                    if let Some(k) = tally(sim, "carry") {
                        wlog(format!("{} CARRY #{k} #{id} at {}: {why} (the wall's hit)", head(sim, me), pt(at)));
                    }
                }
            }
        }
    }
}

/// One hop's guards (and the dust at their feet) where the input says: 0.2.4 one line of single guards (`one`) across the
/// charge of his wall that is still charging (`WALLS`, recorded by `league_azir:r_wall` before it queued the hops); the
/// three-guard picture (`view`) for an old copy or when no wall of his is charging.
struct Stamp {
    view: &'static str,
    one: &'static str,
}

impl StableEffectType for Stamp {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, me: usize, input: InputTargetV1) {
        let at = (input.x as f64, input.y as f64);
        let (tick, key) = (sim.tick(), wall_key(sim, me));
        let dir = WALLS.lock().unwrap_or_else(|e| e.into_inner()).get(&key)
            .and_then(|ws| ws.iter().rev().find(|w| tick >= w.launch && tick <= w.from + 1).map(|w| w.dir));
        match dir {
            Some(dir) => {
                stamp_line(sim, me, self.one, self.view, at, dir, params_of(me).r_half as f64, 0.0);
            }
            None => {
                sim.play_view_effect(&az(self.view), me, &input, 0, 0, 0);
            }
        }
        sim.play_view_effect(&az("r_dust"), me, &input, 0, 0, 0);
    }
}

// ===================== 沙兵：侧面，朝最近的敌人，出手时刺 =====================

/// The slots (the data's a, b, c) and where each one's soldier stands off the data's spot, game units (tools/art/
/// rig_azir.py SLOT_AT: three on one spot - after Conquering Sands - stand apart).
const SLOTS: [&str; 3] = ["a", "b", "c"];
const SLOT_AT: [(f64, f64); 3] = [(0.0, 0.0), (-8_000.0, -3_000.0), (8_000.0, 3_000.0)];
/// A soldier turns to the nearest enemy within this of it (its reach, s_r 42000, and a step more).
const FACE_R: f64 = 60_000.0;
/// An enemy less than this to the side is straight above or below it: it keeps facing the way it faced.
const FACE_DX: f64 = 2_000.0;

/// Which way a soldier at `at` faces: toward `enemy` unless that is straight above or below it, then `keep`.
pub fn turn_to(at: (f64, f64), enemy: Option<(f64, f64)>, keep: bool) -> bool {
    match enemy {
        Some(e) if (e.0 - at.0).abs() >= FACE_DX => e.0 > at.0,
        _ => keep,
    }
}

/// One soldier's picture: the data's spot, the way it faces, its chain of stamps (a new rise starts a new one; the old
/// one stops itself), a stab to draw on the next stamp (toward the unit stabbed), the tick its checkpoints keep it to.
#[derive(Clone, Copy, Debug)]
struct Soldier {
    at: (f64, f64),
    right: bool,
    chain: usize,
    stab: Option<(f64, f64)>,
    until: usize,
    /// 0.1.1 (the user, 2026-10-23: 「沙皇召唤出来的小兵会瞬间消失」): the tick its next stamp is due and the tick it was
    /// last drawn. A stamp is taken when it is due, whatever chain number its input carries (a position's target id may
    /// not survive the queue); a checkpoint of the data finding it undrawn for `REDRAW` ticks draws it and starts again.
    next: usize,
    last: usize,
    /// 0.1.7: the tick it stands, out of the sand (its line to him starts then).
    up: usize,
    /// 0.2.0 (the user, 2026-11-04: 「和英雄不一样的话」): the tick it rose, how old it is (a tick a tick, two in an enemy
    /// tower's range: League's soldiers expire twice as fast there), how many ticks running he has stood out of its reach
    /// (League's 660: it does not stab - the data asks the same distance - and no line joins them), whether it is out of
    /// reach now (for the log), and whether it crumbled (out of reach `CRUMBLE_T` ticks, or aged out by a tower): then no
    /// picture, no line, and `league_azir_x<slot>` on him keeps the data's stabs, checkpoints and Q's move off it.
    born: usize,
    age: usize,
    out: usize,
    away: bool,
    gone: bool,
    /// times it went out of reach or back (only the first `FLIPS_LOGGED` are logged: he can stand on the edge)
    flips: usize,
    /// 0.2.3: the out-of-reach mark `league_azir_o<slot>` hangs on him for it now - rising or standing (`away` follows the
    /// standing soldier only, for the log and the crumble).
    marked: bool,
    /// 0.3.0 (the user, 2026-11-17: 「Q 沙兵真的冲过去」): Conquering Sands is moving it - no stamps of its own, no line, no
    /// ageing: the dash's chain (`dash_<slot>`) draws it on its way, the data's soldier rising where it lands takes over.
    slide: Option<Slide>,
    /// 0.3.1：被 Q 挪过（出生时刻、年龄是挪之前那个兵的），画面到头时记一行 `ENDS`
    moved: bool,
}

impl Soldier {
    fn new(at: (f64, f64), right: bool, chain: usize, until: usize, next: usize, tick: usize, up: usize) -> Self {
        Soldier { at, right, chain, stab: None, until, next, last: tick, up, born: tick, age: 0, out: 0, away: false,
                  gone: false, flips: 0, marked: false, slide: None, moved: false }
    }
}

/// 0.3.1：Q 挪过去的沙兵还是原来那个兵，出生时刻照旧，年龄接着算，冲的那几 tick 也算进去。-> (出生, 年龄)
pub fn carried_life(born: usize, age: usize, left_at: usize, now: usize) -> (usize, usize) {
    (born, age + now.saturating_sub(left_at))
}

/// 沙兵的画面最晚画到这个 tick：出生后 s_life，加一张站立图，再留 2 tick 余量。
/// 原地站满 10 秒的兵本来就画到这里；被 Q 挪过的兵数据那边到原来的 10 秒就停了，画面也跟着停，不多站半秒多。
pub fn life_end(born: usize, s_life: usize, ss_stand: usize) -> usize {
    born + s_life + ss_stand + 2
}

// ===================== 0.3.0：狂沙猛攻沙兵冲过去，刺击刺穿一条线 =====================

/// 0.3.0 (the user, 2026-11-17: 「Q 沙兵真的冲过去」): one soldier's dash with Conquering Sands - from its spot to where the
/// data's hidden lob lands (both the data's spots; its picture stands SLOT_AT off them), ticks t0..t1 (the lob's
/// q_travel), facing the way it goes, the cast it deals for (each enemy once), how much of its path has dealt so far
/// (0..1) and its chain of stamps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slide {
    pub from: Pt,
    pub to: Pt,
    pub t0: usize,
    pub t1: usize,
    pub right: bool,
    pub cast: u64,
    pub done: f64,
    pub chain: usize,
}

/// A soldier rising this close to where a dash goes is the one it brought (the data's lob lands where its unit stood when
/// it left: the dash's end, to the unit).
pub const ARRIVE_NEAR: f64 = 3_000.0;

/// How far along its path a dash is on `tick` (0 at t0, 1 from t1 on).
pub fn slide_share(s: &Slide, tick: usize) -> f64 {
    if s.t1 <= s.t0 {
        return 1.0;
    }
    (tick.saturating_sub(s.t0) as f64 / (s.t1 - s.t0) as f64).clamp(0.0, 1.0)
}

/// The point `f` (0..1) of the way from `a` to `b`.
pub fn lerp(a: Pt, b: Pt, f: f64) -> Pt {
    (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
}

/// The distance from `p` to the segment `a`-`b`.
pub fn seg_dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let len2 = vx * vx + vy * vy;
    if len2 < 1.0 {
        return dist(p, a);
    }
    let t = (((p.0 - a.0) * vx + (p.1 - a.1) * vy) / len2).clamp(0.0, 1.0);
    dist(p, (a.0 + vx * t, a.1 + vy * t))
}

/// The units (id, where, body) within `half` plus their body of the segment `a`-`b`, but `skip`'s: who a stab's line or
/// a dash's stretch of path meets.
pub fn on_segment(units: &[(usize, Pt, f64)], a: Pt, b: Pt, half: f64, skip: &[usize]) -> Vec<usize> {
    units.iter().filter(|(id, at, body)| !skip.contains(id) && seg_dist(*at, a, b) <= half + body).map(|u| u.0).collect()
}

/// A soldier closer than this to the unit it stabs stands on top of it (Conquering Sands' landing, E's soldier): its line
/// takes the way from him to that unit.
pub const LINE_MIN: f64 = 6_000.0;

/// 0.3.0 (the user, 2026-11-17: 「沙兵刺击穿透一条线」): where the line of a stab ends - from the soldier at `from` through the
/// unit stabbed at `to`, `reach` long and at least as far as that unit (League: the soldier strikes in a line). A soldier
/// on top of the unit (within LINE_MIN) strikes the way from him (`him`) to it, on through it; None when nothing gives a way.
pub fn stab_line(from: Pt, to: Pt, him: Pt, reach: f64) -> Option<Pt> {
    let d = dist(from, to);
    let u = if d >= LINE_MIN { unit((to.0 - from.0, to.1 - from.1)) } else { unit((to.0 - him.0, to.1 - him.1)) }?;
    let len = reach.max(d);
    Some((from.0 + u.0 * len, from.1 + u.1 * len))
}

/// A stab's or a dash's damage: base + ratio% of his ability power.
pub fn scaled(base: usize, ratio: usize, ap: usize) -> usize {
    base + ratio * ap / 100
}

/// Which way a soldier dashing from `from` to `to` faces: the way it goes, unless that is straight up or down (`keep`).
pub fn dash_faces_right(from: Pt, to: Pt, keep: bool) -> bool {
    turn_to(from, Some(to), keep)
}

/// 0.3.0: Q's aim (league_azir:q_go / q_wave in the copy's skill): the unit it was cast at, where that stood, the tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    pub target: usize,
    pub at: Pt,
    pub tick: usize,
    /// the wave flew (q_wave: no soldier to move, or no controller): nothing is owed if no move comes
    pub wave: bool,
}

/// 0.3.0: an aim with soldiers to move (no wave) that no move took within AIM_FRESH ticks owes its Q: true then.
pub fn aim_owed(aim: &Aim, tick: usize) -> bool {
    !aim.wave && tick > aim.tick + AIM_FRESH
}

/// An aim this old or less still moves the soldiers (the controller runs every ctl_p = 3 ticks; the flag it reads lasts 4).
pub const AIM_FRESH: usize = 10;
/// Q's target gone (dead, or out of reach of every pick) before the controller ran: the move goes to the nearest enemy this
/// close to where it stood (League's Conquering Sands goes to the spot; the data's lob needs a unit there).
pub const ANCHOR_R: f64 = 30_000.0;

/// The unit Q's move goes to: Q's target while it stands (alive, targetable, an enemy, `alive` says), else the nearest of
/// `units` within ANCHOR_R of where it stood; None when there is none.
pub fn anchor(aim: &Aim, target_ok: bool, units: &[(usize, Pt, f64)]) -> Option<usize> {
    if target_ok {
        return Some(aim.target);
    }
    units.iter().filter(|(id, at, _)| *id != aim.target && dist(*at, aim.at) <= sk(ANCHOR_R))
        .min_by(|a, b| dist(a.1, aim.at).total_cmp(&dist(b.1, aim.at)))
        .map(|u| u.0)
}

/// One Conquering Sands of an Azir: its number, the enemies its soldiers' paths have dealt to (once each), the damage and
/// slow (his ability power when the soldiers left).
#[derive(Clone, Debug, Default)]
struct QCast {
    id: u64,
    hit: Vec<usize>,
    dmg: usize,
    slow: (usize, usize),
}

/// Each simulation's Azir's aim and his last cast (by `SIM_TAG`, him).
static AIMS: LazyLock<Mutex<HashMap<(u64, usize), Aim>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static QCASTS: LazyLock<Mutex<HashMap<(u64, usize), QCast>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
/// The anchor picked on a tick (q_pick asks once a unit; it is found once a tick): (tick, the unit).
static ANCHORS: LazyLock<Mutex<HashMap<(u64, usize), (usize, Option<usize>)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static CASTS: AtomicU64 = AtomicU64::new(1);
/// The maps above keep a row per (simulation, Azir): past this many the other simulations' rows go (an aim lives
/// AIM_FRESH ticks, an anchor one tick, a cast's dashes q_travel - the server's presimulations leave thousands behind).
pub const KEEP_ROWS: usize = 4096;

/// A row for simulation `no` going in: past KEEP_ROWS rows the other simulations' go (this one's stay).
pub fn keep_rows<V>(map: &mut HashMap<(u64, usize), V>, no: u64) {
    if map.len() >= KEEP_ROWS {
        map.retain(|k, _| k.0 == no);
    }
}

/// The enemy units a stab or a dash can meet (alive, targetable; never a tower or the nexus): (id, where, body).
fn enemy_units(sim: &StableSim<'_>, team: usize) -> Vec<(usize, Pt, f64)> {
    (0..sim.entity_count()).filter_map(|i| sim.entity_at(i))
        .filter(|u| u.team() != team && u.is_alive() && u.is_targetable() && !u.is_tower())
        .filter(|u| !matches!(u.kind(), Some(EntityKindV1::Nexus | EntityKindV1::Tower)))
        .map(|u| (u.id(), at_of(&u), u.radius() as f64))
        .collect()
}

/// Q's aim, recorded (league_azir:q_go: soldiers up to move, no wave; q_wave: none, the wave flew - a move then raises
/// one soldier there).
struct QGo {
    wave: bool,
}

impl StableEffectType for QGo {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, me: usize, input: InputTargetV1) {
        if InputTargetKindV1::from_code(input.kind) != Some(InputTargetKindV1::Target) {
            if let Some(k) = counted("q input") {
                wlog(format!("{} Q AIM #{k}: input kind {} (not a unit): no move", head(sim, me), input.kind));
            }
            return;
        }
        let Some(at) = sim.get_entity(input.target_id).map(|t| at_of(&t)) else { return };
        let tick = sim.tick();
        let key = (sim_no(sim, me), me);
        {
            let mut aims = AIMS.lock().unwrap_or_else(|e| e.into_inner());
            keep_rows(&mut aims, key.0);
            aims.insert(key, Aim { target: input.target_id, at, tick, wave: self.wave });
        }
        if let Some(k) = tally(sim, "q aim") {
            let champ = sim.get_entity(input.target_id).is_some_and(|t| t.is_champion());
            wlog(format!("{} Q AIM #{k} at #{} ({}) {}: {}", head(sim, me), input.target_id,
                         if champ { "champion" } else { "unit" }, pt(at),
                         if self.wave { "no soldier to move (or no controller yet): the wave" } else {
                             "the soldiers dash there, no wave" }));
        }
    }
}

/// 0.3.0: Q aimed with soldiers to move skipped its wave; if no move took the aim within AIM_FRESH ticks (no controller ran,
/// no unit to land on - `Q ANCHOR ... no move`), its damage and slow fall on the unit it was cast at, so a Q is never lost
/// (log `Q OWED`). Every aim older than that goes (the wave's too).
fn q_owed(sim: &mut StableSim<'_>, me: usize, team: usize, tick: usize) {
    let key = (sim_no(sim, me), me);
    let aim = {
        let mut aims = AIMS.lock().unwrap_or_else(|e| e.into_inner());
        match aims.get(&key).copied() {
            Some(a) if tick > a.tick + AIM_FRESH || tick < a.tick => {
                aims.remove(&key);
                Some(a).filter(|a| aim_owed(a, tick))
            }
            _ => None,
        }
    };
    let Some(aim) = aim else { return };
    let p = params_of(me);
    let ap = sim.get_entity(me).map_or(0, |e| e.stat().magic_power);
    let ok = sim.get_entity(aim.target).is_some_and(|t| t.is_alive() && t.is_targetable() && t.team() != team && !t.is_tower());
    if ok {
        let id = aim.target;
        sim.deal_damage_typed(me, id, scaled(p.q_dmg, p.q_ap, ap), DamageTypeV1::Ap, AttackTypeV1::Skill);
        let name = az("q_slow");
        sim.entity_remove_buff(id, &name);
        let mut b = BuffV1::timed(&name, p.q_slow_t);
        b.move_speed_mult = -(p.q_slow as i32);
        sim.add_buff(id, &b);
        sim.play_view_effect(&az("q_hit"), me, &InputTargetV1::target(id), 0, 0, 0);
        sim.play_sfx(&az("q_hit"), me, &InputTargetV1::target(id));
    }
    if let Some(k) = tally(sim, "q owed") {
        wlog(format!("{} Q OWED #{k}: no move took the aim at #{} ({} ticks ago): {}", head(sim, me), aim.target,
                     tick.saturating_sub(aim.tick), if ok { "its damage and slow on it" } else { "it is gone: nothing" }));
    }
}

/// The controller's move offers every enemy within reach (the copy's `RangeEffect`): this flags `league_azir_qt` on him
/// for the one Q's move goes to (`anchor`), so the data's lob flies at it.
struct QPick;

/// The flag on him that sends the move at the unit offered (1 tick: the data takes it off at once).
pub const QT: &str = "league_azir_qt";
/// The flag on him while the move goes to a champion: the landing's stab (Q -> stab, the combo) reads it as it lands, a
/// lob's q_travel after (and QC_SPARE more; the data takes it off there).
pub const QC: &str = "league_azir_qc";
pub const QC_SPARE: usize = 6;

impl StableEffectType for QPick {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, me: usize, input: InputTargetV1) {
        if InputTargetKindV1::from_code(input.kind) != Some(InputTargetKindV1::Target) {
            return;
        }
        let tick = sim.tick();
        let key = (sim_no(sim, me), me);
        let cached = ANCHORS.lock().unwrap_or_else(|e| e.into_inner()).get(&key).copied().filter(|(t, _)| *t == tick);
        let pick = match cached {
            Some((_, pick)) => pick,
            None => {
                let aim = AIMS.lock().unwrap_or_else(|e| e.into_inner()).get(&key).copied()
                    .filter(|a| tick >= a.tick && tick - a.tick <= AIM_FRESH);
                let team = sim.get_entity(me).map_or(0, |e| e.team());
                let pick = aim.and_then(|aim| {
                    let ok = sim.get_entity(aim.target)
                        .is_some_and(|t| t.is_alive() && t.is_targetable() && t.team() != team && !t.is_tower());
                    let found = anchor(&aim, ok, &enemy_units(sim, team));
                    if let Some(k) = tally(sim, "q anchor") {
                        wlog(format!("{} Q ANCHOR #{k}: {}", head(sim, me), match found {
                            Some(id) if id == aim.target => format!("#{id}, the unit Q aimed at"),
                            Some(id) => format!("#{} is gone: #{id}, the nearest to where it stood {}", aim.target, pt(aim.at)),
                            None => format!("#{} is gone and nobody within {:.0} of {}: no move", aim.target, sk(ANCHOR_R), pt(aim.at)),
                        }));
                    }
                    found
                });
                {
                    let mut anchors = ANCHORS.lock().unwrap_or_else(|e| e.into_inner());
                    keep_rows(&mut anchors, key.0);
                    anchors.insert(key, (tick, pick));
                }
                pick
            }
        };
        if pick == Some(input.target_id) {
            sim.entity_remove_buff(me, QT);
            sim.add_buff(me, &BuffV1::timed(QT, 1));
            // Q -> stab on landing only where the move went to a champion (the combo as it was): `qc` until it lands
            sim.entity_remove_buff(me, QC);
            if sim.get_entity(input.target_id).is_some_and(|t| t.is_champion()) {
                sim.add_buff(me, &BuffV1::timed(QC, params_of(me).q_travel + QC_SPARE));
            }
        }
    }
}

/// The soldiers leave (the copy's move, as its hidden lob flies at the unit given): every slot the data moves (`m<slot>`
/// on him; `qn`: none stood, one rises there) dashes from its spot to where the lob lands - the unit's spot now (a lob
/// lands where its target stood when it left) - over q_travel ticks, its path dealing Q's damage and slow.
struct QFly;

impl StableEffectType for QFly {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, me: usize, input: InputTargetV1) {
        let tick = sim.tick();
        let p = params_of(me);
        let Some(dest) = spot_of(sim, &input) else { return };
        let (ap, none, moving) = {
            let Some(e) = sim.get_entity(me) else { return };
            let has = |name: &str| (0..e.buff_count()).filter_map(|i| e.buff_at(i)).any(|b| b.name() == name);
            let none = has(&az("qn"));
            let moving: Vec<usize> = (0..SLOTS.len()).filter(|&k| !none && has(&az(&format!("m{}", SLOTS[k])))).collect();
            (e.stat().magic_power, none, moving)
        };
        let no = sim_no(sim, me);
        AIMS.lock().unwrap_or_else(|e| e.into_inner()).remove(&(no, me));
        let wrong = InputTargetKindV1::from_code(input.kind) == Some(InputTargetKindV1::Target)
            && ANCHORS.lock().unwrap_or_else(|e| e.into_inner()).get(&(no, me))
                .is_some_and(|&(t, a)| t == tick && a != Some(input.target_id));
        let id = CASTS.fetch_add(1, Ordering::Relaxed);
        let mut slid = Vec::new();
        {
            let mut map = SOLDIERS.lock().unwrap_or_else(|e| e.into_inner());
            for &slot in &moving {
                // a record its checkpoints stopped keeping (the add-on lost the soldier): it just rises there
                let Some(s) = map.get_mut(&soldier_key(sim, me, slot)).filter(|s| !s.gone && s.until + 2 >= tick) else { continue };
                let chain = CHAINS.fetch_add(1, Ordering::Relaxed);
                let right = dash_faces_right(s.at, dest, s.right);
                s.slide = Some(Slide { from: s.at, to: dest, t0: tick, t1: tick + p.q_travel, right, cast: id, done: 0.0, chain });
                s.stab = None;
                slid.push((slot, s.at, chain));
            }
        }
        {
            let mut casts = QCASTS.lock().unwrap_or_else(|e| e.into_inner());
            keep_rows(&mut casts, no);
            casts.insert((no, me), QCast { id, hit: Vec::new(), dmg: scaled(p.q_dmg, p.q_ap, ap), slow: (p.q_slow, p.q_slow_t) });
        }
        for &(slot, _, chain) in &slid {
            dash_step(sim, me, slot, chain, tick);
        }
        if let Some(k) = tally(sim, "q dash") {
            let who: Vec<String> = slid.iter().map(|(slot, from, _)| format!("{} from {}", SLOTS[*slot], pt(*from))).collect();
            wlog(format!("{} Q DASH #{k} to {}{}: {}{}", head(sim, me), pt(dest),
                         if input.kind == InputTargetKindV1::Target.code() { format!(" (#{})", input.target_id) } else { String::new() },
                         if none { "none stood: one rises there".to_string() } else if slid.is_empty() {
                             format!("slots {:?} move but none is drawn (no picture of them): they rise there", moving)
                         } else { format!("{} soldier(s) [{}] in {} ticks, each enemy on a path once", slid.len(), who.join(", "), p.q_travel) },
                         if wrong { " - NOT the anchor q_pick chose (the move went to another unit)" } else { "" }));
        }
    }
}

/// One step of a soldier's dash (the chain `dash_<slot>`, every ss_dash ticks; its first on the tick the soldiers leave):
/// its picture where it is now, facing the way it goes, and Q's damage and slow on every enemy its path has met since the
/// last step and the next (each once a cast). Its last step ends as it lands; the data's soldier rising there takes over.
fn dash_step(sim: &mut StableSim<'_>, me: usize, slot: usize, chain: usize, tick: usize) {
    let p = params_of(me);
    let key = soldier_key(sim, me, slot);
    let Some(sl) = SOLDIERS.lock().unwrap_or_else(|e| e.into_inner()).get(&key).and_then(|s| s.slide)
        .filter(|sl| sl.chain == chain) else { return };
    let now = slide_share(&sl, tick);
    let ahead = slide_share(&sl, tick + p.ss_dash);
    let (ox, oy) = SLOT_AT[slot];
    let at = lerp(sl.from, sl.to, now);
    // the picture (an old copy without the dash tags: the standing one, every few steps)
    let name = az(&format!("ss_dash_{}", if sl.right { "r" } else { "l" }));
    if !sim.play_view_effect(&name, me, &pos_input((at.0 + ox, at.1 + oy)), 0, 0, 0) && tick.saturating_sub(sl.t0) % p.ss_stand.max(1) < p.ss_dash {
        draw_soldier(sim, me, slot, at, "stand", sl.right);
    }
    sweep_path(sim, me, slot, &sl, ahead);
    if tick + p.ss_dash < sl.t1 {
        let mut input = pos_input(sl.to);
        input.target_id = chain;
        let q = format!("{ID}:dash_{}", SLOTS[slot]);
        if !sim.queue_effect(&q, AttackTypeV1::Skill, me, &input, p.ss_dash) {
            wlog(format!("{} queue_effect({q}) refused", head(sim, me)));
        }
    }
}

/// Q's damage and slow on the enemies the dash of `slot` met from where it had dealt to (`sl.done`) to `upto` of its path:
/// the cast's (QCASTS) - each enemy once, however many paths cross it.
fn sweep_path(sim: &mut StableSim<'_>, me: usize, slot: usize, sl: &Slide, upto: f64) {
    if upto <= sl.done {
        return;
    }
    let p = params_of(me);
    let team = sim.get_entity(me).map_or(0, |e| e.team());
    let (a, b) = (lerp(sl.from, sl.to, sl.done), lerp(sl.from, sl.to, upto));
    let key = (sim_no(sim, me), me);
    let (dmg, slow, met) = {
        let mut casts = QCASTS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(c) = casts.get_mut(&key).filter(|c| c.id == sl.cast) else { return };
        let met = on_segment(&enemy_units(sim, team), a, b, p.q_w as f64, &c.hit);
        c.hit.extend(met.iter().copied());
        (c.dmg, c.slow, met)
    };
    if let Some(s) = SOLDIERS.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&soldier_key(sim, me, slot)) {
        if let Some(x) = s.slide.as_mut().filter(|x| x.chain == sl.chain) {
            x.done = upto;
        }
    }
    for &id in &met {
        sim.deal_damage_typed(me, id, dmg, DamageTypeV1::Ap, AttackTypeV1::Skill);
        let name = az("q_slow");
        sim.entity_remove_buff(id, &name);
        let mut b = BuffV1::timed(&name, slow.1);
        b.move_speed_mult = -(slow.0 as i32);
        sim.add_buff(id, &b);
        sim.play_view_effect(&az("q_hit"), me, &InputTargetV1::target(id), 0, 0, 0);
        sim.play_sfx(&az("q_hit"), me, &InputTargetV1::target(id));
    }
    if !met.is_empty() {
        let k = bump("q path");
        if sparse(k) {
            wlog(format!("{} Q PATH #{k}: soldier {}'s dash met {:?} ({dmg} magic, {}% slow {} ticks)", head(sim, me),
                         SLOTS[slot], met, slow.0, slow.1));
        }
    }
}

/// `dash_<slot>`: the next step of a dash (its chain in the input's target id).
struct Dash {
    slot: usize,
}

impl StableEffectType for Dash {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, me: usize, input: InputTargetV1) {
        let tick = sim.tick();
        dash_step(sim, me, self.slot, input.target_id, tick);
    }
}

/// A soldier's first few trips out of his reach and back are logged.
const FLIPS_LOGGED: usize = 2;

/// A checkpoint redraws a soldier nothing drew for this many ticks (its chain of stamps broken).
pub const REDRAW: usize = 6;

/// 0.2.0: a soldier he has stood out of reach of for more than this many ticks crumbles (League: out of his reach they
/// stop attacking at once, then crumble: half a second here, so a soldier sent past the reach by Conquering Sands - its range
/// 75000, League's 740 over the 660 too - lives if he follows it; the rise does not count).
pub const CRUMBLE_T: usize = 30;
/// 0.2.0: an enemy tower's reach for the soldiers' ageing (gs_moba's tower attack range 75000, from the tower's edge).
pub const TOWER_R: f64 = 75_000.0;

/// Is the soldier on `at` within his command reach (League's 660; `reach` = s_tie + his body, centre to centre)?
pub fn in_reach(him: Pt, at: Pt, reach: f64) -> bool {
    dist(him, at) <= reach
}

/// His command reach: what the data's stab asks (`RandomTarget` from the stab zone's centre: s_tie plus his body).
pub fn reach_of(p: &Params, body: usize) -> f64 {
    (p.s_tie + body) as f64
}

/// One tick of a soldier while he lives: `out` ticks he has stood out of its reach so far (counted once it stands, not
/// while it rises: League's soldiers are not checked while they dash), its age (a tick a tick, two by an enemy tower),
/// and whether it crumbles - out of reach more than `CRUMBLE_T` ticks, or aged to `s_life` faster than time ran (`lived`
/// ticks since it rose, this one included: a tower took the rest; its natural end is the data's, and no picture of ours).
/// -> (out, age, crumble)
pub fn soldier_step(out: usize, age: usize, lived: usize, standing: bool, away: bool, by_tower: bool, s_life: usize)
    -> (usize, usize, Option<Crumble>) {
    let out = match (standing, away) {
        (true, true) => out + 1,
        (true, false) => 0,
        (false, _) => out,
    };
    let age = age + if by_tower { 2 } else { 1 };
    let why = if out > CRUMBLE_T {
        Some(Crumble::OutOfReach)
    } else if age >= s_life && age > lived {
        Some(Crumble::Tower)
    } else {
        None
    };
    (out, age, why)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crumble {
    OutOfReach,
    Tower,
}

/// Is a stamp arriving at `tick` the one due (`next`)? Earlier ones are another chain's, a later one a late copy.
pub fn stamp_due(tick: usize, next: usize) -> bool {
    tick >= next && tick <= next + 2
}

/// Every soldier drawn: by (the simulation's number `SIM_TAG`, the caster, the slot) - each of the server's presims and
/// the match on screen draw their own.
type SoldierKey = (u64, usize, usize);
static SOLDIERS: LazyLock<Mutex<HashMap<SoldierKey, Soldier>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static CHAINS: AtomicUsize = AtomicUsize::new(1);

fn soldier_key(sim: &StableSim<'_>, caster: usize, slot: usize) -> SoldierKey {
    (sim_no(sim, caster), caster, slot)
}

/// A new soldier in simulation `no` at `now`: that simulation's soldiers whose checkpoints stopped more than `life` ticks
/// ago (`until` + a soldier's whole life `s_life`: the data's soldier is long gone, nothing draws or finds it again) go -
/// its own rows only, by its own clock. 0.2.1 cleared every simulation's soldiers past 4096 rows: the ones running beside
/// it lost theirs at another tick than their twins (a soldier found again starts its age and out-of-reach count over -
/// another crumble, another latch on him). A finished simulation leaves its last few rows.
fn prune_soldiers(map: &mut HashMap<SoldierKey, Soldier>, no: u64, now: usize, life: usize) {
    map.retain(|k, s| k.0 != no || s.until + life > now);
}

/// The spot a native in the soldier's landing gets: its position (a unit given instead: where it stands).
fn spot_of(sim: &StableSim<'_>, input: &InputTargetV1) -> Option<(f64, f64)> {
    match InputTargetKindV1::from_code(input.kind) {
        Some(InputTargetKindV1::Pos) => Some((input.x as f64, input.y as f64)),
        Some(InputTargetKindV1::Target) => sim.get_entity(input.target_id).map(|t| at_of(&t)),
        _ => None,
    }
}

/// The soldier's picture `what` (stand, rise, stab) facing its way, where its slot stands off the spot.
fn draw_soldier(sim: &mut StableSim<'_>, me: usize, slot: usize, at: (f64, f64), what: &str, right: bool) {
    let (ox, oy) = SLOT_AT[slot];
    let name = az(&format!("ss_{what}_{}", if right { "r" } else { "l" }));
    sim.play_view_effect(&name, me, &pos_input((at.0 + ox, at.1 + oy)), 0, 0, 0);
}

/// The chain's next stamp, `delay` ticks on (the chain rides in the input's target id).
fn queue_stamp(sim: &mut StableSim<'_>, me: usize, slot: usize, at: (f64, f64), chain: usize, delay: usize) {
    let mut input = pos_input(at);
    input.target_id = chain;
    let name = format!("{ID}:ss_{}", SLOTS[slot]);
    if !sim.queue_effect(&name, AttackTypeV1::Skill, me, &input, delay.max(1)) {
        wlog(format!("{} queue_effect({name}) refused", head(sim, me)));
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    /// `rise_<slot>`: the data's soldier rises on the spot (a new one, or one Conquering Sands moved there).
    Rise,
    /// `sold_<slot>`: one of its checkpoints (every s_step while it stands).
    Seen,
    /// `stab_<slot>`: it stabbed the unit given.
    Stab,
    /// `ss_<slot>`: the next stamp of its chain (queued by this add-on).
    Stamp,
}

struct SoldierFx {
    slot: usize,
    step: Step,
}

impl StableEffectType for SoldierFx {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, me: usize, input: InputTargetV1) {
        let key = soldier_key(sim, me, self.slot);
        let p = params_of(me);
        let tick = sim.tick();
        let (team, from) = sim.get_entity(me).map_or((0, None), |e| (e.team(), Some(at_of(&e))));
        let s_ = SLOTS[self.slot];
        match self.step {
            Step::Rise | Step::Seen => {
                let Some(at) = spot_of(sim, &input) else {
                    if let Some(k) = counted("no spot") {
                        wlog(format!("{} SOLDIER {s_} #{k}: no spot (input kind {})", head(sim, me), input.kind));
                    }
                    return;
                };
                let rising = matches!(self.step, Step::Rise);
                let until = tick + p.s_step + p.ss_stand;
                let mut map = SOLDIERS.lock().unwrap_or_else(|e| e.into_inner());
                // 0.3.0: one Conquering Sands brought here (its dash drawn on the way) arrives standing, not out of the sand
                let arrived = map.get(&key).and_then(|s| s.slide).filter(|sl| rising && dist(sl.to, at) <= ARRIVE_NEAR);
                if let Some(sl) = arrived {
                    // 0.3.1（用户 2026-11-20：「改成联盟的」）：冲过来的还是原来那个兵，接着原来的出生时刻和年龄算
                    let (born, age) = map.get(&key).map_or((tick, 0), |s| carried_life(s.born, s.age, sl.t0, tick));
                    prune_soldiers(&mut map, key.0, tick, p.s_life);
                    let enemy = nearest(sim, team, at, FACE_R).map(|(_, _, e)| e);
                    let right = turn_to(at, enemy, sl.right);
                    let chain = CHAINS.fetch_add(1, Ordering::Relaxed);
                    let mut s = Soldier::new(at, right, chain, until.min(life_end(born, p.s_life, p.ss_stand)),
                                             tick + p.ss_stand, tick, tick);
                    s.born = born;
                    s.age = age;
                    s.moved = true;
                    map.insert(key, s);
                    drop(map);
                    // what is left of its path (a step of the dash lost on the way) deals now
                    sweep_path(sim, me, self.slot, &sl, 1.0);
                    draw_soldier(sim, me, self.slot, at, "stand", right);
                    queue_stamp(sim, me, self.slot, at, chain, p.ss_stand);
                    if let Some(k) = counted("arrive") {
                        wlog(format!("{} SOLDIER {s_} ARRIVES #{k} at {} from {} ({} ticks after it left), {} ticks of its \
                                      {} left (risen on tick {born}), facing {}",
                                     head(sim, me), pt(at), pt(sl.from), tick.saturating_sub(sl.t0),
                                     (born + p.s_life).saturating_sub(tick), p.s_life,
                                     if right { "right" } else { "left" }));
                    }
                    return;
                }
                if !rising {
                    if let Some(s) = map.get_mut(&key).filter(|s| dist(s.at, at) <= 1_000.0) {
                        if s.gone {
                            // 0.2.0: it crumbled (the data's checkpoints are latched off it; never drawn again)
                            return;
                        }
                        // 0.3.1：最多画到出生后 s_life（被 Q 挪过的兵出生时刻是原来的）
                        s.until = until.min(life_end(s.born, p.s_life, p.ss_stand));
                        if tick.saturating_sub(s.last) <= REDRAW {
                            return;
                        }
                        // its stamps stopped: draw it now and start the chain again
                        let (at_, right) = (s.at, s.right);
                        s.last = tick;
                        s.next = tick + p.ss_stand;
                        let chain = s.chain;
                        drop(map);
                        draw_soldier(sim, me, self.slot, at_, "stand", right);
                        queue_stamp(sim, me, self.slot, at_, chain, p.ss_stand);
                        if let Some(k) = counted("redraw") {
                            wlog(format!("{} SOLDIER {s_} REDRAWN #{k}: its stamps had stopped", head(sim, me)));
                        }
                        return;
                    }
                }
                // 0.2.2: this simulation's long-gone soldiers only (was: every simulation's past 4096 rows)
                prune_soldiers(&mut map, key.0, tick, p.s_life);
                // a new soldier (or one this add-on lost): toward the nearest enemy, else away from him
                let enemy = nearest(sim, team, at, FACE_R).map(|(_, _, e)| e);
                let right = turn_to(at, enemy, from.map_or(true, |f| at.0 >= f.0));
                let chain = CHAINS.fetch_add(1, Ordering::Relaxed);
                let first = if rising { p.ss_rise } else { 1 };
                let up = if rising { tick + p.ss_rise } else { tick };
                map.insert(key, Soldier::new(at, right, chain, until, tick + first, tick, up));
                drop(map);
                if rising {
                    draw_soldier(sim, me, self.slot, at, "rise", right);
                }
                queue_stamp(sim, me, self.slot, at, chain, first);
                if let Some(k) = counted(if rising { "rise" } else { "found" }) {
                    wlog(format!("{} SOLDIER {s_} {} #{k} at {} (input kind {}), facing {}", head(sim, me),
                                 if rising { "RISES" } else { "FOUND" }, pt(at), input.kind,
                                 if right { "right" } else { "left" }));
                }
            }
            Step::Stab => {
                let target = spot_of(sim, &input);
                let reach = reach_of(&p, sim.get_entity(me).map_or(0, |e| e.radius()));
                // 0.2.0: how far he stood from the soldier when it stabbed (the data's stab asks him within s_tie + his
                // body of its spot: never past `reach`) and whether it had crumbled (the data's latch: never)
                let state = SOLDIERS.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&key).map(|s| {
                    s.stab = Some(target.unwrap_or(s.at));
                    (from.map(|f| dist(f, s.at)), s.gone)
                });
                let (d, gone) = state.map_or((None, false), |(d, g)| (d, g));
                let beyond = d.is_some_and(|d| d > reach + 1_000.0);
                if beyond || gone {
                    if let Some(k) = counted("stab check") {
                        wlog(format!("{} SOLDIER {s_} STAB CHECK FAILED #{k}: it stabbed {} (the data should not let it)",
                                     head(sim, me), if gone { "after it crumbled".to_string() } else {
                                         format!("{:.0} from him, past his reach {reach:.0}", d.unwrap_or(0.0)) }));
                    }
                }
                if let Some(k) = counted("stab") {
                    wlog(format!("{} SOLDIER {s_} STABS #{k} toward {} (input kind {}), {} from him (reach {reach:.0})",
                                 head(sim, me), target.map_or("?".to_string(), pt), input.kind,
                                 d.map_or("?".to_string(), |d| format!("{d:.0}"))));
                }
                // 0.3.0 (the user, 2026-11-17: 「沙兵刺击穿透一条线」): the stab goes on through the one stabbed - every other
                // enemy on the line from the soldier (where it is drawn) through it takes the stab too; the data's own
                // stab on the one it picked is unchanged (an older copy, without s_line: no line)
                if p.lined && !gone && InputTargetKindV1::from_code(input.kind) == Some(InputTargetKindV1::Target) {
                    let (ox, oy) = SLOT_AT[self.slot];
                    let from = SOLDIERS.lock().unwrap_or_else(|e| e.into_inner()).get(&key)
                        .filter(|s| s.slide.is_none()).map(|s| (s.at.0 + ox, s.at.1 + oy));
                    let him = sim.get_entity(me).map(|e| at_of(&e)).unwrap_or((0.0, 0.0));
                    let end = from.zip(target).and_then(|(f, t)| stab_line(f, t, him, p.s_r as f64).map(|e| (f, e)));
                    if let Some((f, e)) = end {
                        let met = on_segment(&enemy_units(sim, team), f, e, p.s_line as f64, &[input.target_id]);
                        if !met.is_empty() {
                            let dmg = scaled(p.s_dmg, p.s_ap, sim.get_entity(me).map_or(0, |e| e.stat().magic_power));
                            for &id in &met {
                                sim.deal_damage_typed(me, id, dmg, DamageTypeV1::Ap, AttackTypeV1::Skill);
                                sim.play_view_effect(&az("s_stab"), me, &InputTargetV1::target(id), 0, 0, 0);
                            }
                            let k = bump("stab line");
                            if sparse(k) {
                                wlog(format!("{} SOLDIER {s_} STAB LINE #{k}: through #{} from {} to {}, {} more: {:?} ({dmg} \
                                              magic each)", head(sim, me), input.target_id, pt(f), pt(e), met.len(), met));
                            }
                        }
                    }
                }
            }
            Step::Stamp => {
                let mut map = SOLDIERS.lock().unwrap_or_else(|e| e.into_inner());
                // 0.3.0: a soldier dashing with Conquering Sands is the dash's to draw (its old chain stops here)
                let Some(s) = map.get(&key).copied().filter(|s| stamp_due(tick, s.next) && !s.gone && s.slide.is_none())
                    else { return };
                if tick >= s.until {
                    map.remove(&key);
                    drop(map);
                    if s.moved {
                        if let Some(k) = counted("moved ends") {
                            wlog(format!("{} SOLDIER {s_} ENDS #{k} at {}: moved by Conquering Sands, {} ticks after it rose \
                                          (its own {})", head(sim, me), pt(s.at), tick.saturating_sub(s.born), p.s_life));
                        }
                    }
                    return;
                }
                let (what, right, next) = match s.stab {
                    Some(t) => ("stab", turn_to(s.at, Some(t), s.right), p.ss_stab),
                    None => ("stand", turn_to(s.at, nearest(sim, team, s.at, FACE_R).map(|(_, _, e)| e), s.right),
                             p.ss_stand),
                };
                map.insert(key, Soldier { right, stab: None, next: tick + next, last: tick, ..s });
                drop(map);
                draw_soldier(sim, me, self.slot, s.at, what, right);
                queue_stamp(sim, me, self.slot, s.at, s.chain, next);
                // 0.2.3: the first few, then 10, 20, 50, 100, ... (`sparse`; every 500th was 3118 lines of a launch)
                let k = bump("stamp");
                if sparse(k) {
                    wlog(format!("{} SOLDIER {s_} STAMP #{k} ({what})", head(sim, me)));
                }
            }
        }
    }
}

// ===================== 沙兵和他之间的流沙线（0.1.7） =====================

/// League's tether radius (Arise!'s TETHER RADIUS 660, the soldiers' command range since V7.19; League's 525 range is
/// atk_range 52500 here): a soldier within this of him is joined to him by a line of sand.
pub const TETHER_R: f64 = 66_000.0;
/// The line runs this far over both pivots (a unit's pivot is 11 px over its soles, a soldier's spot too), game units:
/// his waist, the soldier's chest.
pub const TETHER_LIFT: f64 = 5_000.0;
/// It starts and ends this far inside him and the soldier, game units: the flow and the even lengths move each end up
/// to 3 px, still behind the bodies (the line is drawn under the units, z -1).
pub const TETHER_INSET: f64 = 3_000.0;
/// The pieces drawn (tools/art/fx_azir_tether.py: `tether_<px>` for px in TETHER_MIN..=TETHER_MAX step 2). 0.2.0: up to
/// 80 (was 64): the reach is measured to the soldier's spot (the data's stab zone), its picture stands up to 8.5 px off it
/// by its slot (`SLOT_AT`).
pub const TETHER_MIN: usize = 8;
pub const TETHER_MAX: usize = 80;
/// The sand flows toward the soldier a px every FLOW_T ticks; its grains repeat every FLOW_P px.
pub const FLOW_T: usize = 2;
pub const FLOW_P: usize = 3;
/// 0.2.0 - why 0.1.7's line never showed in game: a projectile moves on the tick it is spawned (the projectiles move
/// after the effects and passives: in the classic engine's view events every projectile's `ProjectileSpawnData` and first
/// `ProjectileMove` share a tick) and a `Linear` one is removed on the tick its flight ends (the classic trace: removed on
/// its last move's tick, every one). 0.1.7's pieces flew 1000 at 1000 a tick: each was spawned, moved and removed inside
/// one tick, so the screen got its Spawn, Move and Removed in one frame and drew nothing (league_aatrox W's chains that
/// "lived 0 ticks" were never seen either; every picture of a projectile seen in game outlives a tick). Now a piece flies
/// TETHER_MOVES steps of TETHER_STEP: it starts a step short of where it is drawn, lies there after its first move, and
/// is still flying when its tick ends; it ends on the next tick, when that tick's piece has taken over. If the passives
/// ran after the projectiles instead, two pieces would overlap for a tick (half a pixel apart) - still drawn.
pub const TETHER_STEP: f64 = 500.0;
pub const TETHER_MOVES: usize = 2;

/// Where a piece drawn on `c` along `dir` (a unit vector) is spawned and where its flight ends: TETHER_MOVES steps of
/// TETHER_STEP (its speed), the first one onto `c`.
pub fn tether_flight(c: Pt, dir: Pt) -> (Pt, Pt) {
    let rest = (TETHER_MOVES - 1) as f64 * TETHER_STEP;
    ((c.0 - dir.0 * TETHER_STEP, c.1 - dir.1 * TETHER_STEP), (c.0 + dir.0 * rest, c.1 + dir.1 * rest))
}

/// The piece of the line drawn on `tick` between him at `a` and the soldier at `b` (both already raised): its length
/// (px: the tag `tether_<px>`), its centre and the way it points (toward the soldier); None when they stand on top of
/// each other or farther apart than the longest piece (whether the soldier is in his reach is the caller's: `in_reach`).
/// Whatever the phase it covers a + INSET to b - INSET: it starts FLOW_P - 1 - phase px before a + INSET (the grains move
/// a px toward the soldier a phase) and is the gap and FLOW_P - 1 px more, rounded up to an even length.
pub fn tether_piece(a: Pt, b: Pt, tick: usize) -> Option<(usize, Pt, Pt)> {
    let d = dist(a, b);
    let gap = d - 2.0 * TETHER_INSET;
    if gap < 2_000.0 {
        return None;
    }
    let u = unit((b.0 - a.0, b.1 - a.1))?;
    let need = gap / 1_000.0 + (FLOW_P - 1) as f64;
    let len = ((need / 2.0).ceil() as usize * 2).max(TETHER_MIN);
    if len > TETHER_MAX {
        return None;
    }
    let phase = (tick / FLOW_T) % FLOW_P;
    let mid = TETHER_INSET - (FLOW_P - 1 - phase) as f64 * 1_000.0 + len as f64 * 500.0;
    Some((len, (a.0 + u.0 * mid, a.1 + u.1 * mid), u))
}

/// Is the soldier drawn on `tick`: out of the sand (`up`), its checkpoints still coming (`until`), its chain of stamps
/// going (the next one due at `next`, taken up to two ticks late: `stamp_due`)?
pub fn standing_up(up: usize, until: usize, next: usize, tick: usize) -> bool {
    tick >= up && tick < until && tick <= next + 2
}

/// The spawn of one piece of the line: the projectile picture `tether_<len>` drawn on `c` pointing along `dir` (the game
/// turns a projectile's picture to its direction), flying `tether_flight` (TETHER_MOVES ticks: see TETHER_STEP).
pub fn tether_spec(me: usize, team: usize, c: Pt, dir: Pt) -> ProjectileSpawnV1 {
    let (from, to) = tether_flight(c, dir);
    ProjectileSpawnV1 {
        caster_id: me,
        team,
        x: ux(from.0),
        y: ux(from.1),
        radius: 1_000,
        speed: TETHER_STEP as u64,
        move_kind: ProjectileMoveKindV1::Linear.code(),
        target_id: 0,
        target_x: ux(to.0),
        target_y: ux(to.1),
        penetrate: true,
        attack_type: AttackTypeV1::Skill.code(),
        casting_type: CastingTypeV1::Position.code(),
        casting_target: CastingTargetV1::None.code(),
    }
}

/// The pieces spawned last tick, and how many the next tick still found flying: each simulation's Azir (`SIM_TAG`,
/// the entity) -> (the tick, where each piece lies after its first move, spawned and checked so far, found, the tick of
/// the next `TETHER LIVE` line).
#[derive(Clone, Debug, Default)]
struct Live {
    tick: usize,
    at: Vec<Pt>,
    checked: usize,
    found: usize,
    report: usize,
}

static LIVE: LazyLock<Mutex<HashMap<(u64, usize), Live>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
/// A piece counts as found within this of where it should lie.
const LIVE_NEAR: f64 = 1_500.0;
/// A `TETHER LIVE` line this often per Azir (and on his first second of pieces).
const LIVE_EVERY: usize = 3_600;

/// How many of last tick's pieces (`want`, where each lies after its first move) are still flying (`mine`: his
/// projectiles not at their end): a piece found on the next tick outlived its own, so the screen drew it.
pub fn pieces_found(want: &[Pt], mine: &[Pt]) -> usize {
    want.iter().filter(|&&w| mine.iter().any(|&m| dist(w, m) <= LIVE_NEAR)).count()
}

/// Last tick's pieces still flying? (the log line that would have caught 0.1.7: `TETHER DIED`, none ever found)
fn check_pieces(sim: &StableSim<'_>, me: usize, tick: usize) {
    let key = (sim_no(sim, me), me);
    let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(l) = live.get_mut(&key) else { return };
    if l.at.is_empty() || l.tick + 1 != tick {
        return;
    }
    let mine: Vec<Pt> = (0..sim.projectile_count()).filter_map(|i| sim.projectile_at(i))
        .filter(|pr| pr.caster_id == me && !pr.is_end)
        .map(|pr| (pr.x as f64, pr.y as f64))
        .collect();
    let found = pieces_found(&l.at, &mine);
    let lost = l.at.len() - found;
    l.checked += l.at.len();
    l.found += found;
    l.at.clear();
    let report = tick >= l.report && l.checked >= 60;
    if report {
        l.report = tick + LIVE_EVERY;
    }
    let (checked, all) = (l.checked, l.found);
    drop(live);
    if lost > 0 {
        let k = bump("tether died");
        if k <= LOG_FIRST || k % 5_000 == 0 {
            wlog(format!("{} TETHER DIED #{k}: {lost} of the pieces spawned on tick {} were gone on tick {tick} (they lived \
                          inside their own tick: never drawn)", head(sim, me), tick - 1));
        }
    }
    if report {
        if let Some(k) = tally(sim, "tether live") {
            wlog(format!("{} TETHER LIVE #{k}: {all} of {checked} pieces still flying a tick later (each drawn on the \
                          screen), {} gone", head(sim, me), checked - all));
        }
    }
}

/// Every tick (his passive, while he lives): a piece of the line to each soldier of his standing within his reach
/// (`in_reach`: the soldier's spot, as the data's stab measures it; a crumbled one has none).
fn tethers(sim: &mut StableSim<'_>, me: usize, team: usize, tick: usize, here: Pt, reach: f64) {
    check_pieces(sim, me, tick);
    let a = (here.0, here.1 - TETHER_LIFT);
    let pieces: Vec<(usize, usize, Pt, Pt)> = {
        let map = SOLDIERS.lock().unwrap_or_else(|e| e.into_inner());
        (0..SLOTS.len())
            .filter_map(|slot| {
                let s = map.get(&soldier_key(sim, me, slot))
                    .filter(|s| !s.gone && s.slide.is_none() && standing_up(s.up, s.until, s.next, tick)
                            && in_reach(here, s.at, reach))?;
                let (ox, oy) = SLOT_AT[slot];
                let (len, c, u) = tether_piece(a, (s.at.0 + ox, s.at.1 + oy - TETHER_LIFT), tick)?;
                Some((slot, len, c, u))
            })
            .collect()
    };
    let mut drawn = Vec::new();
    for (slot, len, c, u) in pieces {
        if !sim.spawn_projectile(&az(&format!("tether_{len}")), &format!("{ID}:noop"), &tether_spec(me, team, c, u)) {
            if let Some(k) = counted("tether refused") {
                wlog(format!("{} TETHER {} #{k}: spawn_projectile refused tether_{len}", head(sim, me), SLOTS[slot]));
            }
            continue;
        }
        drawn.push(c);
        // 0.2.3: the first few, then 10, 20, 50, 100, ... (`sparse`; every 5000th was 1136 lines of a launch)
        let k = bump("tether");
        if sparse(k) {
            wlog(format!("{} TETHER {} #{k}: tether_{len} drawn at {} pointing ({:.2},{:.2}), {} ticks in flight",
                         head(sim, me), SLOTS[slot], pt(c), u.0, u.1, TETHER_MOVES));
        }
    }
    if !drawn.is_empty() {
        let key = (sim_no(sim, me), me);
        let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        if !live.contains_key(&key) {
            // 0.2.2: a life's first pieces - his earlier lives' rows in this simulation go, no other simulation's (was:
            // every simulation's rows cleared past 4096)
            live.retain(|k, _| k.0 != key.0);
        }
        let l = live.entry(key).or_default();
        l.tick = tick;
        l.at = drawn;
    }
}

/// The latch on him that keeps the data off a crumbled soldier of `slot` (its stabs, checkpoints, Q's move, E's need of
/// a soldier): `league_azir_x<slot>`; the data takes it off when the slot's next soldier rises.
pub fn latch(slot: usize) -> String {
    az(&format!("x{}", SLOTS[slot]))
}

/// A crumbled soldier's latch lasts this long past `s_life` at most (its zones are over by then; the next rise in the
/// slot takes it off before).
const LATCH_SPARE: usize = 60;

/// 0.2.1: the mark on him while slot `slot`'s soldier stands (0.2.3: or rises) out of his reach right now (before it
/// crumbles): `league_azir_o<slot>`, hung afresh every tick it is out (`OUT_MARK_T`), taken off when it comes back. The copy's stab
/// skips it: the data's own `tied` check (RandomTarget s_tie from the zone, from_projectile) let 7 stabs a day through at
/// 67157-75253 from him, all inside this window.
pub fn out_mark(slot: usize) -> String {
    az(&format!("o{}", SLOTS[slot]))
}

/// The out-of-reach mark's life a hanging (seen on OUT_MARK_T - 1 ticks; refreshed every tick while the soldier is out, so
/// it lapses by itself when the passive stops - his death - or the soldier ends).
pub const OUT_MARK_T: usize = 3;

/// What to do with the out-of-reach mark this tick: `Some(true)` hang it afresh (the soldier is out of reach, `away`),
/// `Some(false)` take it off (it came back and the mark hangs, `marked`), `None` nothing (in reach, no mark).
/// 0.2.3: rising soldiers too (0.2.1-0.2.2 marked only a standing one - "League does not check a dashing soldier" - and
/// the 11-08 logs had 19 `STAB CHECK FAILED` at 67117-75869 from him, reach 66000: the cluster Q had just moved, still
/// rising, stabbed out of reach; the crumble still counts only a standing soldier's time out, `soldier_step`).
pub fn out_mark_step(away: bool, marked: bool) -> Option<bool> {
    match (away, marked) {
        (true, _) => Some(true),
        (false, true) => Some(false),
        (false, false) => None,
    }
}

/// Every tick while he lives (his passive, before the line): each soldier of his still standing ages (twice as fast in
/// an enemy tower's range), goes out of his reach or back (the data's stab asks the same distance) and crumbles after
/// `CRUMBLE_T` ticks out of it, or when a tower has aged it to `s_life` (`soldier_step`).
fn soldiers_tick(sim: &mut StableSim<'_>, me: usize, team: usize, tick: usize, here: Pt, reach: f64, p: &Params) {
    let towers: Vec<(Pt, f64)> = (0..sim.tower_count()).filter_map(|k| sim.get_entity(sim.tower_id_at(k)))
        .filter(|t| t.team() != team && t.is_alive())
        .map(|t| (at_of(&t), t.radius() as f64))
        .collect();
    // (slot, its spot, how far he is, out of reach now, it went out / came back this tick, crumbles, age, lived, out)
    let mut seen = Vec::new();
    // (slot, the out-of-reach mark: hang / take off / nothing)
    let mut marks = Vec::new();
    {
        let mut map = SOLDIERS.lock().unwrap_or_else(|e| e.into_inner());
        for slot in 0..SLOTS.len() {
            let Some(s) = map.get_mut(&soldier_key(sim, me, slot)) else { continue };
            // 0.3.0: a dashing soldier is no longer the data's (its old zones are off) - the one rising where it lands is
            if s.gone || tick >= s.until || tick < s.born || s.slide.is_some() {
                continue;
            }
            let standing = tick >= s.up;
            let d = dist(here, s.at);
            let away = !in_reach(here, s.at, reach);
            let by_tower = towers.iter().any(|(t, r)| dist(*t, s.at) <= TOWER_R + r);
            let lived = tick - s.born + 1;
            let (out, age, why) = soldier_step(s.out, s.age, lived, standing, away, by_tower, p.s_life);
            let flipped = standing && away != s.away;
            if flipped {
                s.flips += 1;
            }
            let logged = flipped && s.flips <= FLIPS_LOGGED;
            let was_out = s.out;
            // 0.2.1: the mark the copy's stab asks while it is out of reach (hung afresh every tick, off when back);
            // 0.2.3: rising too
            marks.push((slot, out_mark_step(away, s.marked)));
            s.marked = away;
            s.out = out;
            s.age = age;
            if standing {
                s.away = away;
            }
            if why.is_some() {
                s.gone = true;
            }
            if logged || why.is_some() {
                seen.push((slot, s.at, d, away, why, age, lived, if away { out } else { was_out }));
            }
        }
    }
    for (slot, step) in marks {
        let name = out_mark(slot);
        match step {
            Some(true) => {
                sim.entity_remove_buff(me, &name);
                sim.add_buff(me, &BuffV1::timed(&name, OUT_MARK_T));
            }
            Some(false) => {
                sim.entity_remove_buff(me, &name);
            }
            None => {}
        }
    }
    for (slot, at, d, away, why, age, lived, out) in seen {
        let s_ = SLOTS[slot];
        match why {
            Some(why) => {
                let (ox, oy) = SLOT_AT[slot];
                // it falls back into the sand (the rise's sand pile) where it is drawn; the data stays off it
                sim.play_view_effect(&az("s_spawn"), me, &pos_input((at.0 + ox, at.1 + oy)), 0, 0, 0);
                sim.entity_remove_buff(me, &out_mark(slot)); // 0.2.1: the latch takes over
                let name = latch(slot);
                sim.entity_remove_buff(me, &name);
                sim.add_buff(me, &BuffV1::timed(&name, p.s_life + LATCH_SPARE));
                if let Some(k) = tally(sim, "crumble") {
                    let because = match why {
                        Crumble::OutOfReach => format!("out of his reach ({d:.0} > {reach:.0}) for {out} ticks"),
                        Crumble::Tower => format!("aged {age} in {lived} ticks by an enemy tower"),
                    };
                    wlog(format!("{} SOLDIER {s_} CRUMBLES #{k} at {}: {because}; {name} on him", head(sim, me), pt(at)));
                }
            }
            None if away => {
                if let Some(k) = tally(sim, "out of reach") {
                    wlog(format!("{} SOLDIER {s_} OUT OF REACH #{k} at {}: {d:.0} from him (reach {reach:.0}): no stab, no \
                                  line; it crumbles after {CRUMBLE_T} ticks", head(sim, me), pt(at)));
                }
            }
            None => {
                if let Some(k) = tally(sim, "back in reach") {
                    wlog(format!("{} SOLDIER {s_} BACK IN REACH #{k} after {out} ticks: {d:.0} from him", head(sim, me)));
                }
            }
        }
    }
}

/// The line's pieces hit nothing (a projectile needs an effect to apply on a hit).
struct Noop;

impl StableEffectType for Noop {
    fn apply(&self, _: &mut StableSim<'_>, _: u64, _: usize, _: InputTargetV1) {}
}

// ===================== 注册 =====================

/// Everything this add-on registers, into `module`: its own DLL's (`init`) or league_addons' (all add-ons in one).
pub fn register(host: &StableHost, module: &mut StableMod) {
    close_log();
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    let v = host.game_version();
    wlog(format!(
        "=== {ID} v{VERSION} (the Sun Disc on a fallen tower, the guards facing the charge, soldiers redrawn, the R's timing, E only when it dashes, the wall stands and the insec kicks home, the wall sweeps its path and carries them past it, a line of sand to each soldier that outlives its tick, soldiers out of his reach stop and crumble, twice as fast by enemy towers, the wall stands 5 s, the disc every 90 s on any ruin outside the enemy base, Conquering Sands' soldiers dash to any target and their paths deal, a soldier's stab goes through a line, a moved soldier keeps its own 10 s) loaded: game {}.{}.{} abi {} log={} ===",
        v.major,
        v.minor,
        v.patch,
        host.abi_level(),
        LOG_PATH.display()
    ));
    module.add_native_passive(format!("{ID}:disc"), Disc::default());
    // 0.1.1: the R's timing for the AI (insec / peel / held), src/combo.rs
    module.add_player_input_ai(combo::Shurima::default());
    module.add_native_effect(format!("{ID}:r_wall"), Wall);
    // v1.4: the insec's rush round the target to the side away from his team
    module.add_native_effect(format!("{ID}:r_behind"), Behind);
    // v1.5: the wall carries everyone it hits past where it stops (the data's Knockback left half of them short); from v1.6
    // the passive's sweep does it too (walls_tick), this is the second way in
    module.add_native_effect(format!("{ID}:r_carry"), Carry);
    // the data's stamps alternate the guards' two steps: an odd hop b, an even one a (build_azir.py: "ab"[i % 2])
    // 0.2.4: each hop a line of single guards across the charge (`one`); the three-guard picture for an old copy
    for (suffix, view, one) in [("ra", "r_guards_a", "r_one_a"), ("rb", "r_guards_b", "r_one_b"),
                                ("la", "r_guards_la", "r_one_la"), ("lb", "r_guards_lb", "r_one_lb")] {
        module.add_native_effect(format!("{ID}:stamp_{suffix}"), Stamp { view, one });
    }
    for (slot, s) in SLOTS.iter().enumerate() {
        for (what, step) in [("rise", Step::Rise), ("sold", Step::Seen), ("stab", Step::Stab), ("ss", Step::Stamp)] {
            module.add_native_effect(format!("{ID}:{what}_{s}"), SoldierFx { slot, step });
        }
        // 0.3.0: a soldier's dash with Conquering Sands, step by step
        module.add_native_effect(format!("{ID}:dash_{s}"), Dash { slot });
    }
    // 0.3.0 (the user, 2026-11-17: 「Q 沙兵真的冲过去」): Q's aim, the unit the controller's move goes to, the soldiers leaving
    module.add_native_effect(format!("{ID}:q_go"), QGo { wave: false });
    module.add_native_effect(format!("{ID}:q_wave"), QGo { wave: true });
    module.add_native_effect(format!("{ID}:q_pick"), QPick);
    module.add_native_effect(format!("{ID}:q_fly"), QFly);
    // 0.1.7: the line of sand to each soldier (the passive spawns its pieces; they hit nothing)
    module.add_native_effect(format!("{ID}:noop"), Noop);
    // 0.2.1: the disc and the standing walls run on while he is dead (his passive does not)
    module.add_native_effect(format!("{ID}:pulse"), Pulse);
    host.log(LogLevel::Info, "league_azir v1 loaded (Azir's Sun Disc, his guards facing the charge).");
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

    #[test]
    fn the_sim_tag_fits_a_buff_name() {
        assert!(format!("{SIM_TAG}{}", u64::MAX).len() <= BUFF_NAME_CAP);
    }

    #[test]
    fn a_caster_without_his_tag_borrows_his_simulations_number() {
        // 11-06's audit: a caster without the tag (an earlier life's queued stamp, another champion casting the copy's
        // skill) went by 0 - one row (0, id) for both of the server's twin presims and every other simulation; now the
        // first tagged unit's number, marked, still that simulation's alone
        let (a, b) = (borrowed([0, 7, 9]), borrowed([0, 8, 10]));
        assert_eq!((a, b), (7 | BORROWED, 8 | BORROWED));
        assert_ne!(a, 7, "never the tagged Azir's own rows");
        assert_eq!(borrowed([0, 0]), 0);
        assert_eq!(borrowed(Vec::new()), 0);
    }

    #[test]
    fn a_new_soldier_prunes_only_its_own_simulations_long_gone_ones() {
        // 0.2.1 cleared every simulation's soldiers past 4096 rows: the twins and the match on screen lost theirs at
        // different ticks (a soldier found again starts its age and out-of-reach count over)
        let s = |until| Soldier::new((0.0, 0.0), true, 1, until, 0, 0, 0);
        let mut map: HashMap<SoldierKey, Soldier> = HashMap::new();
        for no in 1..=5_000u64 {
            map.insert((no, 20, 0), s(100));
        }
        map.insert((7, 581, 1), s(100));   // his earlier life's soldier, 480 ticks past its checkpoints at 580
        map.insert((7, 581, 2), s(200));   // checkpoints stopped 380 ticks ago: kept (it could still be found)
        map.insert((7, 1029, 0), s(700));  // his soldier now
        prune_soldiers(&mut map, 7, 580, 480);
        assert!(!map.contains_key(&(7, 20, 0)) && !map.contains_key(&(7, 581, 1)));
        assert!(map.contains_key(&(7, 581, 2)) && map.contains_key(&(7, 1029, 0)));
        assert_eq!(map.len(), 5_000 - 1 + 2, "the other simulations' rows all stay");
        assert!(map.contains_key(&(8, 20, 0)) && map.contains_key(&(5_000, 20, 0)));
    }

    #[test]
    fn params_come_from_the_champion_data() {
        let p = parse_params(r#"{"d_dmg":70,"d_life":1800,"r_stamps":4,"x":1}"#);
        assert_eq!((p.d_dmg, p.d_life, p.r_stamps), (70, 1800, 4));
        assert_eq!(parse_params("{}"), Params::default());
        // 0.2.0: data that has s_tie asks his reach in its stabs and reads the crumble latch; an older copy (the career
        // save keeps the old definition) does not: no crumbling then
        assert!(!parse_params(r#"{"d_dmg":70}"#).tied);
        assert!(parse_params(r#"{"s_tie":56000}"#).tied);
        let copy = include_str!("../override/league_azir.data_champion");
        let at = copy.find("\"params\": {").expect("the copy's passive params");
        let params: String = copy[at + 10..].chars().take_while(|c| *c != '}').chain(std::iter::once('}')).collect();
        assert!(parse_params(&params.replace(['\r', '\n', ' '], "")).tied, "the copy has s_tie");
    }

    #[test]
    fn the_disc_hits_by_his_ability_power() {
        let p = Params::default();
        assert_eq!(disc_damage(&p, 0), 50);
        assert_eq!(disc_damage(&p, 200), 120);
    }

    #[test]
    fn the_wall_stops_where_the_data_stamps_it() {
        let p = Params::default();
        let stops = wall_stops(&p, (100_000.0, 50_000.0), (130_000.0, 50_000.0));
        assert_eq!(stops.len(), 5);
        assert_eq!(stops[0], ((112_000.0, 50_000.0), 4));
        assert_eq!(stops[4], ((160_000.0, 50_000.0), 20));
        let back = wall_stops(&p, (100_000.0, 50_000.0), (70_000.0, 50_000.0));
        assert_eq!(back[4].0, (40_000.0, 50_000.0));
    }

    #[test]
    fn the_guards_face_the_charge() {
        assert!(faces_right((0.0, 0.0), (10_000.0, 0.0), 1));
        assert!(!faces_right((10_000.0, 0.0), (0.0, 0.0), 0));
        assert!(faces_right((0.0, 0.0), (100.0, 9_000.0), 0));
        assert!(!faces_right((0.0, 0.0), (100.0, 9_000.0), 1));
    }

    #[test]
    fn the_wall_stands_where_it_stops_for_r_hold() {
        let p = Params::default();
        let w = standing(&p, (100_000.0, 100_000.0), (130_000.0, 100_000.0), 1000, true);
        assert_eq!(w.mid, (160_000.0, 100_000.0));
        assert_eq!((w.from, w.until), (1020, 1020 + p.r_hold));
    }

    #[test]
    fn the_wall_holds_them_on_their_side() {
        let (mid, dir, half) = ((0.0, 0.0), (1.0, 0.0), 30_000.0);
        // pushed past it: on the far side, left alone
        assert_eq!(hold(mid, dir, half, (20_000.0, 5_000.0), None), (1.0, None));
        // walking back into it: put back on the far face, the same height
        assert_eq!(hold(mid, dir, half, (2_000.0, 5_000.0), Some(1.0)), (1.0, Some((WALL_THICK, 5_000.0))));
        // through it in one step: back too
        assert_eq!(hold(mid, dir, half, (-9_000.0, -4_000.0), Some(1.0)), (1.0, Some((WALL_THICK, -4_000.0))));
        // round the end: free, and on the other side from now on
        assert_eq!(hold(mid, dir, half, (-9_000.0, 40_000.0), Some(1.0)), (-1.0, None));
        // Azir's side stays Azir's side
        assert_eq!(hold(mid, dir, half, (3_000.0, 0.0), Some(-1.0)), (-1.0, Some((-WALL_THICK, 0.0))));
    }

    #[test]
    fn the_insec_rushes_round_to_the_side_away_from_his_team() {
        let p = Params::default();
        // his team to the west: he ends east of the target, whichever side he dashed in from
        assert_eq!(behind(&p, (110_000.0, 0.0), (100_000.0, 0.0), Some((0.0, 0.0))), (115_000.0, 0.0));
        assert_eq!(behind(&p, (90_000.0, 0.0), (100_000.0, 0.0), Some((0.0, 0.0))), (115_000.0, 0.0));
        // no team to find: away from him (the data's RushMoveToBack)
        assert_eq!(behind(&p, (100_000.0, 10_000.0), (100_000.0, 0.0), None), (100_000.0, -15_000.0));
    }

    #[test]
    fn the_wall_carries_them_past_where_it_stands() {
        let p = Params::default();
        // the wall from (100000, 100000) eastward stops at (160000, 100000) and stands from tick 1020
        let w = standing(&p, (100_000.0, 100_000.0), (130_000.0, 100_000.0), 1000, true);
        let past = WALL_THICK + CARRY_PAST;
        for (at, now) in [((130_000.0, 105_000.0), 1005), ((100_000.0, 90_000.0), 1001), ((155_000.0, 100_000.0), 1016)] {
            let (dest, len, ticks, speed) = carry_plan(&w, at, now, p.r_speed).expect("short of the wall: carried");
            // past the far face, at the same height across the wall
            assert_eq!(dest, (160_000.0 + past, at.1));
            assert!((len - (160_000.0 + past - at.0)).abs() < 1e-6);
            // a forced move goes speed x ticks: that is the distance (rounded up by less than a tick's worth)
            assert!(speed * ticks >= len as usize && ((speed * ticks) as f64) < len + ticks as f64, "{speed} x {ticks}");
            // there by the time the wall stands
            assert!(speed <= CARRY_MAX_SPEED);
            assert!(now + ticks <= w.from, "{now} + {ticks} after {}", w.from);
        }
        // hit just before it stops: as fast as a carry goes, a tick or two late (the wall lets him through meanwhile)
        let (_, _, ticks, speed) = carry_plan(&w, (150_000.0, 100_000.0), 1019, p.r_speed).unwrap();
        assert_eq!((ticks, speed), (2, 10_000));
        // already past it: left alone
        assert_eq!(carry_plan(&w, (175_000.0, 100_000.0), 1005, p.r_speed), None);
    }

    #[test]
    fn once_carried_the_wall_keeps_them_past_it() {
        let p = Params::default();
        let w = standing(&p, (0.0, 0.0), (30_000.0, 0.0), 0, true);
        let half = p.r_half as f64;
        // landed past it: the far side, and walking back into it puts him back on the far face
        let side = side_after_carry(&w, (70_000.0, 2_000.0));
        assert_eq!(side, 1.0);
        assert_eq!(hold(w.mid, w.dir, half, (62_000.0, 2_000.0), Some(side)), (1.0, Some((60_000.0 + WALL_THICK, 2_000.0))));
        // a tenacious one stopped inside it: still the far side, out of it on that face
        let side = side_after_carry(&w, (57_000.0, 0.0));
        assert_eq!(hold(w.mid, w.dir, half, (57_000.0, 0.0), Some(side)), (1.0, Some((60_000.0 + WALL_THICK, 0.0))));
        // stopped well short (a wall of the map in the way): his side, not pulled through
        assert_eq!(side_after_carry(&w, (30_000.0, 0.0)), -1.0);
    }

    #[test]
    fn the_sweep_follows_the_data_wall() {
        let p = Params::default();
        // launched at tick 1000 from (100000, 100000) eastward: the centre 3000 a tick, radius 20000, stands at
        // (160000, 100000) from tick 1020
        let w = standing(&p, (100_000.0, 100_000.0), (130_000.0, 100_000.0), 1000, true);
        assert_eq!(wall_center(&w, 1000), (100_000.0, 100_000.0));
        assert_eq!(wall_center(&w, 1004), (112_000.0, 100_000.0));
        assert_eq!(wall_center(&w, 1030), (160_000.0, 100_000.0), "it stops where it stands");
        let body = 2_000.0;
        // 40000 ahead: reached once the centre is within 22000 of it - tick 1006 (118000), not 1005 (115000)
        assert!(!swept(&w, 1005, (140_000.0, 100_000.0), body));
        assert!(swept(&w, 1006, (140_000.0, 100_000.0), body));
        // beside its path, out of its reach
        assert!(!swept(&w, 1010, (130_000.0, 125_000.0), body));
        // at his feet, behind him: swept on the launch
        assert!(swept(&w, 1000, (90_000.0, 100_000.0), body));
        // past where it stops and out of reach: never; and nothing once it stands
        assert!(!swept(&w, 1020, (185_000.0, 100_000.0), body));
        assert!(!swept(&w, 1021, (160_000.0, 100_000.0), body));
    }

    #[test]
    fn a_wall_carries_each_unit_once() {
        let p = Params::default();
        let mut w = standing(&p, (100_000.0, 100_000.0), (130_000.0, 100_000.0), 1000, true);
        let first = take(&mut w, 7, (130_000.0, 100_000.0), true, 1005).expect("short of the wall: carried");
        assert_eq!(first.0, (160_000.0 + WALL_THICK + CARRY_PAST, 100_000.0));
        assert_eq!(w.sides.get(&7), Some(&1.0));
        assert_eq!((w.took.clone(), w.moved), (vec![7], 1));
        // the wall's hit after the sweep (or the other way round): not twice
        assert_eq!(take(&mut w, 7, (140_000.0, 100_000.0), true, 1007), None);
        // nor once he has landed (walls_tick takes him out of `carried`) and the sweep's pending turn comes
        w.carried.remove(&7);
        assert_eq!(take(&mut w, 7, (150_000.0, 100_000.0), true, 1010), None);
        assert_eq!(w.moved, 1);
        // a minion: carried, no side kept (the wall holds champions only)
        assert!(take(&mut w, 900, (120_000.0, 95_000.0), false, 1004).is_some());
        assert_eq!((w.sides.get(&900), w.moved), (None, 2));
        // past it already: left alone
        assert_eq!(take(&mut w, 8, (175_000.0, 100_000.0), true, 1005), None);
    }

    /// 2026-11-11 「沙皇R的大招推起来像是有三排士兵」: three stamps of three guards (each stamp's guards 6 px apart along a
    /// rightward charge, 14 px in depth) stood in three ranks; 0.2.4 stands single guards on the one line through the wall's
    /// middle across the charge, as wide as the wall holds, back to front.
    #[test]
    fn the_guards_stand_in_one_line_across_the_charge() {
        let mid = (500_000.0, 400_000.0);
        for dir in [(1.0, 0.0), (0.0, -1.0), (-0.6, 0.8), (0.70710678, 0.70710678), (-1.0, 0.0)] {
            let line = guard_line(mid, dir, 30_000.0, GUARD_COUNT);
            assert_eq!(line.len(), GUARD_COUNT);
            for &p in &line {
                let along = (p.0 - mid.0) * dir.0 + (p.1 - mid.1) * dir.1;
                assert!(along.abs() < 1.0, "{dir:?}: a guard {along:.1} off the line, along the charge");
                assert!(dist(p, mid) <= 30_000.0 + 1.0);
            }
            assert!(line.windows(2).all(|w| w[0].1 <= w[1].1), "{dir:?}: back to front {line:?}");
            let far = line.iter().map(|&p| dist(p, mid)).fold(0.0, f64::max);
            assert!((far - 30_000.0).abs() < 1.0, "{dir:?}: the ends at the wall's half width, {far}");
        }
        // a push to the right is one column (one x), a push up one row (one y)
        assert!(guard_line(mid, (1.0, 0.0), 30_000.0, GUARD_COUNT).iter().all(|p| (p.0 - mid.0).abs() < 1e-6));
        assert!(guard_line(mid, (0.0, -1.0), 30_000.0, GUARD_COUNT).iter().all(|p| (p.1 - mid.1).abs() < 1e-6));
        // no direction (a target on him): across a rightward charge
        assert!(guard_line(mid, (0.0, 0.0), 30_000.0, 3).iter().all(|p| (p.0 - mid.0).abs() < 1e-6));
        assert_eq!(guard_line(mid, (1.0, 0.0), 30_000.0, 1), vec![mid]);
    }

    /// The copy's single-guard views (make_override.py) play tags the main pack's guard sheet has, each with its dense
    /// twin (league.dll's hd.rs EFFECTS draws league_azir_guard dense), one hop long like the three-guard stamps.
    #[test]
    fn the_single_guards_are_in_the_copy_and_the_sheet() {
        let copy = include_str!("../override/league_azir.data_champion");
        let fanim = include_str!("../../../league/effects/league_azir_guard#anim.fanim");
        let p = Params::default();
        let hop = (p.r_len / p.r_stamps / p.r_speed) as f64 / 60.0;
        for (view, tag) in [("r_one_a", "one_r_a"), ("r_one_b", "one_r_b"), ("r_one_la", "one_l_a"), ("r_one_lb", "one_l_b")] {
            let at = copy.find(&format!("\"name\": \"{}\"", az(view))).unwrap_or_else(|| panic!("no {view} in the copy"));
            let body = &copy[at..at + copy[at..].find('}').unwrap()];
            assert!(body.contains(&format!("\"tag\": \"{tag}\"")) && body.contains("league/effects/league_azir_guard"), "{body}");
            for t in [tag.to_string(), format!("hd_{tag}")] {
                let at = fanim.find(&format!("\"{t}\":{{")).unwrap_or_else(|| panic!("no {t} in the sheet"));
                let d: f64 = fanim[at..].split("\"duration\":").nth(1).unwrap().split(',').next().unwrap().trim().parse().unwrap();
                assert!((d - hop).abs() < 0.002, "{t}: {d} s a frame against a hop's {hop}");
            }
        }
    }

    #[test]
    fn the_views_are_the_data_ones() {
        assert_eq!(az("r_guards_la"), "league_azir_r_guards_la");
        assert_eq!(az("disc_rise"), "league_azir_disc_rise");
        assert_eq!(az("ss_stab_l"), "league_azir_ss_stab_l");
    }

    #[test]
    fn a_soldier_faces_the_nearest_enemy() {
        assert!(turn_to((100_000.0, 0.0), Some((130_000.0, 5_000.0)), false));
        assert!(!turn_to((100_000.0, 0.0), Some((70_000.0, 0.0)), true));
        assert!(turn_to((100_000.0, 0.0), Some((101_000.0, 20_000.0)), true), "straight below: it keeps its way");
        assert!(!turn_to((100_000.0, 0.0), None, false));
    }

    /// The side soldier's tags (tools/art/rig_azir.py) last the ticks the stamps are queued by.
    #[test]
    fn the_side_soldier_tags_last_their_ticks() {
        let fanim = include_str!("../../../league/effects/league_azir_soldier_side#anim.fanim");
        let ms = |tag: &str| -> f64 {
            let at = fanim.find(&format!("\"{tag}\":{{")).unwrap_or_else(|| panic!("no {tag}"));
            let body = &fanim[at..at + fanim[at..].find("]}").unwrap()];
            body.split("\"duration\":").skip(1).map(|d| d.split(',').next().unwrap().parse::<f64>().unwrap()).sum::<f64>()
                * 1000.0
        };
        let p = Params::default();
        for (tag, ticks) in [("stand", p.ss_stand), ("rise", p.ss_rise), ("stab", p.ss_stab), ("dash", p.ss_dash)] {
            for side in ["r", "l"] {
                for pre in ["", "hd_"] {
                    let got = ms(&format!("{pre}{tag}_{side}"));
                    let want = ticks as f64 * 1000.0 / 60.0;
                    assert!((got - want).abs() <= 1.0, "{pre}{tag}_{side}: {got} ms against {ticks} ticks");
                }
            }
        }
    }

    /// Where a piece starts and ends along the line from `a`, game units.
    fn ends(a: Pt, (len, c, u): (usize, Pt, Pt)) -> (f64, f64) {
        let mid = (c.0 - a.0) * u.0 + (c.1 - a.1) * u.1;
        (mid - len as f64 * 500.0, mid + len as f64 * 500.0)
    }

    /// The line covers him to the soldier at every phase, its ends inside the two bodies (within the insets), in an
    /// even length the sheet has, pointing at the soldier.
    #[test]
    fn the_tether_runs_from_him_to_the_soldier() {
        let lines = [((100_000.0, 100_000.0), (140_000.0, 100_000.0)), ((100_000.0, 100_000.0), (70_000.0, 130_000.0)),
                     ((200_000.0, 50_000.0), (200_000.0, 100_000.0)), ((0.0, 0.0), (9_000.0, 4_000.0)),
                     ((0.0, 0.0), (TETHER_R, 0.0))];
        for (a, b) in lines {
            let d = dist(a, b);
            for tick in 0..FLOW_T * FLOW_P {
                let piece = tether_piece(a, b, tick).expect("in reach");
                let (len, _, u) = piece;
                assert!(len % 2 == 0 && (TETHER_MIN..=TETHER_MAX).contains(&len), "{d}: length {len}");
                assert!((u.0 - (b.0 - a.0) / d).abs() < 1e-9 && (u.1 - (b.1 - a.1) / d).abs() < 1e-9, "{d}: {u:?}");
                let (s, e) = ends(a, piece);
                assert!((0.0..=TETHER_INSET + 1e-6).contains(&s), "{d}: starts {s}");
                assert!(e >= d - TETHER_INSET - 1e-6 && e <= d + TETHER_INSET + 1e-6, "{d}: ends {e}");
            }
        }
    }

    /// The grains move a px toward the soldier every FLOW_T ticks: the piece's start does, and goes back FLOW_P - 1 px
    /// at the wrap (the grains, FLOW_P px apart, then look one px further on).
    #[test]
    fn the_sand_flows_toward_the_soldier() {
        let (a, b) = ((100_000.0, 100_000.0), (130_000.0, 120_000.0));
        let start = |tick: usize| ends(a, tether_piece(a, b, tick).unwrap()).0;
        for k in 0..FLOW_P - 1 {
            assert!((start((k + 1) * FLOW_T) - start(k * FLOW_T) - 1_000.0).abs() < 1e-6, "phase {k}");
            assert!((start(k * FLOW_T + FLOW_T - 1) - start(k * FLOW_T)).abs() < 1e-6, "still for FLOW_T ticks");
        }
        let back = start(FLOW_P * FLOW_T) - start((FLOW_P - 1) * FLOW_T);
        assert!((back + (FLOW_P - 1) as f64 * 1_000.0).abs() < 1e-6, "wrap {back}");
    }

    #[test]
    fn no_tether_out_of_reach_or_on_top_of_him() {
        let a = (100_000.0, 100_000.0);
        // the reach is League's 660 to the soldier's spot (the data's stab zone), checked before a piece is cut
        assert!(!in_reach(a, (a.0 + TETHER_R + 1.0, a.1), TETHER_R));
        assert!(in_reach(a, (a.0, a.1 - TETHER_R), TETHER_R));
        assert!(tether_piece(a, (a.0, a.1 - TETHER_R), 0).is_some());
        assert!(tether_piece(a, (a.0 + 7_000.0, a.1), 0).is_none());
        assert!(tether_piece(a, a, 0).is_none());
        // longer than the longest piece of the sheet: none
        assert!(tether_piece(a, (a.0 + (TETHER_MAX as f64 + 6.0) * 1_000.0, a.1), 0).is_none());
    }

    /// The root cause of 0.1.7's invisible line, as a rule: a piece must still be flying when the tick it is spawned on
    /// ends (it moves on that tick and a Linear projectile goes on the tick its flight ends), so its flight is
    /// TETHER_MOVES >= 2 steps of its speed, the first one onto the spot it is drawn on. 0.1.7 flew 1000 at 1000: one.
    #[test]
    fn a_tether_piece_outlives_its_tick() {
        assert!(TETHER_MOVES >= 2);
        for (c, u) in [((300_000.0, 400_000.0), (1.0, 0.0)), ((300_000.0, 400_000.0), (0.6, -0.8)),
                       ((50_000.0, 900_000.0), (-0.28, 0.96))] {
            let spec = tether_spec(21, 0, c, u);
            let (from, to) = ((spec.x as f64, spec.y as f64), (spec.target_x as f64, spec.target_y as f64));
            let flight = dist(from, to);
            let moves = (flight / spec.speed as f64).round() as usize;
            assert_eq!(moves, TETHER_MOVES, "{c:?} {u:?}: {flight} at {}", spec.speed);
            assert!(flight > spec.speed as f64 * 1.5, "one move would end it on its own tick");
            // its first move lands it on c (rounding: a unit)
            let first = (from.0 + u.0 * spec.speed as f64, from.1 + u.1 * spec.speed as f64);
            assert!(dist(first, c) <= 2.0, "{first:?} against {c:?}");
            // it flies along the line, toward the soldier
            assert!(((to.0 - from.0) * u.0 + (to.1 - from.1) * u.1) > 0.0);
            assert_eq!(spec.move_kind, ProjectileMoveKindV1::Linear.code());
        }
    }

    /// The pieces found a tick later count the line as drawn: within LIVE_NEAR of where they should lie.
    #[test]
    fn a_piece_found_a_tick_later_was_drawn() {
        let want = [(100_000.0, 100_000.0), (200_000.0, 50_000.0)];
        assert_eq!(pieces_found(&want, &[(100_400.0, 99_800.0), (200_000.0, 51_000.0), (5.0, 5.0)]), 2);
        assert_eq!(pieces_found(&want, &[(100_000.0, 103_000.0)]), 0, "gone (0.1.7: every piece)");
        assert_eq!(pieces_found(&[], &[(1.0, 1.0)]), 0);
    }

    /// Every soldier he can command gets a whole line: the longest one (his reach to the soldier's spot, its picture up
    /// to SLOT_AT off it) is a piece of the sheet.
    #[test]
    fn the_longest_line_in_reach_has_a_piece() {
        let reach = reach_of(&Params::default(), 10_000);
        assert_eq!(reach, TETHER_R, "League's 660: s_tie + his body");
        let a = (500_000.0, 500_000.0);
        for (ox, oy) in SLOT_AT {
            for k in 0..16 {
                let t = k as f64 * std::f64::consts::PI / 8.0;
                let spot = (a.0 + (reach - 1.0) * t.cos(), a.1 + (reach - 1.0) * t.sin());
                assert!(in_reach(a, spot, reach));
                let drawn = (spot.0 + ox, spot.1 + oy - TETHER_LIFT);
                assert!(tether_piece((a.0, a.1 - TETHER_LIFT), drawn, 0).is_some(), "slot ({ox},{oy}) at {t}");
            }
        }
    }

    /// League: out of his reach a soldier stops at once (the data's stab asks the reach), and crumbles after
    /// CRUMBLE_T ticks; the rise does not count; back in reach in time it stands on.
    #[test]
    fn a_soldier_out_of_his_reach_stops_then_crumbles() {
        let life = Params::default().s_life;
        // rising out of reach: nothing counted
        assert_eq!(soldier_step(0, 0, 1, false, true, false, life), (0, 1, None));
        // standing out of reach: counts up, crumbles past CRUMBLE_T
        let (mut out, mut age) = (0, 20);
        for k in 1..=CRUMBLE_T {
            let (o, a, why) = soldier_step(out, age, 20 + k, true, true, false, life);
            assert_eq!((o, why), (k, None));
            (out, age) = (o, a);
        }
        assert_eq!(soldier_step(out, age, 21 + CRUMBLE_T, true, true, false, life).2, Some(Crumble::OutOfReach));
        // back in reach: the count starts over
        assert_eq!(soldier_step(CRUMBLE_T, age, 60, true, false, false, life).0, 0);
        // a natural end is the data's (no crumble of ours): age = lived
        assert_eq!(soldier_step(0, life - 1, life, true, false, false, life).2, None);
    }

    /// League's soldiers expire twice as fast in an enemy turret's range: one that stood there all along goes at half
    /// its life.
    #[test]
    fn a_soldier_by_an_enemy_tower_ages_twice_as_fast() {
        let life = Params::default().s_life;
        let (mut age, mut gone) = (0, None);
        for lived in 1..=life {
            let (_, a, why) = soldier_step(0, age, lived, lived > 20, false, true, life);
            age = a;
            if why.is_some() {
                gone = Some((lived, why));
                break;
            }
        }
        assert_eq!(gone, Some((life / 2, Some(Crumble::Tower))));
        // a tower for a while only: the rest of its life ages one a tick
        let (_, a, why) = soldier_step(0, 300, 299, true, false, false, life);
        assert_eq!((a, why), (301, None));
    }

    /// The reach is the data's: P's s_tie (tools/kit/build_azir.py) plus his body is League's 660.
    #[test]
    fn the_reach_is_the_datas_s_tie() {
        let kit = include_str!("../../../tools/kit/build_azir.py");
        let at = kit.find("\"s_tie\": ").expect("s_tie in build_azir.P");
        let v: usize = kit[at + 9..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap();
        assert_eq!(v, Params::default().s_tie);
        assert_eq!(v as f64 + 10_000.0, TETHER_R);
    }

    /// The copy's every stab zone asks whether he stands within s_tie of the soldier (from the zone: the soldier's spot)
    /// and whether the soldier crumbled; its every soldier rising takes the slot's latch off.
    #[test]
    fn the_copys_stabs_ask_his_reach_and_the_latch() {
        let copy = include_str!("../override/league_azir.data_champion");
        let picks = copy.matches("\"from_projectile\": true").count();
        let stabs = copy.matches("\"effect_ref\": \"league_azir:stab_").count();
        assert!(picks >= stabs && stabs > 0, "{picks} picks from the zone for {stabs} stabs");
        for s in SLOTS {
            let latch = format!("\"buff_name\": \"league_azir_x{s}\"");
            let stabs = copy.matches(&format!("\"effect_ref\": \"league_azir:stab_{s}\"")).count();
            assert!(copy.matches(&latch).count() >= stabs, "every stab of slot {s} behind its latch");
            assert!(copy.contains(&format!("\"name\": \"league_azir_x{s}\"")), "the rise takes the latch off");
            // 0.2.1: and behind the out-of-reach mark of the tick
            let mark = format!("\"buff_name\": \"league_azir_o{s}\"");
            assert!(copy.matches(&mark).count() >= stabs, "every stab of slot {s} behind its out-of-reach mark");
        }
        assert_eq!(latch(1), "league_azir_xb");
        assert_eq!(out_mark(2), "league_azir_oc");
        // the main pack's data has neither (the flags are the copy's; `league_azir_x` alone is the decoy's)
        let main = include_str!("../../../league/champion/league_azir.data_champion");
        for s in SLOTS {
            assert!(!main.contains(&format!("league_azir_o{s}")) && !main.contains(&format!("league_azir_x{s}")));
        }
    }

    /// 0.3.1：Q 挪过去的沙兵还是原来那条命：出生时刻不变，年龄把冲的那几 tick 也算上；画面最多画到原来的 10 秒。
    #[test]
    fn a_moved_soldier_keeps_its_first_life() {
        let p = Params::default();
        // 第 100 tick 召出来、年龄 300（塔下多老了 100），第 400 tick 起冲，第 418 tick 到
        assert_eq!(carried_life(100, 300, 400, 418), (100, 318));
        // 原地站满的兵：最后一个检查点在出生后 s_life - s_step，画面本来就画到它再加 s_step + ss_stand，不会被截（晚一 tick 也不会）
        let born = 1000;
        assert!(born + p.s_life + 1 + p.ss_stand <= life_end(born, p.s_life, p.ss_stand));
        // 挪过的兵：到点的检查点再晚也只画到出生后 s_life 多一点
        assert!(life_end(born, p.s_life, p.ss_stand) <= born + p.s_life + 10);
    }

    /// 0.3.1：数据里挪过去的沙兵要问槽位的 b<槽> 和 z<槽>，召兵时挂 w<槽> / z<槽>；主包和副本一样。
    #[test]
    fn the_moved_soldiers_ask_their_first_life() {
        let copy = include_str!("../override/league_azir.data_champion");
        let main = include_str!("../../../league/champion/league_azir.data_champion");
        for (name, kit) in [("copy", copy), ("main", main)] {
            for s in SLOTS {
                for flag in ["z", "w"] {
                    assert!(kit.contains(&format!("\"buff_name\": \"league_azir_{flag}{s}\"")), "{name}: asks {flag}{s}");
                    assert!(kit.contains(&format!("\"name\": \"league_azir_{flag}{s}\"")), "{name}: hangs {flag}{s}");
                }
            }
        }
    }

    /// 0.2.1: the mark hangs every tick a soldier is out of reach, comes off when it is back. 0.2.3: a rising soldier too.
    #[test]
    fn the_out_of_reach_mark_follows_the_soldier() {
        assert_eq!(out_mark_step(true, false), Some(true), "just went out");
        assert_eq!(out_mark_step(true, true), Some(true), "still out: hung afresh");
        assert_eq!(out_mark_step(false, true), Some(false), "back in reach");
        assert_eq!(out_mark_step(false, false), None);
        assert!(OUT_MARK_T >= 2, "seen on OUT_MARK_T - 1 ticks, hung every tick");
    }

    /// 0.2.3 (the 11-08 logs: 19 `STAB CHECK FAILED` in ~28000 stabs, 67117-75869 from him against his reach 66000, all
    /// presims; slots a, b and c on one tick at 74568 - the cluster Q had just moved, still rising): a soldier rising out
    /// of his reach carries the mark from its first tick, so the copy's stab skips it; its time out of reach still counts
    /// toward the crumble only once it stands.
    #[test]
    fn a_soldier_rising_out_of_reach_carries_the_mark() {
        let (him, spot) = ((400_000.0, 400_000.0), (474_568.0, 400_000.0));
        let reach = reach_of(&Params::default(), 10_000);
        let away = !in_reach(him, spot, reach);
        assert!(away && reach == 66_000.0);
        // its rising ticks: the mark hangs (0.2.2: none - the stab went through), no crumble count
        let mut marked = false;
        let mut out = 0;
        for lived in 1..=Params::default().ss_rise {
            assert_eq!(out_mark_step(away, marked), Some(true), "rising tick {lived}: marked");
            marked = away;
            let (o, _, why) = soldier_step(out, lived - 1, lived, false, away, false, 480);
            assert_eq!((o, why), (0, None), "rising: not counted toward the crumble");
            out = o;
        }
        // standing: still marked, now counted; back in reach: the mark comes off
        assert_eq!(soldier_step(out, 20, 21, true, away, false, 480).0, 1);
        assert_eq!(out_mark_step(away, marked), Some(true));
        assert_eq!(out_mark_step(false, marked), Some(false));
    }

    /// 0.2.3: the disc he left when he died comes back to his next life - a respawn is a new entity, so it is kept by
    /// (simulation, player); 0.2.2 kept it by his body and no `DISC BACK` was ever written.
    #[test]
    fn the_disc_comes_back_to_his_next_life() {
        // 11-08: `[view m=4160 s=1] t=32334 #688 DEAD #362: the disc at (368000,592000) (1711 ticks left)`
        let up = Up { at: (368_000.0, 592_000.0), until: 32_334 + 1_711, next_shot: 32_340, next_stamp: 32_350 };
        let mut discs: HashMap<DiscKey, Up> = HashMap::new();
        discs.insert(disc_key(7, 4), up);
        assert!(discs.remove(&disc_key(8, 4)).is_none(), "the twin simulation's Azir of player 4 does not take it");
        let back = discs.remove(&disc_key(7, 4)).expect("his next life (another entity, player 4) takes it back");
        assert_eq!((back.at, back.until), (up.at, up.until));
    }

    /// 0.2.3: a death's pulse writes a line as it starts and one as it ends (`PulseRun`; 0.2.2 wrote 7696 `PULSE` lines by
    /// the launch's count); a run whose simulation stopped mid-pulse goes when that simulation starts another.
    #[test]
    fn a_deaths_pulse_has_one_line_at_its_start_and_one_at_its_end() {
        let mut r = PulseRun { disc: disc_key(7, 4), died: 100, last: 100, n: 0, told: None };
        let firsts: Vec<bool> = (101..=105).map(|t| r.step(t)).collect();
        assert_eq!(firsts, [true, false, false, false, false], "one START");
        assert_eq!((r.n, r.last), (5, 105), "the count kept for the END line");
        let mut runs = HashMap::from([((7, 30), r), ((7, 31), PulseRun { last: 50, ..r }), ((8, 30), PulseRun { last: 50, ..r })]);
        prune_runs(&mut runs, 7, 106);
        assert!(runs.contains_key(&(7, 30)), "still pulsing (last tick 105)");
        assert!(!runs.contains_key(&(7, 31)), "stopped at 50 without an end: its simulation's match is over");
        assert!(runs.contains_key(&(8, 30)), "another simulation's run is not this one's to drop");
    }

    /// 0.2.3: the stamps' and the line's pieces' lines (millions a launch): the first few, then 10, 20, 50, 100, ...
    #[test]
    fn the_stamp_and_tether_lines_are_sparse() {
        let logged: Vec<usize> = (1..=1_000_000).filter(|&k| sparse(k)).collect();
        assert_eq!(&logged[..12], &[1, 2, 3, 4, 5, 6, 10, 20, 50, 100, 200, 500]);
        assert_eq!(logged.len(), SPARSE_FIRST + 3 * 5 + 1, "a million stamps: 22 lines (every 500th: 2000)");
        assert!(sparse(5_000_000) && !sparse(5_000_001) && !sparse(7) && !sparse(15) && !sparse(300));
    }

    /// League: a disc on the ruins of a turret destroyed outside the enemy base - his anywhere, theirs but their base's.
    #[test]
    fn a_disc_rises_on_his_ruins_and_the_enemys_outside_their_base() {
        // the classic map's blue side (team 0): nexus (96000, 864000); red's nexus (864000, 96000)
        let towers = [(2, (48_000.0, 272_000.0), true), (14, (111_000.0, 784_000.0), true),
                      (3, (272_000.0, 48_000.0), false), (16, (784_000.0, 111_000.0), false),
                      (17, (848_000.0, 176_000.0), false), (9, (720_000.0, 240_000.0), false)];
        let ok: Vec<usize> = disc_towers(&towers, &[(864_000.0, 96_000.0)]).iter().map(|t| t.0).collect();
        assert_eq!(ok, vec![2, 14, 3, 9], "their two nexus towers are in their base; his base towers count");
        assert_eq!(disc_towers(&towers, &[]).len(), towers.len());
    }

    /// 0.3.3 (the user 11-29: 「沙皇的太阳圆盘现在会在防御塔没被推掉前就提前释放」): a recorded tower whose id is gone is a
    /// ruin only when no tower stands there now - the Rift's rebuilt inhibitors and revived towers come back under new ids
    /// at their old spots.
    #[test]
    fn a_tower_rebuilt_under_a_new_id_is_no_ruin() {
        let standing = [(400_000.0, 500_000.0), (592_000.0, 368_000.0)];
        assert!(standing_at((592_000.0, 368_000.0), &standing), "rebuilt at the very spot");
        assert!(standing_at((592_000.0 + SAME_SPOT - 1.0, 368_000.0), &standing));
        assert!(!standing_at((592_000.0 + SAME_SPOT + 1.0, 368_000.0), &standing), "a real ruin");
        assert!(!standing_at((48_000.0, 272_000.0), &[]), "nothing stands anywhere");
        // two towers of a map never stand this close (the classic map's nexus towers are tens of thousands apart)
        assert!(SAME_SPOT < 20_000.0 && TRACK_EVERY > 0);
        assert_eq!(nearest_tower(&[(7, (0.0, 0.0)), (9, (3.0, 4.0))], (3.0, 4.0)), (9, 0.0));
        assert_eq!(nearest_tower(&[], (3.0, 4.0)).0, usize::MAX);
    }

    /// League's 90-second cooldown (d_cd 5400) in place of once a game.
    #[test]
    fn the_disc_comes_back_after_its_cooldown() {
        let p = Params::default();
        assert!(disc_ready(0, 0));
        let next = 10_000 + p.d_cd;
        assert!(!disc_ready(next, next - 1));
        assert!(disc_ready(next, next));
        assert!(p.d_cd > p.d_life, "one disc at a time");
    }

    /// Risen on tick 100 (ss_rise 20): up from 120, its next stamp due on 124, its checkpoints keeping it to 150.
    #[test]
    fn the_tether_waits_for_the_soldier_to_stand() {
        assert!(!standing_up(120, 150, 124, 119), "still rising");
        assert!(standing_up(120, 150, 124, 120));
        assert!(standing_up(120, 150, 124, 126), "a stamp up to two ticks late");
        assert!(!standing_up(120, 150, 124, 127), "its stamps stopped");
        assert!(!standing_up(120, 150, 160, 150), "its checkpoints stopped");
    }

    /// Every length the passive can draw is a tag of the sheet (tools/art/fx_azir_tether.py) and a view of the copy
    /// (make_override.py).
    #[test]
    fn every_tether_length_is_drawn_and_a_view() {
        let fanim = include_str!("../effects/league_azir_tether#anim.fanim");
        let copy = include_str!("../override/league_azir.data_champion");
        for len in (TETHER_MIN..=TETHER_MAX).step_by(2) {
            assert!(fanim.contains(&format!("\"tether_{len}\":")), "tether_{len} not in the sheet");
            assert!(copy.contains(&format!("\"name\": \"{}\"", az(&format!("tether_{len}")))), "tether_{len} not a view");
        }
        assert!(!fanim.contains(&format!("\"tether_{}\":", TETHER_MAX + 2)));
        assert!(copy.contains("\"anim\": \"asset/league_azir/effects/league_azir_tether\""));
    }

    /// 2026-11-13 「沙皇的反推 好像推不到人」: a carry that stops short (tenacity, others' crowd control, his own dash) is
    /// pushed on until he is past the wall; not through the map, not after one who ran back, not for ever.
    #[test]
    fn a_carry_cut_short_is_pushed_on() {
        // past the landing line (or nearly): there
        assert_eq!(next_push(0.0, 50_000.0, 50_000.0, 0), Next::Landed);
        assert_eq!(next_push(LAND_NEAR, 50_000.0, 50_000.0, 3), Next::Landed);
        // the first landing short - a third cut by tenacity, or not moved at all (the host did not run it): pushed on
        assert_eq!(next_push(17_000.0, 50_000.0, 50_000.0, 0), Next::Push);
        assert_eq!(next_push(50_000.0, 50_000.0, 50_000.0, 0), Next::Push);
        // a push on that gained: again; one that gained less than PUSH_GAIN: the map in the way
        assert_eq!(next_push(5_000.0, 17_000.0, 50_000.0, 1), Next::Push);
        assert_eq!(next_push(16_000.0, 17_000.0, 50_000.0, 1), Next::Stuck);
        // ran back past where the wall found him: left alone; and never more than MAX_PUSHES
        assert_eq!(next_push(50_000.0 + RAN_BACK + 1.0, 50_000.0, 50_000.0, 0), Next::RanBack);
        assert_eq!(next_push(5_000.0, 9_000.0, 50_000.0, MAX_PUSHES), Next::Spent);
        // the wall keeps what it carries: where to, how far, from when
        let p = Params::default();
        let mut w = standing(&p, (100_000.0, 100_000.0), (130_000.0, 100_000.0), 1000, true);
        let plan = take(&mut w, 7, (130_000.0, 100_000.0), true, 1005).expect("short of the wall: carried");
        let ride = w.rides[&7];
        assert_eq!((ride.dest, ride.planned, ride.left, ride.pushes, ride.since, ride.champ), (plan.0, plan.1, plan.1, 0, 1005, true));
        // the landing line is where the plan ends
        assert!(ride_left(&w, plan.0).abs() < 1e-6);
        assert!((ride_left(&w, (130_000.0, 100_000.0)) - plan.1).abs() < 1e-6);
    }

    /// 0.2.6: the wall still comes out when the ult's target died after the dash behind - toward where it stood, if that
    /// was this cast (the wall follows the dash by 10 ticks).
    #[test]
    fn a_wall_without_its_target_goes_where_it_stood() {
        assert!(fresh_target(1000, 1010));
        assert!(fresh_target(1000, 1000 + LAST_TARGET_T));
        assert!(!fresh_target(1000, 1001 + LAST_TARGET_T));
        assert!(!fresh_target(1000, 990), "another simulation's clock");
    }

    /// 0.3.0 (the user, 2026-11-17: 「沙兵刺击穿透一条线」): a stab goes on through the one stabbed - everyone else within
    /// s_line plus their body of the line from the soldier, s_r long (at least to the one stabbed), takes it; nobody behind
    /// the soldier, beside the line or past its end, and the one stabbed only once (the data's own hit).
    #[test]
    fn a_stab_goes_through_a_line() {
        let p = Params::default();
        let soldier = (100_000.0, 100_000.0);
        let stabbed = (120_000.0, 100_000.0);
        let him = (60_000.0, 100_000.0);
        let end = stab_line(soldier, stabbed, him, p.s_r as f64).unwrap();
        assert!((end.0 - (100_000.0 + p.s_r as f64)).abs() < 1e-6 && (end.1 - 100_000.0).abs() < 1e-6);
        let body = 6_000.0;
        let units = [
            (1, stabbed, body),                                              // the one stabbed: the data's
            (2, (135_000.0, 108_000.0), body),                               // behind it, a little off the line
            (3, (130_000.0, 100_000.0 + p.s_line as f64 + body + 500.0), body), // beside it, just out of reach
            (4, (85_000.0, 100_000.0), body),                                // behind the soldier: the line starts there
            (5, (100_000.0 + (p.s_r + p.s_line) as f64 + body + 1_000.0, 100_000.0), body), // past the line's end
            (6, (110_000.0, 97_000.0), body),                                // between the soldier and the one stabbed
        ];
        assert_eq!(on_segment(&units, soldier, end, p.s_line as f64, &[1]), vec![2, 6]);
        // the one stabbed farther than the soldier's reach (the zone counts its body): the line reaches it all the same
        let far = (100_000.0, 150_000.0);
        let e2 = stab_line(soldier, far, him, p.s_r as f64).unwrap();
        assert!((dist(soldier, e2) - 50_000.0).abs() < 1e-6);
        // on top of the one it stabs (Q's landing, E's soldier): the way from him to it, on through it
        let on = (121_000.0, 102_000.0);
        let e3 = stab_line(on, stabbed, (60_000.0, 100_000.0), p.s_r as f64).unwrap();
        assert!((e3.1 - 102_000.0).abs() < 1e-6 && (e3.0 - (121_000.0 + p.s_r as f64)).abs() < 1e-6, "{e3:?}");
        assert_eq!(stab_line(soldier, soldier, soldier, 42_000.0), None);
        assert_eq!(scaled(75, 106, 200), 287);
    }

    /// 0.3.0 (the user, 2026-11-17: 「Q 沙兵真的冲过去」): a dash goes from the soldier's spot to the landing in q_travel
    /// ticks; its steps (every ss_dash) reach the whole path by its last one, whose picture ends as it lands.
    #[test]
    fn a_dash_slides_from_its_spot_to_the_landing() {
        let p = Params::default();
        let sl = Slide { from: (0.0, 0.0), to: (54_000.0, -18_000.0), t0: 1000, t1: 1000 + p.q_travel, right: true, cast: 1,
                         done: 0.0, chain: 1 };
        assert_eq!(slide_share(&sl, 1000), 0.0);
        assert_eq!(slide_share(&sl, 1000 + p.q_travel), 1.0);
        assert_eq!(slide_share(&sl, 5000), 1.0);
        assert!((slide_share(&sl, 1000 + p.q_travel / 2) - 0.5).abs() < 1e-9);
        assert_eq!(lerp(sl.from, sl.to, 0.5), (27_000.0, -9_000.0));
        // the chain's steps: the first as they leave, then every ss_dash while one more fits before the landing
        let mut steps = vec![sl.t0];
        while steps.last().unwrap() + p.ss_dash < sl.t1 {
            steps.push(steps.last().unwrap() + p.ss_dash);
        }
        let last = *steps.last().unwrap();
        assert_eq!(slide_share(&sl, last + p.ss_dash), 1.0, "the last step deals to the end of the path");
        assert!(last < sl.t1 && last + p.ss_dash >= sl.t1, "its picture ends as it lands ({last})");
        // League's soldiers run ~1000-1600 a second: a dash across Q's reach (75000 = 750) is about as fast
        let speed = 75_000.0 / p.q_travel as f64 * 60.0 / 100.0;
        assert!((1_000.0..=3_000.0).contains(&speed), "{speed} League units a second");
        assert!(dash_faces_right((0.0, 0.0), (10_000.0, 30_000.0), false));
        assert!(!dash_faces_right((0.0, 0.0), (-10_000.0, 30_000.0), true));
        assert!(dash_faces_right((0.0, 0.0), (500.0, 30_000.0), true), "straight down: it keeps its way");
    }

    /// 0.3.0: the dashes of one Conquering Sands deal to each enemy once, however many paths cross it; a soldier's path
    /// is q_w plus the body wide either side.
    #[test]
    fn a_cast_deals_to_each_enemy_once() {
        let p = Params::default();
        let units = [(7, (30_000.0, 4_000.0), 10_000.0), (8, (30_000.0, 30_000.0), 10_000.0), (9, (60_000.0, 0.0), 6_000.0)];
        let mut hit = Vec::new();
        // soldier a's path along y = 0 meets #7 (4000 off) and #9 at its end, not #8
        let a = on_segment(&units, (0.0, 0.0), (60_000.0, 0.0), p.q_w as f64, &hit);
        assert_eq!(a, vec![7, 9]);
        hit.extend(a);
        // soldier b's path passes #7 and #8: #7 was dealt to already
        let b = on_segment(&units, (30_000.0, -20_000.0), (30_000.0, 40_000.0), p.q_w as f64, &hit);
        assert_eq!(b, vec![8]);
        assert_eq!(seg_dist((5.0, 5.0), (0.0, 0.0), (0.0, 0.0)), dist((5.0, 5.0), (0.0, 0.0)));
    }

    /// 0.3.0: Q's move goes to the unit Q aimed at while it stands, else to the nearest enemy where it stood (within
    /// ANCHOR_R), else nowhere.
    #[test]
    fn q_moves_to_its_target_or_the_nearest_where_it_stood() {
        let aim = Aim { target: 40, at: (500_000.0, 400_000.0), tick: 100, wave: false };
        // no move took it (no controller run, nobody to land on): its Q is owed after AIM_FRESH ticks; a wave's never
        assert!(!aim_owed(&aim, 100 + AIM_FRESH) && aim_owed(&aim, 101 + AIM_FRESH));
        assert!(!aim_owed(&Aim { wave: true, ..aim }, 1000));
        let units = [(41, (520_000.0, 400_000.0), 6_000.0), (42, (505_000.0, 395_000.0), 6_000.0),
                     (43, (600_000.0, 400_000.0), 10_000.0)];
        assert_eq!(anchor(&aim, true, &units), Some(40));
        assert_eq!(anchor(&aim, false, &units), Some(42));
        assert_eq!(anchor(&aim, false, &units[2..]), None, "nobody near where it stood");
        assert!(AIM_FRESH > 4, "the controller runs every 3 ticks while q_go (4 ticks) is up");
    }

    /// 0.3.0: the per-Azir maps (aims, anchors, casts) stay bounded - past KEEP_ROWS only the simulation writing keeps its
    /// rows.
    #[test]
    fn the_q_maps_stay_bounded() {
        let mut m: HashMap<(u64, usize), u8> = HashMap::new();
        for no in 0..KEEP_ROWS as u64 {
            m.insert((no, 5), 0);
        }
        keep_rows(&mut m, 7);
        assert_eq!(m.len(), 1);
        assert!(m.contains_key(&(7, 5)));
        let mut small: HashMap<(u64, usize), u8> = HashMap::from([((1, 1), 0), ((2, 2), 0)]);
        keep_rows(&mut small, 1);
        assert_eq!(small.len(), 2, "under the cap nothing goes");
    }

    /// 0.3.0: the copy aims Q's move with the add-on (q_go / q_wave, q_pick, q_fly) and draws the dash (ss_dash views); its
    /// parameters carry s_line (the line stab) and are the defaults - the main pack's data has none of these.
    #[test]
    fn the_copy_dashes_and_pierces() {
        let copy = include_str!("../override/league_azir.data_champion");
        for n in ["q_go", "q_wave", "q_pick", "q_fly"] {
            assert!(copy.contains(&format!("\"effect_ref\": \"league_azir:{n}\"")), "no league_azir:{n} in the copy");
        }
        for side in ["r", "l"] {
            assert!(copy.contains(&format!("\"name\": \"league_azir_ss_dash_{side}\"")), "no ss_dash_{side} view in the copy");
        }
        let at = copy.find("\"params\": {").expect("the copy's passive params");
        let params: String = copy[at + 10..].chars().take_while(|c| *c != '}').chain(std::iter::once('}')).collect();
        let p = parse_params(&params.replace(['\r', '\n', ' '], ""));
        assert_eq!(p, Params { tied: true, lined: true, ..Params::default() }, "the copy's numbers are the defaults");
        assert!(copy.contains(&format!("\"buff_name\": \"{QC}\"")), "the landing's stab asks qc");
        let main = include_str!("../../../league/champion/league_azir.data_champion");
        assert!(!main.contains("\"Native\""));
        assert!(!main.contains(QT) && !main.contains(QC));
    }

}
