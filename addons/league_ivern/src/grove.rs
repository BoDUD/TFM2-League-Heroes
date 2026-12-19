//! 艾翁被动「森林之友」（Friend of the Forest，v0.4.0，2026-12-03）：
//!
//! 在《英雄联盟》中，艾翁无法攻击普通野怪（史诗野怪小龙 / 大龙 / 峡谷先锋 / 虚空巢虫除外），也不会受到普通野怪的攻击。
//! 他靠近普通野怪营地时短暂引导并消耗一定生命值，在营地脚下种下一片「小树林（小植被）」；小树林随时间自动成长（成长时长随
//! 等级递减），期间艾翁可以离开去给其他营地种小树林或支援队友；小树林成熟发金光后，艾翁返回轻触即可瞬间解救并收获整窝野怪
//! 的全部金币与经验；若内置惩戒充能就绪，还可在种下后用惩戒光柱直接瞬间解救；5 级起解救大型 Buff 营地时，会在营地留下一颗
//! 「森林馈赠」光球，让第一位路过的友方英雄免费获得一份增益。
//!
//! 兼容性与架构：
//! - **原版 5v5 地图**（`Map::Native`，12 级上限，营地 40 秒刷新）与 **Rin 的召唤师峡谷**（`Map::Rift`，18 级上限，大地图）
//!   均自适应成长时间、血量消耗、营地聚类半径与视野/寻路距离；
//! - **完全零全局玩法状态**：每份模拟的营地小树林、引导、惩戒充能与馈赠光球均保存在各自的 [`GrovePassive`] 实例里，通过
//!   零属性标记 buff（营地怪身上的 `league_ivern_gm_<team>` / `league_ivern_gr_<team>` 与艾翁身上的 `league_ivern_ggo:` /
//!   `league_ivern_gnx:`）与 AI 钩子 [`GroveAi`] 通信，服务端并行预模拟与客户端观战画面 100% 一致；
//! - **视觉特效**（`effects/league_ivern_grove#sheet.png`，`tools/art/fx_ivern_grove.py`）：
//!   `grove_1`（1/3 成长环）→ `grove_2`（2/3 成长环 + 嫩芽蘑菇）→ `grove_3`（即将成熟）→ `grove_ready`（金绿满环开花发光），
//!   以及引导光环 `channel`、种下波纹 `plant`、解救绽放 `free`、惩戒光柱 `smite`、5 级共享光球 `gift_red`/`gift_blue`/`gift_green`。

use game_places::pickup::{self, Chase};
use game_places::terrain::{map_of_sim, Map};
use mod_api_stable::*;

use super::{head, tally, wlog, HERO, ID};

// ===================== 常量 =====================

/// AI 钩子优先级：排在 league_ult_press (100) 之后、league_unlock_guard (i32::MAX) 之前（同 league_locke 110）。
pub const AI_PRIORITY: i32 = 110;

/// 营地主怪身上的视觉 buff（对应 override 的 view_buffs，z = -2 画在野怪脚下）。
pub const V_GROW_1: &str = "league_ivern_grove_1";
pub const V_GROW_2: &str = "league_ivern_grove_2";
pub const V_GROW_3: &str = "league_ivern_grove_3";
pub const V_READY: &str = "league_ivern_grove_ready";
pub const ALL_VISUALS: [&str; 4] = [V_GROW_1, V_GROW_2, V_GROW_3, V_READY];

/// 艾翁引导种植小树林时的脚下视觉 buff（同时告诉 AI 正在引导）。
pub const V_CHANNEL: &str = "league_ivern_grove_channel";

/// 一次性特效（override 的 view_effects）。
pub const FX_PLANT: &str = "league_ivern_grove_plant";
pub const FX_FREE: &str = "league_ivern_grove_free";
pub const FX_SMITE: &str = "league_ivern_grove_smite";
pub const FX_GIFT_RED: &str = "league_ivern_grove_gift_r";
pub const FX_GIFT_BLUE: &str = "league_ivern_grove_gift_b";
pub const FX_GIFT_GREEN: &str = "league_ivern_grove_gift_g";

/// 复用主包艾翁已有的官方英雄联盟音效（创意工坊无需额外音频文件）。
pub const SFX_PLANT: &str = "league_ivern_w";
pub const SFX_FREE: &str = "league_ivern_e_burst";
pub const SFX_SMITE: &str = "league_ivern_q_hit";

/// 营地内每只野怪身上的队伍归属标记（无画面，供 GroveAi O(1) 判断该野怪是否已种/已熟；区分蓝 0 / 红 1 防止镜像局互串）。
pub const M_GROWING: [&str; 2] = ["league_ivern_gm_0", "league_ivern_gm_1"];
pub const M_READY: [&str; 2] = ["league_ivern_gr_0", "league_ivern_gr_1"];

/// 挂在艾翁身上的寻路坐标前缀（pickup::spot_tag）：成熟待收获的营地 / 最快成熟的成长中营地。
pub const GO_TAG: &str = "league_ivern_ggo:";
pub const NEXT_TAG: &str = "league_ivern_gnx:";

/// 5 级起原版地图无自带野怪 Buff 时的森林馈赠 Buff 名。
pub const GIFT_RED_BUFF: &str = "league_ivern_g_red";
pub const GIFT_BLUE_BUFF: &str = "league_ivern_g_blue";

/// 惩戒最大充能层数、两次惩戒最短间隔（15 秒，英雄联盟原版）、种下后惩戒延迟（0.2 秒让玩家看清小树林出现）。
pub const SMITE_MAX: usize = 2;
pub const SMITE_GAP: usize = 15 * 60;
pub const SMITE_DELAY: usize = 12;

/// 森林馈赠光球：5 级起触发，留在地上 45 秒，每 28 tick（与 4 帧 0.48s 动画无缝衔接）重播悬浮光球特效，原版图赐福持续 60 秒。
pub const GIFT_MIN_LEVEL: usize = 5;
pub const GIFT_LIFE: usize = 45 * 60;
pub const GIFT_VFX_EVERY: usize = 28;
pub const GIFT_FALLBACK_T: usize = 60 * 60;

/// 同一营地内野怪的聚类半径（世界单位）：两张图各营地间距均 ≥ 150k，营地内部 ≤ 45k。
pub fn cluster_r(map: Map) -> f64 {
    match map {
        Map::Native => 48_000.0,
        Map::Rift => 70_000.0,
    }
}

/// 开始引导种植的距离 / 收获成熟小树林的距离 / 惩戒距离 / 队友拾取光球距离。
pub fn plant_r(map: Map) -> f64 {
    match map {
        Map::Native => 26_000.0,
        Map::Rift => 32_000.0,
    }
}

pub fn harvest_r(map: Map) -> f64 {
    match map {
        Map::Native => 28_000.0,
        Map::Rift => 34_000.0,
    }
}

pub fn smite_r(map: Map) -> f64 {
    match map {
        Map::Native => 48_000.0,
        Map::Rift => 60_000.0,
    }
}

pub fn gift_pick_r(map: Map) -> f64 {
    match map {
        Map::Native => 24_000.0,
        Map::Rift => 30_000.0,
    }
}

/// 引导种植小树林的时间（原版 1 秒 / 峡谷 1.5 秒）。
pub fn channel_ticks(map: Map) -> usize {
    match map {
        Map::Native => 60,
        Map::Rift => 90,
    }
}

/// 惩戒充能周期（原版 60 秒 / 峡谷 90 秒，英雄联盟原版 90 秒）。
pub fn smite_recharge(map: Map) -> usize {
    match map {
        Map::Native => 60 * 60,
        Map::Rift => 90 * 60,
    }
}

/// 敌方英雄在此距离内时不主动切入野怪逻辑（先打架）；更近时直接打断引导。
pub fn fight_r(map: Map) -> f64 {
    match map {
        Map::Native => 75_000.0,
        Map::Rift => 95_000.0,
    }
}

pub fn interrupt_foe_r(map: Map) -> f64 {
    match map {
        Map::Native => 60_000.0,
        Map::Rift => 78_000.0,
    }
}

/// 脱战时主动前往收获成熟小树林 / 串联种植下一组未标记营地的最大距离。
pub fn collect_far(map: Map) -> f64 {
    match map {
        Map::Native => 380_000.0,
        Map::Rift => 720_000.0,
    }
}

pub fn chain_r(map: Map) -> f64 {
    match map {
        Map::Native => 320_000.0,
        Map::Rift => 620_000.0,
    }
}

/// 附近队友在交战时让出控制权，让艾翁去支援 / Gank。
pub fn gank_sense_r(map: Map) -> f64 {
    match map {
        Map::Native => 200_000.0,
        Map::Rift => 320_000.0,
    }
}

/// 小树林成长成熟所需 tick（随等级线性缩短）：
/// - 原版 5v5（最高 12 级，营地 40s 刷新）：1 级 12 秒（720）→ 11–12 级 2 秒（120）；
/// - 召唤师峡谷（最高 18 级，营地 165–360s 刷新）：1 级 30 秒（1800）→ 18 级 1.5 秒（90）。
pub fn grow_ticks(level: usize, map: Map) -> usize {
    match map {
        Map::Native => {
            let lv = level.clamp(1, 12);
            (13usize.saturating_sub(lv)).max(2) * 60
        }
        Map::Rift => {
            let lv = level.clamp(1, 18);
            let secs = 30.0 - (lv - 1) as f64 * (28.5 / 17.0);
            (secs * 60.0).round() as usize
        }
    }
}

/// 种植一次小树林消耗的生命值（随等级从 15% 最大生命递减至 6%，呼应英雄联盟 22.5%→8% 基础生命）。
pub fn hp_cost(max_hp: usize, level: usize, map: Map) -> usize {
    let cap = match map {
        Map::Native => 12usize,
        Map::Rift => 18usize,
    };
    let lv = level.clamp(1, cap);
    // 150 permille -> 60 permille
    let permille = 150 - (lv - 1) * 90 / (cap - 1);
    (max_hp * permille / 1000).max(1)
}

/// 种植后至少保留这么多生命才允许开始种植（防残血把自己种死或无法回城）。
pub fn min_hp_keep(max_hp: usize) -> usize {
    (max_hp * 15 / 100).max(100)
}

/// 艾翁当前血量是否足够安全地种下一片小树林。
pub fn can_afford(hp: usize, max_hp: usize, level: usize, map: Map) -> bool {
    let cost = hp_cost(max_hp, level, map);
    hp > cost.saturating_add(min_hp_keep(max_hp))
}

// ===================== 通用工具 =====================

pub fn dist(a: (u64, u64), b: (u64, u64)) -> f64 {
    let dx = a.0 as f64 - b.0 as f64;
    let dy = a.1 as f64 - b.1 as f64;
    (dx * dx + dy * dy).sqrt()
}

/// 名字像史诗野怪吗（双保险：除了 EntityKindV1::Jungle 之外再按名字排除大小龙 / 先锋 / 巢虫）。
pub fn is_epic_name(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    ["epic", "serpen", "baron", "drake", "dragon", "herald", "voidgrub", "grub", "morgard"]
        .iter()
        .any(|k| low.contains(k))
}

/// 这个实体是不是受「森林之友」影响的普通野怪（非史诗野怪）。
pub fn is_jungle_monster(e: &StableEntity<'_, '_>) -> bool {
    matches!(e.kind(), Some(EntityKindV1::Jungle))
        && e.name().is_none_or(|n| !is_epic_name(&n))
}

/// 这片营地是不是敌方半区（原版图与召唤师峡谷均为蓝方左下 y > x、红方右上 x > y）。
pub fn is_enemy_side(pos: (u64, u64), team: usize, map: Map) -> bool {
    let margin = match map {
        Map::Native => 80_000i64,
        Map::Rift => 140_000i64,
    };
    let diff = pos.0 as i64 - pos.1 as i64; // >0: top-right (Red side), <0: bottom-left (Blue side)
    if team == 0 {
        diff > margin
    } else {
        -diff > margin
    }
}

/// 5 级森林馈赠的光球类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GiftKind {
    Red,
    Blue,
    Green,
}

impl GiftKind {
    pub fn fx(self) -> &'static str {
        match self {
            GiftKind::Red => FX_GIFT_RED,
            GiftKind::Blue => FX_GIFT_BLUE,
            GiftKind::Green => FX_GIFT_GREEN,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GiftKind::Red => "red",
            GiftKind::Blue => "blue",
            GiftKind::Green => "green",
        }
    }
}

/// 按野怪名字判断是不是红 / 蓝大型 Buff 营地（原版图犀牛 / 树桩，峡谷红 / 蓝 Buff）。
pub fn buff_camp_kind(name: &str) -> Option<GiftKind> {
    let low = name.to_ascii_lowercase();
    if low.contains("red") || low.contains("bramble") || low.contains("rhino") {
        Some(GiftKind::Red)
    } else if low.contains("blue") || low.contains("sentinel") || low.contains("tree") || low.contains("stump") {
        Some(GiftKind::Blue)
    } else {
        None
    }
}

/// 原版图野怪本身不给 Buff 时的森林馈赠 Buff（5 级起留给队友）。
pub fn fallback_gift_buff(kind: GiftKind) -> BuffV1 {
    match kind {
        GiftKind::Red => {
            let mut b = BuffV1::timed(GIFT_RED_BUFF, GIFT_FALLBACK_T);
            b.attack_mult = 12;
            b.move_speed_mult = 8;
            b
        }
        GiftKind::Blue | GiftKind::Green => {
            let mut b = BuffV1::timed(GIFT_BLUE_BUFF, GIFT_FALLBACK_T);
            b.magic_power_mult = 12;
            b.skill_cooldown_mult = -15;
            b
        }
    }
}

/// 打断引导 / 阻止收获的硬控（不含我们自己的 Animation("skill")）。
const HARD_CC: [CcKindV1; 7] = [
    CcKindV1::Airborne,
    CcKindV1::Stun,
    CcKindV1::Bind,
    CcKindV1::Taunt,
    CcKindV1::Fear,
    CcKindV1::Charm,
    CcKindV1::ForceMove,
];

fn has_hard_cc(e: &StableEntity<'_, '_>) -> bool {
    (0..e.cc_count())
        .filter_map(|i| e.cc_at(i))
        .any(|c| HARD_CC.iter().any(|k| k.code() == c.kind))
}

fn has_skill_anim_cc(e: &StableEntity<'_, '_>) -> bool {
    (0..e.cc_count())
        .filter_map(|i| e.cc_at(i))
        .any(|c| CcKindV1::from_code(c.kind) == Some(CcKindV1::Animation) && c.name() == "skill")
}

/// 只有在单位身上**全都是**我们挂的 Animation("skill") 时才安全清掉，绝不误清敌方控制。
fn clear_only_our_anim_cc(sim: &mut StableSim<'_>, id: usize) {
    let safe = sim.get_entity(id).is_some_and(|e| {
        let n = e.cc_count();
        n > 0
            && (0..n).filter_map(|i| e.cc_at(i)).all(|c| {
                CcKindV1::from_code(c.kind) == Some(CcKindV1::Animation) && c.name() == "skill"
            })
    });
    if safe {
        sim.entity_clear_cc(id);
    }
}

fn has_buff_on(e: &StableEntity<'_, '_>, name: &str) -> bool {
    e.any_buff(|b| b.name() == name)
}

fn refresh_timed(sim: &mut StableSim<'_>, id: usize, name: &str, ticks: usize) {
    sim.entity_remove_buff(id, name);
    sim.add_buff(id, &BuffV1::timed(name, ticks));
}

// ===================== 成长阶段与惩戒充能 =====================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Grow1,
    Grow2,
    Grow3,
    Ready,
}

impl Stage {
    pub fn visual(self) -> &'static str {
        match self {
            Stage::Grow1 => V_GROW_1,
            Stage::Grow2 => V_GROW_2,
            Stage::Grow3 => V_GROW_3,
            Stage::Ready => V_READY,
        }
    }

    pub fn is_ready(self) -> bool {
        self == Stage::Ready
    }
}

pub fn stage_of(tick: usize, planted: usize, ready: usize) -> Stage {
    if tick >= ready {
        return Stage::Ready;
    }
    let total = ready.saturating_sub(planted).max(1);
    let elapsed = tick.saturating_sub(planted);
    if elapsed * 3 < total {
        Stage::Grow1
    } else if elapsed * 3 < total * 2 {
        Stage::Grow2
    } else {
        Stage::Grow3
    }
}

/// 内置惩戒充能（最多 2 层，开局 1 层就绪，用来瞬间解救关键营地或敌方反野）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Smite {
    pub charges: usize,
    pub next_charge: Option<usize>,
    pub last_used: Option<usize>,
}

impl Default for Smite {
    fn default() -> Self {
        Self { charges: 1, next_charge: None, last_used: None }
    }
}

impl Smite {
    pub fn tick(&mut self, now: usize, map: Map) {
        if self.charges >= SMITE_MAX {
            self.next_charge = None;
            return;
        }
        let period = smite_recharge(map);
        let due = *self.next_charge.get_or_insert(now + period);
        if now >= due {
            self.charges += 1;
            self.next_charge = (self.charges < SMITE_MAX).then_some(due + period);
        }
    }

    pub fn can_use(&self, now: usize) -> bool {
        self.charges > 0 && self.last_used.is_none_or(|t| now >= t + SMITE_GAP)
    }

    pub fn use_charge(&mut self, now: usize, map: Map) {
        if self.charges == 0 {
            return;
        }
        self.charges -= 1;
        self.last_used = Some(now);
        if self.next_charge.is_none() {
            self.next_charge = Some(now + smite_recharge(map));
        }
    }
}

/// 该不该在种下这片小树林后用惩戒瞬间解救：敌方半区反野、大型 Buff 营地、或惩戒已经满 2 层。
pub fn should_smite(smite: &Smite, now: usize, pos: (u64, u64), team: usize, map: Map, buff_kind: Option<GiftKind>) -> bool {
    smite.can_use(now) && (is_enemy_side(pos, team, map) || buff_kind.is_some() || smite.charges >= SMITE_MAX)
}

// ===================== 营地聚类 =====================

#[derive(Clone, Debug)]
pub struct MonsterInfo {
    pub id: usize,
    pub pos: (u64, u64),
    pub radius: f64,
    pub max_hp: usize,
    pub name: String,
    pub growing_mine: bool,
    pub ready_mine: bool,
}

/// 扫描场上所有活着的普通野怪。
pub fn scan_monsters(sim: &StableSim<'_>, side: usize) -> Vec<MonsterInfo> {
    let s = side.min(1);
    (0..sim.entity_count())
        .filter_map(|i| sim.entity_at(i))
        .filter(|e| e.is_alive() && is_jungle_monster(e))
        .map(|e| MonsterInfo {
            id: e.id(),
            pos: e.pos(),
            radius: e.radius() as f64,
            max_hp: e.hp().1,
            name: e.name().unwrap_or_default(),
            growing_mine: has_buff_on(&e, M_GROWING[s]),
            ready_mine: has_buff_on(&e, M_READY[s]),
        })
        .collect()
}

/// 把与 `seed_id` 同属一窝（连通半径 `r` 内）的野怪聚成一个营地：(anchor_id, member_ids, anchor_pos, camp_buff_kind)。
pub fn cluster_camp(monsters: &[MonsterInfo], seed_id: usize, r: f64) -> Option<(usize, Vec<usize>, (u64, u64), Option<GiftKind>)> {
    let seed = monsters.iter().find(|m| m.id == seed_id)?;
    let mut group = vec![seed];
    let mut i = 0;
    while i < group.len() {
        let cur = group[i];
        for cand in monsters {
            if !group.iter().any(|g| g.id == cand.id) && dist(cur.pos, cand.pos) <= r {
                group.push(cand);
            }
        }
        i += 1;
    }
    let anchor = group
        .iter()
        .copied()
        .max_by(|a, b| a.max_hp.cmp(&b.max_hp).then(b.id.cmp(&a.id)))?;
    let ids: Vec<usize> = group.iter().map(|m| m.id).collect();
    let kind = group.iter().find_map(|m| buff_camp_kind(&m.name));
    Some((anchor.id, ids, anchor.pos, kind))
}

// ===================== 被动里的「森林之友」状态 =====================

#[derive(Clone, Debug)]
struct Channel {
    anchor: usize,
    pos: (u64, u64),
    finish: usize,
}

#[derive(Clone, Debug)]
struct Grove {
    no: usize,
    anchor: usize,
    members: Vec<usize>,
    pos: (u64, u64),
    planted: usize,
    ready: usize,
    stage: Stage,
    buff_kind: Option<GiftKind>,
    /// 种下后约定在这一拍触发惩戒瞬间解救（None = 自然成长）。
    smite_at: Option<usize>,
}

#[derive(Clone, Debug)]
struct Gift {
    no: usize,
    team: usize,
    pos: (u64, u64),
    kind: GiftKind,
    buff: BuffV1,
    until: usize,
    next_vfx: usize,
}

/// 5 级起解救营地后下一拍核对艾翁身上有没有地图新给的 Buff（如峡谷的红 / 蓝 Buff）。
#[derive(Clone, Debug)]
struct PendingGift {
    pos: (u64, u64),
    team: usize,
    fallback: Option<GiftKind>,
    before: Vec<String>,
    check_at: usize,
}

#[derive(Clone, Default)]
pub struct GrovePassive {
    map: Option<Map>,
    smite: Smite,
    channel: Option<Channel>,
    channel_hit: bool,
    groves: Vec<Grove>,
    gifts: Vec<Gift>,
    pending_gift: Option<PendingGift>,
    /// 非史诗野怪伤害触发 on_damaged 时若接近满血被 max_hp 截断，余量在下一拍补回（绝不穿透护盾白嫖回血）。
    pending_refund: usize,
    harvesting: bool,
    grove_n: usize,
    gift_n: usize,
    freed_n: usize,
    smited_n: usize,
    had_go: bool,
    had_next: bool,
}

impl GrovePassive {
    pub fn is_harvesting(&self) -> bool {
        self.harvesting
    }

    pub fn has_gifts(&self) -> bool {
        !self.gifts.is_empty()
    }

    /// 阵亡期间继续维护 5 级森林馈赠光球，让路过队友照常拾取。
    pub fn tick_gifts_only(&mut self, sim: &mut StableSim<'_>, me: usize) {
        let tick = sim.tick();
        let map = self.resolve_map(sim);
        let gpr = gift_pick_r(map);
        let mut live_gifts = Vec::with_capacity(self.gifts.len());
        for mut gf in std::mem::take(&mut self.gifts) {
            if tick >= gf.until {
                continue;
            }
            let taker = (0..sim.champion_count())
                .map(|i| sim.champion_id_at(i))
                .filter(|&id| id != me)
                .filter_map(|id| sim.get_entity(id))
                .filter(|e| e.is_alive() && e.team() == gf.team && dist(e.pos(), gf.pos) <= gpr)
                .map(|e| (e.id(), e.pos()))
                .next();
            if let Some((ally_id, ally_pos)) = taker {
                sim.entity_remove_buff(ally_id, gf.buff.name());
                sim.add_buff(ally_id, &gf.buff);
                let at = InputTargetV1::pos(ally_pos.0, ally_pos.1);
                sim.play_view_effect(FX_FREE, me, &at, 0, 0, 0);
                sim.play_sfx(SFX_PLANT, me, &at);
                if tally(sim, "grove gift taken").is_some() {
                    let who = sim.get_entity(ally_id).and_then(|e| e.name()).unwrap_or_default();
                    wlog(format!(
                        "{} GROVE GIFT #{} TAKEN by #{ally_id} {who} ({}, buff '{}')",
                        head(sim, me),
                        gf.no,
                        gf.kind.label(),
                        gf.buff.name()
                    ));
                }
                continue;
            }
            if tick >= gf.next_vfx {
                sim.play_view_effect(gf.kind.fx(), me, &InputTargetV1::pos(gf.pos.0, gf.pos.1), 0, 0, 0);
                gf.next_vfx = tick + GIFT_VFX_EVERY;
            }
            live_gifts.push(gf);
        }
        self.gifts = live_gifts;
    }

    /// 复活：保留所有已种下的小树林、光球与惩戒充能，仅取消未完成的引导。
    pub fn spawned(&mut self, _sim: &mut StableSim<'_>, _me: usize) {
        self.channel = None;
        self.channel_hit = false;
        self.pending_gift = None;
        self.pending_refund = 0;
        self.had_go = false;
        self.had_next = false;
    }

    /// 阵亡：取消引导，并延长还活着的营地视觉时长，使小树林在艾翁阵亡期间继续留在野怪脚下发光。
    pub fn dead(&mut self, sim: &mut StableSim<'_>, _player: usize) {
        self.channel = None;
        self.channel_hit = false;
        self.pending_refund = 0;
        let now = sim.tick();
        for g in &self.groves {
            if sim.get_entity(g.anchor).is_some_and(|e| e.is_alive()) {
                let hold = if g.stage.is_ready() { 3600 } else { g.ready.saturating_sub(now).max(60) + 120 };
                refresh_timed(sim, g.anchor, g.stage.visual(), hold);
            }
        }
    }

    /// 和平共处（1）：艾翁本人不能对普通野怪造成伤害（收获解救瞬间由 `self.harvesting` 放行；小菊的普攻也不拦）。
    pub fn on_attack(&mut self, sim: &StableSim<'_>, me: usize, entity: usize, target: usize, damage: &mut usize) {
        if self.harvesting || entity != me || *damage == 0 {
            return;
        }
        if sim.get_entity(target).is_some_and(|t| is_jungle_monster(&t)) {
            *damage = 0;
        }
    }

    /// 和平共处（2）：普通野怪不能伤害艾翁（只还原穿透护盾的真实扣血量，绝不借护盾白嫖回血，满血被截断的余量下拍补回）；
    /// 敌方英雄伤害则打断种植引导。
    pub fn on_damaged(&mut self, sim: &mut StableSim<'_>, me: usize, entity: usize, attacker: usize, damage: usize) {
        if entity != me {
            return;
        }
        let Some(att) = sim.get_entity(attacker) else { return };
        if is_jungle_monster(&att) {
            if damage > 0 {
                if let Some(((hp, max), shield)) = sim.get_entity(me).filter(|e| e.is_alive()).map(|e| (e.hp(), e.shield())) {
                    let hp_loss = damage.saturating_sub(shield);
                    if hp_loss > 0 {
                        let raised = hp.saturating_add(hp_loss).min(max);
                        let pre_added = raised.saturating_sub(hp);
                        if pre_added > 0 {
                            sim.entity_set_hp(me, raised);
                        }
                        self.pending_refund = self.pending_refund.saturating_add(hp_loss.saturating_sub(pre_added));
                    }
                }
            }
        } else if att.is_champion() && self.channel.is_some() {
            self.channel_hit = true;
        }
    }

    fn resolve_map(&mut self, sim: &StableSim<'_>) -> Map {
        if let Some(m) = self.map {
            return m;
        }
        let m = map_of_sim(sim);
        if sim.tower_count() > 0 || sim.tick() >= 60 {
            self.map = Some(m);
        }
        m
    }

    /// 清除一片小树林在野怪身上的全部视觉与归属标记。
    fn clear_grove_buffs(sim: &mut StableSim<'_>, g: &Grove, side: usize) {
        let s = side.min(1);
        for &m in &g.members {
            for v in ALL_VISUALS {
                sim.entity_remove_buff(m, v);
            }
            sim.entity_remove_buff(m, M_GROWING[s]);
            sim.entity_remove_buff(m, M_READY[s]);
        }
    }

    /// 同步营地内每只活着的野怪的视觉与归属标记。
    fn sync_grove_buffs(sim: &mut StableSim<'_>, g: &Grove, side: usize) {
        let s = side.min(1);
        let vis = g.stage.visual();
        for &m in &g.members {
            if m == g.anchor {
                for v in ALL_VISUALS {
                    if v != vis {
                        sim.entity_remove_buff(m, v);
                    }
                }
                refresh_timed(sim, m, vis, 12);
            } else {
                for v in ALL_VISUALS {
                    sim.entity_remove_buff(m, v);
                }
            }
            if g.stage.is_ready() {
                sim.entity_remove_buff(m, M_GROWING[s]);
                refresh_timed(sim, m, M_READY[s], 12);
            } else {
                sim.entity_remove_buff(m, M_READY[s]);
                refresh_timed(sim, m, M_GROWING[s], 12);
            }
        }
    }

    /// 解救并收获整窝野怪：走引擎原生 `deal_damage_typed(Fixed)` 结算金币、经验、补刀与野怪刷新。
    #[allow(clippy::too_many_arguments)]
    fn free_camp(&mut self, sim: &mut StableSim<'_>, me: usize, team: usize, level: usize, map: Map, g: Grove, by_smite: bool) {
        let tick = sim.tick();
        let before_buffs: Vec<String> = if level >= GIFT_MIN_LEVEL {
            sim.get_entity(me)
                .map(|e| (0..e.buff_count()).filter_map(|i| e.buff_at(i)).map(|b| b.name().to_string()).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        // 顺带扫一遍营地中心周围的普通野怪（覆盖分裂石甲虫等）
        let cr = cluster_r(map);
        let mut victims = g.members.clone();
        for i in 0..sim.entity_count() {
            if let Some(e) = sim.entity_at(i) {
                if e.is_alive() && is_jungle_monster(&e) && dist(e.pos(), g.pos) <= cr && !victims.contains(&e.id()) {
                    victims.push(e.id());
                }
            }
        }
        Self::clear_grove_buffs(sim, &g, team);

        self.harvesting = true;
        let mut freed_units = 0usize;
        for vid in victims {
            let Some((hp, shield)) = sim.get_entity(vid).filter(|e| e.is_alive()).map(|e| (e.hp().0, e.shield())) else {
                continue;
            };
            if shield > 0 {
                sim.entity_clear_shield(vid);
            }
            let lethal = hp.saturating_add(shield).saturating_add(10_000);
            sim.deal_damage_typed(me, vid, lethal, DamageTypeV1::Fixed, AttackTypeV1::Skill);
            if sim.get_entity(vid).is_some_and(|e| e.is_alive()) {
                let rem = sim.get_entity(vid).map_or(10_000, |e| e.hp().0.saturating_add(10_000));
                sim.deal_damage_typed(me, vid, rem, DamageTypeV1::Fixed, AttackTypeV1::Skill);
            }
            freed_units += 1;
        }
        self.harvesting = false;

        let spot = InputTargetV1::pos(g.pos.0, g.pos.1);
        if by_smite {
            sim.play_view_effect(FX_SMITE, me, &spot, 0, 0, 0);
            sim.play_sfx(SFX_SMITE, me, &spot);
            self.smited_n += 1;
        }
        sim.play_view_effect(FX_FREE, me, &spot, 0, 0, 0);
        sim.play_sfx(SFX_FREE, me, &spot);
        self.freed_n += 1;

        if tally(sim, "grove free").is_some() {
            wlog(format!(
                "{} GROVE #{} FREE ({}) at ({}, {}): {} monster(s) freed (total freed={}, smited={}, lv={})",
                head(sim, me),
                g.no,
                if by_smite { "SMITE" } else { "harvest" },
                g.pos.0,
                g.pos.1,
                freed_units,
                self.freed_n,
                self.smited_n,
                level
            ));
        }

        // 5 级起：下一拍检查地图是否给了红/蓝 Buff，决定森林馈赠光球内容
        if level >= GIFT_MIN_LEVEL {
            self.pending_gift = Some(PendingGift {
                pos: g.pos,
                team,
                fallback: g.buff_kind,
                before: before_buffs,
                check_at: tick + 1,
            });
        }
    }

    fn finish_pending_gift(&mut self, sim: &mut StableSim<'_>, me: usize, tick: usize) {
        let Some(pg) = self.pending_gift.as_ref() else { return };
        if tick < pg.check_at {
            return;
        }
        let pg = self.pending_gift.take().unwrap();
        // 优先复制地图原生给予的野区增益（如召唤师峡谷红 / 蓝 Buff）
        let map_buff: Option<BuffV1> = sim.get_entity(me).and_then(|e| {
            (0..e.buff_count()).filter_map(|i| e.buff_at(i)).find(|b| {
                let n = b.name();
                !n.is_empty()
                    && !n.starts_with("league_ivern_")
                    && !pg.before.iter().any(|old| old == n)
                    && (b.attack != 0
                        || b.attack_mult != 0
                        || b.magic_power != 0
                        || b.magic_power_mult != 0
                        || b.move_speed_mult != 0
                        || b.attack_speed_mult != 0
                        || b.skill_cooldown_mult != 0
                        || b.hp_regen != 0)
            })
        });
        let (kind, buff) = match map_buff {
            Some(b) => {
                let k = buff_camp_kind(b.name()).or(pg.fallback).unwrap_or(GiftKind::Green);
                (k, b)
            }
            None => {
                let Some(k) = pg.fallback else { return };
                (k, fallback_gift_buff(k))
            }
        };
        self.gift_n += 1;
        let no = self.gift_n;
        let spot = InputTargetV1::pos(pg.pos.0, pg.pos.1);
        sim.play_view_effect(kind.fx(), me, &spot, 0, 0, 0);
        if tally(sim, "grove gift").is_some() {
            wlog(format!(
                "{} GROVE GIFT #{no} ({}, buff '{}') spawned at ({}, {}) until t={}",
                head(sim, me),
                kind.label(),
                buff.name(),
                pg.pos.0,
                pg.pos.1,
                tick + GIFT_LIFE
            ));
        }
        self.gifts.push(Gift {
            no,
            team: pg.team,
            pos: pg.pos,
            kind,
            buff,
            until: tick + GIFT_LIFE,
            next_vfx: tick + GIFT_VFX_EVERY,
        });
    }

    pub fn update(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        let tick = sim.tick();
        let map = self.resolve_map(sim);
        self.smite.tick(tick, map);

        let (alive, team, level, mut hp, max_hp, my_pos, my_r, hard_cc, has_anim) = {
            let Some(e) = sim.get_entity(me) else { return };
            let lv = sim.get_player(player).map_or(1, |p| p.level()).max(e.level()).max(1);
            (
                e.is_alive(),
                e.team(),
                lv,
                e.hp().0,
                e.hp().1,
                e.pos(),
                e.radius() as f64,
                has_hard_cc(&e),
                has_skill_anim_cc(&e),
            )
        };
        if alive && self.pending_refund > 0 {
            let refund = std::mem::take(&mut self.pending_refund);
            let restored = hp.saturating_add(refund).min(max_hp);
            if restored > hp {
                sim.entity_set_hp(me, restored);
                hp = restored;
            }
        }

        let side = team.min(1);
        let cr = cluster_r(map);
        let monsters = scan_monsters(sim, side);

        // 1. 完成上一拍解救留下的 5 级森林馈赠检测
        if alive {
            self.finish_pending_gift(sim, me, tick);
        }

        // 2. 维护所有已种下的小树林：清理被敌方偷掉的营地、更新阶段与视觉
        let mut keep = Vec::with_capacity(self.groves.len());
        let mut to_smite: Vec<Grove> = Vec::new();
        let mut to_harvest: Vec<Grove> = Vec::new();
        let hr = harvest_r(map);
        let sr = smite_r(map);

        for mut g in std::mem::take(&mut self.groves) {
            // 保留还活着的成员，并吸收同窝新分裂出来的野怪
            g.members.retain(|id| monsters.iter().any(|m| m.id == *id));
            for m in &monsters {
                if !g.members.contains(&m.id) && !m.growing_mine && !m.ready_mine && dist(m.pos, g.pos) <= cr * 0.75 {
                    g.members.push(m.id);
                }
            }
            if g.members.is_empty() {
                if tally(sim, "grove gone").is_some() {
                    wlog(format!("{} GROVE #{} GONE (camp cleared by someone else)", head(sim, me), g.no));
                }
                continue;
            }
            // 重新选定主怪并跟踪位置（兼容会走动的河蟹）
            if let Some(best) = g
                .members
                .iter()
                .filter_map(|id| monsters.iter().find(|m| m.id == *id))
                .max_by(|a, b| a.max_hp.cmp(&b.max_hp).then(b.id.cmp(&a.id)))
            {
                g.anchor = best.id;
                g.pos = best.pos;
            }
            let prev = g.stage;
            g.stage = stage_of(tick, g.planted, g.ready);
            if g.stage.is_ready() && !prev.is_ready() {
                let spot = InputTargetV1::pos(g.pos.0, g.pos.1);
                sim.play_view_effect(FX_PLANT, me, &spot, 0, 0, 0);
                if tally(sim, "grove ready").is_some() {
                    wlog(format!("{} GROVE #{} READY at ({}, {})", head(sim, me), g.no, g.pos.0, g.pos.1));
                }
            }

            // 惩戒瞬时解救到点
            if alive && !hard_cc && g.smite_at.is_some_and(|at| tick >= at) && dist(my_pos, g.pos) <= sr && self.smite.can_use(tick) {
                self.smite.use_charge(tick, map);
                to_smite.push(g);
                continue;
            }
            // 若惩戒窗口已过（比如艾翁走远了），自动转为普通成长
            if g.smite_at.is_some_and(|at| tick > at + 30) {
                g.smite_at = None;
            }

            // 成熟小树林：艾翁走近即瞬间解救收获（兼容大体型野怪碰撞半径）
            let in_harvest = alive
                && !hard_cc
                && g.stage.is_ready()
                && (dist(my_pos, g.pos) <= hr
                    || g.members
                        .iter()
                        .filter_map(|id| monsters.iter().find(|m| m.id == *id))
                        .any(|m| dist(my_pos, m.pos) <= hr.max(my_r + m.radius + 10_000.0)));
            if in_harvest {
                to_harvest.push(g);
                continue;
            }

            Self::sync_grove_buffs(sim, &g, side);
            keep.push(g);
        }
        self.groves = keep;

        for g in to_smite {
            self.free_camp(sim, me, team, level, map, g, true);
        }
        for g in to_harvest {
            self.free_camp(sim, me, team, level, map, g, false);
        }

        // 3. 维护 5 级森林馈赠光球（队友路过自动拾取）
        let gpr = gift_pick_r(map);
        let mut live_gifts = Vec::with_capacity(self.gifts.len());
        for mut gf in std::mem::take(&mut self.gifts) {
            if tick >= gf.until {
                continue;
            }
            let taker = (0..sim.champion_count())
                .map(|i| sim.champion_id_at(i))
                .filter(|&id| id != me)
                .filter_map(|id| sim.get_entity(id))
                .filter(|e| e.is_alive() && e.team() == gf.team && dist(e.pos(), gf.pos) <= gpr)
                .map(|e| (e.id(), e.pos()))
                .next();
            if let Some((ally_id, ally_pos)) = taker {
                sim.entity_remove_buff(ally_id, gf.buff.name());
                sim.add_buff(ally_id, &gf.buff);
                let at = InputTargetV1::pos(ally_pos.0, ally_pos.1);
                sim.play_view_effect(FX_FREE, me, &at, 0, 0, 0);
                sim.play_sfx(SFX_PLANT, me, &at);
                if tally(sim, "grove gift taken").is_some() {
                    let who = sim.get_entity(ally_id).and_then(|e| e.name()).unwrap_or_default();
                    wlog(format!(
                        "{} GROVE GIFT #{} TAKEN by #{ally_id} {who} ({}, buff '{}')",
                        head(sim, me),
                        gf.no,
                        gf.kind.label(),
                        gf.buff.name()
                    ));
                }
                continue;
            }
            if tick >= gf.next_vfx {
                sim.play_view_effect(gf.kind.fx(), me, &InputTargetV1::pos(gf.pos.0, gf.pos.1), 0, 0, 0);
                gf.next_vfx = tick + GIFT_VFX_EVERY;
            }
            live_gifts.push(gf);
        }
        self.gifts = live_gifts;

        if !alive {
            self.channel = None;
            self.channel_hit = false;
            return;
        }

        // 检查周围敌方英雄距离（决定是否打断 / 允许引导）
        let foe_dist = (0..sim.champion_count())
            .map(|i| sim.champion_id_at(i))
            .filter_map(|id| sim.get_entity(id))
            .filter(|e| e.is_alive() && e.team() != team)
            .map(|e| dist(my_pos, e.pos()))
            .fold(f64::INFINITY, f64::min);

        let pr = plant_r(map);

        // 4. 维护正在进行的种植引导
        if let Some(ch) = self.channel.clone() {
            let alive_target = monsters.iter().find(|m| m.id == ch.anchor);
            let already_marked = self.groves.iter().any(|g| g.members.contains(&ch.anchor));
            let ch_reach = pr.max(my_r + alive_target.map_or(10_000.0, |m| m.radius) + 8_000.0);
            let cancel = alive_target.is_none()
                || already_marked
                || hard_cc
                || self.channel_hit
                || foe_dist <= interrupt_foe_r(map)
                || dist(my_pos, alive_target.map_or(ch.pos, |m| m.pos)) > ch_reach + 14_000.0;
            if cancel {
                self.channel = None;
                self.channel_hit = false;
                sim.entity_remove_buff(me, V_CHANNEL);
                clear_only_our_anim_cc(sim, me);
                if tally(sim, "grove cancel").is_some() {
                    wlog(format!("{} GROVE CHANNEL cancelled (foe_dist={foe_dist:.0}, hard_cc={hard_cc})", head(sim, me)));
                }
            } else if tick >= ch.finish {
                self.channel = None;
                self.channel_hit = false;
                sim.entity_remove_buff(me, V_CHANNEL);
                clear_only_our_anim_cc(sim, me);
                if let Some((anchor, members, pos, buff_kind)) = cluster_camp(&monsters, ch.anchor, cr) {
                    let cost = hp_cost(max_hp, level, map);
                    let new_hp = hp.saturating_sub(cost).max(1);
                    sim.entity_set_hp(me, new_hp);
                    let grow = grow_ticks(level, map);
                    let smite_now = should_smite(&self.smite, tick, pos, team, map, buff_kind);
                    self.grove_n += 1;
                    let g = Grove {
                        no: self.grove_n,
                        anchor,
                        members,
                        pos,
                        planted: tick,
                        ready: tick + grow,
                        stage: Stage::Grow1,
                        buff_kind,
                        smite_at: smite_now.then_some(tick + SMITE_DELAY),
                    };
                    Self::sync_grove_buffs(sim, &g, side);
                    let spot = InputTargetV1::pos(pos.0, pos.1);
                    sim.play_view_effect(FX_PLANT, me, &spot, 0, 0, 0);
                    sim.play_sfx(SFX_PLANT, me, &spot);
                    if tally(sim, "grove plant").is_some() {
                        wlog(format!(
                            "{} GROVE #{} PLANT at ({}, {}): {} monster(s), cost {cost} hp ({hp}->{new_hp}/{max_hp}), matures in {} ticks (lv {level}, map {}){}",
                            head(sim, me),
                            g.no,
                            pos.0,
                            pos.1,
                            g.members.len(),
                            grow,
                            map.key(),
                            if smite_now { " -> SMITE queued" } else { "" }
                        ));
                    }
                    self.groves.push(g);
                }
            } else {
                refresh_timed(sim, me, V_CHANNEL, 4);
                if !has_anim {
                    let rem = (ch.finish - tick).min(24) as u64;
                    let mut cc = CcV1::of_kind(CcKindV1::Animation, rem.max(2));
                    cc.set_name("skill");
                    sim.apply_cc(me, &cc);
                }
            }
        } else if !hard_cc && foe_dist > fight_r(map) && can_afford(hp, max_hp, level, map) {
            // 5. 未引导且安全：走到未标记营地旁即自动蹲下开始种植小树林（兼容大体型野怪碰撞半径）
            let unmarked = monsters
                .iter()
                .filter(|m| !self.groves.iter().any(|g| g.members.contains(&m.id)))
                .filter(|m| dist(my_pos, m.pos) <= pr.max(my_r + m.radius + 8_000.0))
                .min_by(|a, b| dist(my_pos, a.pos).total_cmp(&dist(my_pos, b.pos)));
            if let Some(m) = unmarked {
                if let Some((anchor, _, pos, _)) = cluster_camp(&monsters, m.id, cr) {
                    let dur = channel_ticks(map);
                    self.channel = Some(Channel { anchor, pos, finish: tick + dur });
                    self.channel_hit = false;
                    refresh_timed(sim, me, V_CHANNEL, 4);
                    let mut cc = CcV1::of_kind(CcKindV1::Animation, (dur.min(24)) as u64);
                    cc.set_name("skill");
                    sim.apply_cc(me, &cc);
                    if tally(sim, "grove channel").is_some() {
                        wlog(format!("{} GROVE CHANNEL on camp #{} at ({}, {}) ({dur} ticks)", head(sim, me), anchor, pos.0, pos.1));
                    }
                }
            }
        }

        // 6. 同步寻路坐标给 GroveAi（成熟待收获 / 最快成熟）
        let ready_spots: Vec<(u64, u64)> = self.groves.iter().filter(|g| g.stage.is_ready()).map(|g| g.pos).collect();
        if !ready_spots.is_empty() || self.had_go {
            self.had_go = pickup::sync_tags(sim, me, GO_TAG, &ready_spots) > 0;
        }
        let next_spot: Vec<(u64, u64)> = self
            .groves
            .iter()
            .filter(|g| !g.stage.is_ready())
            .min_by_key(|g| g.ready)
            .map(|g| g.pos)
            .into_iter()
            .collect();
        if !next_spot.is_empty() || self.had_next {
            self.had_next = pickup::sync_tags(sim, me, NEXT_TAG, &next_spot) > 0;
        }
    }
}

// ===================== 森林之友 AI 钩子 =====================

/// 决定艾翁这一拍对野怪 / 小树林的动作：
/// 1. 绝不用普攻或 Q/E 去打普通野怪（改走近种植或切去下一组营地）；
/// 2. 已种下且正在成长的营地不傻站着打，顺路去种下一组未标记营地或去收获已成熟营地；
/// 3. 脱战时自动返回收获成熟发金光的小树林；
/// 4. 遭遇敌方英雄、放 R、打史诗野怪（大小龙 / 先锋）、推塔或回城时完全交还给游戏原生 AI。
#[derive(Clone, Default)]
pub struct GroveAi {
    map: Option<Map>,
    recalling: bool,
    /// 成熟小树林与未标记营地各自独立的追寻防卡状态（避免互相 open() 清掉对方的 gave_up 导致死循环）。
    chase_ready: Chase,
    chase_mark: Chase,
}

impl StablePlayerAi for GroveAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        format!("{ID}:grove")
    }

    fn priority(&self) -> i32 {
        AI_PRIORITY
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name == HERO
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        self.recalling = pickup::still_recalling(self.recalling, base);
        if self.recalling {
            return None;
        }
        let player = ctx.player_id();
        let tick = ctx.tick();

        enum Plan {
            Pass,
            Move((u64, u64)),
            Attack(usize),
            Recall,
        }

        let plan = {
            let sim = ctx.sim()?;
            let map = match self.map {
                Some(m) => m,
                None => {
                    let m = map_of_sim(&sim);
                    if sim.tower_count() > 0 || tick >= 60 {
                        self.map = Some(m);
                    }
                    m
                }
            };
            let pl = sim.get_player(player)?;
            let me = pl.champion()?;
            if !me.is_alive() {
                return None;
            }
            let (mid, team, level) = (me.id(), me.team(), pl.level().max(me.level()).max(1));
            let side = team.min(1);
            let my_pos = me.pos();
            let (hp, max_hp) = me.hp();

            // 收集场上英雄位置（判断是否在交战 / 附近队友是否需要支援）
            let mut foes: Vec<(usize, (u64, u64), bool)> = Vec::new();
            let mut allies: Vec<(u64, u64)> = Vec::new();
            for i in 0..sim.champion_count() {
                let Some(e) = sim.get_entity(sim.champion_id_at(i)) else { continue };
                if !e.is_alive() {
                    continue;
                }
                if e.team() != team {
                    foes.push((e.id(), e.pos(), e.is_targetable()));
                } else if e.id() != mid {
                    allies.push(e.pos());
                }
            }
            let fr = fight_r(map);
            let nearest_foe = foes
                .iter()
                .map(|&(id, p, tgt)| (id, p, tgt, dist(my_pos, p)))
                .min_by(|a, b| a.3.total_cmp(&b.3));
            let in_fight = nearest_foe.is_some_and(|f| f.3 <= fr);

            // 检查原生 AI 这一拍是不是打算攻击 / 放技能打普通野怪
            let base_jungle_target: Option<(usize, (u64, u64), bool, bool)> = base
                .filter(|b| {
                    b.kind == InputKindV1::Attack.code()
                        || b.kind == InputKindV1::Skill.code()
                        || b.kind == InputKindV1::Skill2.code()
                })
                .and_then(|b| sim.get_entity(b.target.target_id))
                .filter(|e| e.is_alive() && is_jungle_monster(e))
                .map(|e| (e.id(), e.pos(), has_buff_on(&e, M_GROWING[side]), has_buff_on(&e, M_READY[side])));

            // 1. 正在和敌方英雄交战：只有当原生 AI 误选了普通野怪时才改打敌方英雄，否则完全交给原生 AI
            if in_fight {
                if base_jungle_target.is_some() {
                    match nearest_foe.filter(|f| f.2) {
                        Some((fid, _, _, _)) => Plan::Attack(fid),
                        None => Plan::Move(my_pos),
                    }
                } else {
                    Plan::Pass
                }
            } else if has_buff_on(&me, V_CHANNEL) {
                // 2. 正在安静引导种小树林：稳稳站住等引导完成
                Plan::Move(my_pos)
            } else {
                // 如果原生 AI 在放 R，或者打英雄 / 塔 / 水晶 / 史诗野怪 / 小兵，一律放行
                let non_jungle_action = base.is_some_and(|b| {
                    b.kind == InputKindV1::Ult.code()
                        || ((b.kind == InputKindV1::Attack.code()
                            || b.kind == InputKindV1::Skill.code()
                            || b.kind == InputKindV1::Skill2.code())
                            && base_jungle_target.is_none())
                });
                if non_jungle_action {
                    Plan::Pass
                } else {
                    let ready_spots = pickup::spots_on(&me, GO_TAG);
                    let next_spots = pickup::spots_on(&me, NEXT_TAG);
                    let affordable = can_afford(hp, max_hp, level, map);

                    // 挑选最近且安全（周围没有敌方英雄）的成熟小树林
                    let open_ready = self.chase_ready.open(&ready_spots);
                    let safe_spot = |p: (u64, u64)| foes.iter().all(|&(_, fp, _)| dist(p, fp) > fr);
                    let best_ready = open_ready
                        .iter()
                        .copied()
                        .filter(|&p| safe_spot(p) && dist(my_pos, p) <= collect_far(map))
                        .min_by(|a, b| dist(my_pos, *a).total_cmp(&dist(my_pos, *b)));

                    // 辅助：找附近未标记且安全的营地中心（独立 chase_mark，绝不覆盖 ready 的 gave_up）
                    let find_unmarked = |chase_mark: &mut Chase, max_d: f64, ally_side_only: bool| -> Option<(u64, u64)> {
                        if !affordable {
                            return None;
                        }
                        let monsters = scan_monsters(&sim, side);
                        let candidates: Vec<(u64, u64)> = monsters
                            .iter()
                            .filter(|m| !m.growing_mine && !m.ready_mine)
                            .filter(|m| !ally_side_only || !is_enemy_side(m.pos, team, map))
                            .filter(|m| safe_spot(m.pos) && dist(my_pos, m.pos) <= max_d)
                            .map(|m| m.pos)
                            .collect();
                        let open = chase_mark.open(&candidates);
                        open.into_iter()
                            .min_by(|a, b| dist(my_pos, *a).total_cmp(&dist(my_pos, *b)))
                    };

                    let ally_fighting = allies.iter().any(|&ap| {
                        dist(my_pos, ap) <= gank_sense_r(map) && foes.iter().any(|&(_, fp, _)| dist(ap, fp) <= fr)
                    });

                    if let Some((_, tpos, is_growing, is_ready)) = base_jungle_target {
                        // 3. 原生 AI 想打一只普通野怪：绝不攻击！按营地状态分流并检查防卡追踪
                        if is_ready {
                            if dist(my_pos, tpos) <= harvest_r(map)
                                || self.chase_ready.keep_going(tpos, dist(my_pos, tpos), tick)
                            {
                                Plan::Move(tpos)
                            } else {
                                Plan::Move(my_pos)
                            }
                        } else if !is_growing {
                            if affordable {
                                if dist(my_pos, tpos) <= plant_r(map)
                                    || self.chase_mark.keep_going(tpos, dist(my_pos, tpos), tick)
                                {
                                    Plan::Move(tpos)
                                } else {
                                    Plan::Move(my_pos)
                                }
                            } else if let Some(r) = best_ready {
                                if self.chase_ready.keep_going(r, dist(my_pos, r), tick) {
                                    Plan::Move(r)
                                } else {
                                    Plan::Recall
                                }
                            } else {
                                Plan::Recall
                            }
                        } else {
                            // 这窝野怪已经种下小树林正在成长：去收获成熟的 → 优先串联己方未标记营地 → 健康时才顺路反野 → 回靠最快成熟的那窝
                            let chain_next = find_unmarked(&mut self.chase_mark, chain_r(map), true).or_else(|| {
                                (hp.saturating_mul(100) >= max_hp.saturating_mul(55))
                                    .then(|| find_unmarked(&mut self.chase_mark, chain_r(map) * 0.65, false))
                                    .flatten()
                            });
                            if let Some(r) = best_ready {
                                if self.chase_ready.keep_going(r, dist(my_pos, r), tick) {
                                    Plan::Move(r)
                                } else {
                                    Plan::Move(my_pos)
                                }
                            } else if let Some(u) = chain_next {
                                if self.chase_mark.keep_going(u, dist(my_pos, u), tick) {
                                    Plan::Move(u)
                                } else {
                                    Plan::Move(my_pos)
                                }
                            } else if let Some(&nxt) = next_spots.first() {
                                if dist(my_pos, nxt) > plant_r(map) {
                                    Plan::Move(nxt)
                                } else {
                                    Plan::Move(my_pos)
                                }
                            } else {
                                Plan::Move(my_pos)
                            }
                        }
                    } else if let Some(r) = best_ready.filter(|&r| !ally_fighting || dist(my_pos, r) <= 85_000.0) {
                        // 4. 脱战状态有成熟发金光的小树林：立刻回去收获！（若附近队友正打架，只顺手收近处营地）
                        if self.chase_ready.keep_going(r, dist(my_pos, r), tick) {
                            Plan::Move(r)
                        } else {
                            Plan::Pass
                        }
                    } else if !next_spots.is_empty() {
                        // 5. 正在刷野循环（已有成长中的小树林）：如果附近队友没在打架，顺路串联标记己方剩余未标记营地
                        if !ally_fighting {
                            if let Some(u) = find_unmarked(&mut self.chase_mark, chain_r(map) * 0.85, true) {
                                if self.chase_mark.keep_going(u, dist(my_pos, u), tick) {
                                    Plan::Move(u)
                                } else {
                                    Plan::Pass
                                }
                            } else {
                                Plan::Pass
                            }
                        } else {
                            Plan::Pass
                        }
                    } else {
                        Plan::Pass
                    }
                }
            }
        };

        match plan {
            Plan::Pass => None,
            Plan::Attack(fid) => {
                let atk = InputV1::action(InputKindV1::Attack, InputTargetV1::target(fid));
                if ctx.is_valid_input(&atk) {
                    Some(atk)
                } else {
                    None
                }
            }
            Plan::Recall => {
                if ctx.is_safe_to_recall() {
                    ctx.recall_input()
                } else {
                    // Never fall through to None (which lets base AI keep basic-attacking a peaceful camp at low HP).
                    let hold = ctx.sim().and_then(|s| s.get_player(player)?.champion().map(|e| e.pos()));
                    hold.and_then(|(x, y)| {
                        let mv = InputV1::move_to(x, y);
                        ctx.is_valid_input(&mv).then_some(mv)
                    })
                }
            }
            Plan::Move((x, y)) => {
                let mv = InputV1::move_to(x, y);
                if ctx.is_valid_input(&mv) {
                    Some(mv)
                } else {
                    None
                }
            }
        }
    }
}

/// 注册艾翁的森林之友 AI 钩子。
pub fn register(module: &mut StableMod) {
    wlog("GROVE: Friend of the Forest ON (peaceful with non-epic jungle camps, HP channel -> growing grove -> harvest / Smite instant free, Lv5+ Forest Gift sharing)");
    module.add_player_input_ai(GroveAi::default());
}

#[cfg(test)]
#[path = "../../league_shaco_backstab/src/summon_mock.rs"]
mod mock;

#[cfg(test)]
mod tests {
    use super::*;
    use mock::{champion, MPlayer, MUnit, World};
    use std::path::PathBuf;

    fn jungle_unit(name: &str, x: f64, y: f64, hp: usize) -> MUnit {
        MUnit {
            name: name.to_string(),
            team: 2,
            kind: EntityKindV1::Jungle,
            x,
            y,
            hp,
            max: hp,
            stat: StatV1 { attack: 30, hp, defence: 10, move_speed: 800, ..Default::default() },
            valid: true,
            targetable: true,
            buffs: vec![],
            ccs: vec![],
            summoner: None,
            until: usize::MAX,
            attack: None,
            next_attack: 0,
            died: None,
            from: 0,
            banished: 0,
            invisible: 0,
            settles: 0,
            level: 1,
        }
    }

    fn init_log() {
        static SET: std::sync::Once = std::sync::Once::new();
        let path: PathBuf = std::env::temp_dir().join(format!("league_ivern_grove_test_{}.log", std::process::id()));
        SET.call_once(|| {
            std::env::set_var("LEAGUE_IVERN_LOG", &path);
            let _ = std::fs::remove_file(&path);
        });
    }

    #[test]
    fn grow_time_and_hp_cost_scale_down_with_level_on_both_maps() {
        // Native: 12s -> 2s, cost 15% -> 6%
        assert_eq!(grow_ticks(1, Map::Native), 720);
        assert_eq!(grow_ticks(6, Map::Native), 420);
        assert_eq!(grow_ticks(12, Map::Native), 120);
        assert_eq!(hp_cost(1000, 1, Map::Native), 150);
        assert_eq!(hp_cost(1000, 12, Map::Native), 60);
        // Rift: 30s -> 1.5s, cost 15% -> 6%
        assert_eq!(grow_ticks(1, Map::Rift), 1800);
        assert_eq!(grow_ticks(18, Map::Rift), 90);
        assert!(grow_ticks(9, Map::Rift) < grow_ticks(1, Map::Rift));
        assert_eq!(hp_cost(1000, 1, Map::Rift), 150);
        assert_eq!(hp_cost(1000, 18, Map::Rift), 60);
        // Buff names stay inside BUFF_NAME_CAP
        for name in ALL_VISUALS
            .iter()
            .chain(&[V_CHANNEL, M_GROWING[0], M_GROWING[1], M_READY[0], M_READY[1], GIFT_RED_BUFF, GIFT_BLUE_BUFF])
        {
            assert!(name.len() <= BUFF_NAME_CAP, "{name}");
        }
        assert!(pickup::spot_tag(GO_TAG, (1_937_454, 1_937_454)).len() <= BUFF_NAME_CAP);
        assert!(pickup::spot_tag(NEXT_TAG, (1_937_454, 1_937_454)).len() <= BUFF_NAME_CAP);
    }

    #[test]
    fn clusters_multi_monster_camp_and_distinguishes_sides() {
        let ms = vec![
            MonsterInfo { id: 10, pos: (350_000, 800_000), radius: 10_000.0, max_hp: 300, name: "bee_jungle".into(), growing_mine: false, ready_mine: false },
            MonsterInfo { id: 11, pos: (362_000, 805_000), radius: 10_000.0, max_hp: 400, name: "bee_jungle".into(), growing_mine: false, ready_mine: false },
            MonsterInfo { id: 12, pos: (340_000, 795_000), radius: 10_000.0, max_hp: 300, name: "bee_jungle".into(), growing_mine: false, ready_mine: false },
            MonsterInfo { id: 20, pos: (500_000, 750_000), radius: 10_000.0, max_hp: 700, name: "rhino_jungle".into(), growing_mine: false, ready_mine: false },
        ];
        let (anchor, members, _, kind) = cluster_camp(&ms, 10, cluster_r(Map::Native)).unwrap();
        assert_eq!(anchor, 11, "largest hp in the bee camp");
        assert_eq!(members.len(), 3);
        assert_eq!(kind, None);

        let (_, _, _, rkind) = cluster_camp(&ms, 20, cluster_r(Map::Native)).unwrap();
        assert_eq!(rkind, Some(GiftKind::Red));

        assert!(!is_enemy_side((350_000, 800_000), 0, Map::Native), "Blue side camp for Blue team");
        assert!(is_enemy_side((800_000, 350_000), 0, Map::Native), "Red side camp for Blue team");
        assert!(!is_enemy_side((800_000, 350_000), 1, Map::Native), "Red side camp for Red team");
        assert!(is_enemy_side((350_000, 800_000), 1, Map::Native), "Blue side camp for Red team");
        assert!(is_epic_name("rift_grub_1"));
        assert!(is_epic_name("serpen_jungle"));
        assert!(!is_epic_name("rhino_jungle"));
    }

    #[test]
    fn full_grove_cycle_channel_grow_harvest_and_peaceful_rules() {
        init_log();
        let mut w = World::default();
        w.levels_on = true;
        // Blue Ivern #0 at bee camp (350k, 800k) - small camp (won't auto-Smite with 1 charge)
        let mut iv = champion(HERO, 0, 350_000.0, 800_000.0);
        (iv.hp, iv.max, iv.level) = (1000, 1000, 1);
        let bee1 = jungle_unit("bee_jungle", 352_000.0, 800_000.0, 300);
        let bee2 = jungle_unit("bee_jungle", 360_000.0, 804_000.0, 300);
        let bee3 = jungle_unit("bee_jungle", 344_000.0, 796_000.0, 300);
        w.units = vec![iv, bee1, bee2, bee3];
        w.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }];

        let mut g = GrovePassive::default();
        g.map = Some(Map::Native);
        w.sim(|sim| g.spawned(sim, 0));

        // Peaceful rule: Ivern deals 0 damage to jungle monsters, and jungle monsters cannot hurt him
        let mut dmg = 85usize;
        w.sim(|sim| g.on_attack(sim, 0, 0, 1, &mut dmg));
        assert_eq!(dmg, 0, "Ivern cannot damage non-epic jungle monsters");
        w.units[0].hp = 960;
        w.sim(|sim| g.on_damaged(sim, 0, 0, 1, 40));
        assert_eq!(w.units[0].hp, 1000, "jungle monster damage is negated");

        // Tick 0: starts channeling immediately
        w.sim(|sim| g.update(sim, 0, 0));
        w.step();
        assert!(w.has(0, V_CHANNEL), "channel aura on Ivern");

        // Complete the 60-tick channel
        for _ in 0..channel_ticks(Map::Native) {
            w.sim(|sim| g.update(sim, 0, 0));
            w.step();
        }
        assert!(!w.has(0, V_CHANNEL), "channel finished");
        assert_eq!(w.units[0].hp, 1000 - hp_cost(1000, 1, Map::Native), "HP cost paid");
        assert!(w.has(1, V_GROW_1), "grove stage 1 visual on anchor");
        assert!(w.has(1, M_GROWING[0]) && w.has(2, M_GROWING[0]) && w.has(3, M_GROWING[0]), "all 3 bees marked");
        assert_eq!(w.viewed(FX_PLANT), 1);

        // Walk away while it matures (to 200k, 800k)
        w.units[0].x = 200_000.0;
        for _ in 0..(grow_ticks(1, Map::Native) / 2) {
            w.sim(|sim| g.update(sim, 0, 0));
            w.step();
        }
        assert!(w.has(1, V_GROW_2), "progressed to stage 2 while Ivern was away");
        assert!(w.units[1].hp > 0 && w.units[2].hp > 0 && w.units[3].hp > 0, "bees still alive while growing");

        // Finish growing while away -> stage Ready + GO_TAG on Ivern
        for _ in 0..(grow_ticks(1, Map::Native) / 2 + 10) {
            w.sim(|sim| g.update(sim, 0, 0));
            w.step();
        }
        assert!(w.has(1, V_READY), "grove matured to golden Ready visual");
        assert!(w.has(1, M_READY[0]), "camp marked Ready for AI");
        assert!(w.units[0].buffs.iter().any(|(b, _)| b.name().starts_with(GO_TAG)), "GO_TAG synced on Ivern");

        // Step back into harvest range -> all 3 bees freed at once!
        w.units[0].x = 345_000.0;
        w.sim(|sim| g.update(sim, 0, 0));
        w.step();
        assert_eq!((w.units[1].hp, w.units[2].hp, w.units[3].hp), (0, 0, 0), "all 3 bees freed simultaneously");
        assert_eq!(w.viewed(FX_FREE), 1);
    }

    #[test]
    fn smite_instantly_frees_buff_camp_and_lv5_leaves_forest_gift_for_ally() {
        init_log();
        let mut w = World::default();
        w.levels_on = true;
        let mut iv = champion(HERO, 0, 496_000.0, 752_000.0);
        (iv.hp, iv.max, iv.level) = (1500, 1500, 5);
        let ally = champion("league_jinx", 0, 400_000.0, 752_000.0);
        let rhino = jungle_unit("rhino_jungle", 498_000.0, 752_000.0, 900);
        w.units = vec![iv, ally, rhino];
        w.players = vec![
            MPlayer { team: 0, champion: 0, ..Default::default() },
            MPlayer { team: 0, champion: 1, ..Default::default() },
        ];

        let mut g = GrovePassive::default();
        g.map = Some(Map::Native);
        w.sim(|sim| g.spawned(sim, 0));

        // Channel + SMITE_DELAY ticks -> Smite fires automatically on Rhino (major buff camp)
        for _ in 0..(channel_ticks(Map::Native) + SMITE_DELAY + 5) {
            w.sim(|sim| g.update(sim, 0, 0));
            w.step();
        }
        assert_eq!(w.units[2].hp, 0, "Rhino instantly freed by Smite");
        assert_eq!(w.viewed(FX_SMITE), 1);
        assert_eq!(w.viewed(FX_FREE), 1);
        assert_eq!(g.smite.charges, 0, "Smite charge consumed");

        // Next tick spawns Lv5 Forest Gift orb; ally walks over and claims Red Forest Gift
        w.sim(|sim| g.update(sim, 0, 0));
        w.step();
        assert_eq!(w.viewed(FX_GIFT_RED), 1, "Red Forest Gift orb appeared");
        w.units[1].x = 495_000.0;
        w.sim(|sim| g.update(sim, 0, 0));
        w.step();
        assert!(w.has(1, GIFT_RED_BUFF), "ally Jinx received the shared Forest Gift buff");
    }

    #[test]
    fn enemy_champion_damage_cancels_channel_without_spending_hp() {
        init_log();
        let mut w = World::default();
        w.levels_on = true;
        let mut iv = champion(HERO, 0, 350_000.0, 800_000.0);
        (iv.hp, iv.max, iv.level) = (1000, 1000, 1);
        let bee = jungle_unit("bee_jungle", 355_000.0, 800_000.0, 300);
        let foe = champion("league_leesin", 1, 450_000.0, 800_000.0); // outside fight_r initially
        w.units = vec![iv, bee, foe];
        w.players = vec![
            MPlayer { team: 0, champion: 0, ..Default::default() },
            MPlayer { team: 1, champion: 2, ..Default::default() },
        ];

        let mut g = GrovePassive::default();
        g.map = Some(Map::Native);
        w.sim(|sim| g.spawned(sim, 0));

        for _ in 0..10 {
            w.sim(|sim| g.update(sim, 0, 0));
            w.step();
        }
        assert!(w.has(0, V_CHANNEL));

        // Enemy Lee Sin hits Ivern with Q mid-channel -> channel cancelled, no grove planted, no grove HP spent
        w.sim(|sim| g.on_damaged(sim, 0, 0, 2, 80));
        w.sim(|sim| g.update(sim, 0, 0));
        w.step();
        assert!(!w.has(0, V_CHANNEL), "channel cancelled by enemy champion damage");
        assert!(!w.has(1, M_GROWING[0]), "no grove planted");
        assert_eq!(w.units[0].hp, 1000, "no grove HP cost paid");
    }

    #[test]
    fn planted_grove_survives_ivern_death_and_matures() {
        init_log();
        let mut w = World::default();
        w.levels_on = true;
        let mut iv = champion(HERO, 0, 350_000.0, 800_000.0);
        (iv.hp, iv.max, iv.level) = (1000, 1000, 6);
        let bee = jungle_unit("bee_jungle", 355_000.0, 800_000.0, 300);
        w.units = vec![iv, bee];
        w.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }];

        let mut g = GrovePassive::default();
        g.map = Some(Map::Native);
        w.sim(|sim| g.spawned(sim, 0));
        for _ in 0..=channel_ticks(Map::Native) {
            w.sim(|sim| g.update(sim, 0, 0));
            w.step();
        }
        assert!(w.has(1, V_GROW_1));

        // Ivern dies while grove is growing -> visual stays extended on monster; after respawn & grow time, grove is Ready!
        w.units[0].hp = 0;
        w.units[0].died = Some(w.tick);
        w.sim(|sim| g.dead(sim, 0));
        assert!(w.has(1, V_GROW_1), "grove visual persists while Ivern is dead");

        // Advance past grow time while dead, then respawn away from camp
        for _ in 0..grow_ticks(6, Map::Native) {
            w.step();
        }
        w.units[0].hp = 1000;
        w.units[0].died = None;
        w.units[0].x = 200_000.0;
        w.sim(|sim| g.spawned(sim, 0));
        w.sim(|sim| g.update(sim, 0, 0));
        assert!(w.has(1, V_READY), "grove finished maturing across Ivern's death");
        assert!(w.has(1, M_READY[0]));
    }

    #[test]
    fn peaceful_refund_defers_full_hp_overflow_and_separate_chases_keep_gave_up() {
        init_log();
        let mut w = World::default();
        w.levels_on = true;
        let mut iv = champion(HERO, 0, 200_000.0, 800_000.0);
        (iv.hp, iv.max, iv.level) = (1000, 1000, 1);
        let bee = jungle_unit("bee_jungle", 355_000.0, 800_000.0, 300);
        w.units = vec![iv, bee];
        w.players = vec![MPlayer { team: 0, champion: 0, ..Default::default() }];

        let mut g = GrovePassive::default();
        g.map = Some(Map::Native);
        w.sim(|sim| g.spawned(sim, 0));

        // Hit while full HP (pre-deduction callback): cannot pre-add above max_hp, so pending_refund records the loss
        w.sim(|sim| g.on_damaged(sim, 0, 0, 1, 80));
        assert_eq!(g.pending_refund, 80, "full-HP hit queues pending_refund for next tick");
        // Host deducts the 80 damage after on_damaged
        w.units[0].hp = 920;
        w.sim(|sim| g.update(sim, 0, 0));
        assert_eq!(w.units[0].hp, 1000, "next tick update restores deferred jungle damage");
        assert_eq!(g.pending_refund, 0);

        // Separate Chase states: opening chase_ready does not wipe chase_mark's gave_up
        let mut ai = GroveAi::default();
        let blocked = (355_000u64, 800_000u64);
        assert!(ai.chase_mark.keep_going(blocked, 100_000.0, 0));
        // Still stuck at same distance long after timeout -> gives up on `blocked`
        assert!(!ai.chase_mark.keep_going(blocked, 100_000.0, 600));
        let _ = ai.chase_ready.open(&[(500_000, 500_000)]);
        assert!(
            ai.chase_mark.open(&[blocked]).is_empty(),
            "chase_ready.open must not clear chase_mark's gave_up camp"
        );
    }
}
