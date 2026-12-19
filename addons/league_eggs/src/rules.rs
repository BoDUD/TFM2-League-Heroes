//! 彩蛋的规则（纯函数，单元测试用）：谁和谁对上、任务什么时候开始、谁赢、每次击杀 / 助攻给什么。
//!
//! 模拟里的东西（玩家、分路、击杀记录）由 `lib.rs` 换成这里的 [`Seat`]、[`Takedown`]，规则只看这些。

/// TFM2 的最高等级（league_aurelionsol 的 flight.rs、league_milio 的 rules.rs 也按 12 级换算）。
pub const MAX_LEVEL: usize = 12;
/// 英雄联盟的宿命任务在 18 级里的 16 级开始：按 1–12 级线性换算 1 + 15 × 11 / 17 = 10.7，取 11 级
/// （卡兹克的第三次进化也在 11 级：league_khazix 的 lv_r）。
pub const HUNT_LEVEL: usize = 11;
/// S14+ / 双城宿命对决在 18 级里的 11–13 级开始：按 1–12 级换算取 9 级（双方都到 9 级后触发）。
pub const NEMESIS_LEVEL: usize = 9;
/// 弗雷尔卓德之战：全场击杀 + 助攻到这么多时开始。
pub const QUEEN_KA: usize = 20;
/// 警察抓小偷：每次击杀或助攻对面的金币。
pub const COP_GOLD: i64 = 1;
/// 同队拍档联合击杀（一人击杀、另一人助攻）：各得的金币。
pub const PARTNER_GOLD: i64 = 1;
/// 宿敌互杀赏金（格雷福斯 vs 崔斯特、亚索 vs 永恩、盖伦 vs 德莱厄斯）：击杀对方的金币。
pub const RIVAL_GOLD: i64 = 2;
/// 时光老头与装甲熊：击杀对方的金币。
pub const BEAR_GOLD: i64 = 11;
/// 植物大战僵尸（婕拉 vs 赛恩）：击杀对方的金币。
pub const ZOMBIE_GOLD: i64 = 2;
/// 艺术之争（烬 vs 彗）：胜者额外获得的一次性金币（44）。
pub const ART_GOLD: i64 = 44;
/// 钓鱼执法：锤石每吸收一次赛娜的灵魂加的护甲、法强；赛娜 / 卢锡安每解放一次灵魂加的暴击（%）、射程。最多叠 `SOUL_CAP` 次。
pub const SOUL_DEF: i32 = 10;
pub const SOUL_AP: i32 = 15;
pub const SENNA_CRIT: i32 = 10;
pub const SENNA_RANGE: usize = 2_000;
pub const LUCIAN_CRIT: i32 = 5;
pub const LUCIAN_RANGE: usize = 1_000;
pub const SOUL_CAP: usize = 3;
/// 婕拉和茂凯同队、离得这么近时各加的移速（%：buff 只有百分比移速，没有固定值）。
pub const PLANTS_R: u64 = 60_000;
pub const PLANTS_MS: i32 = 1;
/// 皮城最佳拍档（凯特琳 + 蔚）同行移速加成（%）；为爱加速（兰博靠近崔丝塔娜）移速加成（%）。
pub const PARTNERS_R: u64 = 60_000;
pub const PILTOVER_MS: i32 = 1;
pub const RUMBLE_LOVE_MS: i32 = 2;
/// 熟女的魅力：每隔多久、多近、给多少（经验写不进去，给同样数目的金币，见 README）。
pub const CHARM_EVERY: usize = 300;
pub const CHARM_R: u64 = 60_000;
pub const CHARM_GOLD: i64 = 5;
/// 忍者的孤独：同队每多一个忍者，每个忍者少的最大生命。
pub const NINJA_HP: i32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Hero {
    Rengar,
    Khazix,
    Ashe,
    Sejuani,
    Lissandra,
    Jinx,
    Caitlyn,
    Vi,
    Thresh,
    Senna,
    Lucian,
    Zilean,
    Volibear,
    Zyra,
    Sion,
    Maokai,
    Shen,
    Kennen,
    Akali,
    Zed,
    Nidalee,
    // 6 太阳镜防晒、9 鲨鱼吃小矮子（数据那一半在主包的莱昂娜、菲兹里）
    Leona,
    Fizz,
    Vayne,
    Locke,
    Heimerdinger,
    Ziggs,
    Twitch,
    LeeSin,
    Annie,
    Corki,
    Gnar,
    Kled,
    Lulu,
    Poppy,
    Rumble,
    Tristana,
    Veigar,
    Vex,
    Yuumi,
    // 0.2.0：玩法在别处、本包只放提示的——10 卡西奥佩娅（主包和 league_cassiopeia）、霞洛联动（主包的霞和洛）
    Cassiopeia,
    Xayah,
    Rakan,
    // 0.3.0：8 组 S14+/双城宿命对决与 7 组经典隐藏被动/阵营联动
    Nasus,
    Renekton,
    Jax,
    Belveth,
    Jhin,
    Hwei,
    Jayce,
    Viktor,
    Ornn,
    Kayle,
    Morgana,
    Aatrox,
    Pantheon,
    Graves,
    TwistedFate,
    Yasuo,
    Yone,
    Garen,
    Darius,
    Draven,
}

pub const HEROES: [Hero; 63] = [
    Hero::Rengar,
    Hero::Khazix,
    Hero::Ashe,
    Hero::Sejuani,
    Hero::Lissandra,
    Hero::Jinx,
    Hero::Caitlyn,
    Hero::Vi,
    Hero::Thresh,
    Hero::Senna,
    Hero::Lucian,
    Hero::Zilean,
    Hero::Volibear,
    Hero::Zyra,
    Hero::Sion,
    Hero::Maokai,
    Hero::Shen,
    Hero::Kennen,
    Hero::Akali,
    Hero::Zed,
    Hero::Nidalee,
    Hero::Leona,
    Hero::Fizz,
    Hero::Vayne,
    Hero::Locke,
    Hero::Heimerdinger,
    Hero::Ziggs,
    Hero::Twitch,
    Hero::LeeSin,
    Hero::Annie,
    Hero::Corki,
    Hero::Gnar,
    Hero::Kled,
    Hero::Lulu,
    Hero::Poppy,
    Hero::Rumble,
    Hero::Tristana,
    Hero::Veigar,
    Hero::Vex,
    Hero::Yuumi,
    Hero::Cassiopeia,
    Hero::Xayah,
    Hero::Rakan,
    Hero::Nasus,
    Hero::Renekton,
    Hero::Jax,
    Hero::Belveth,
    Hero::Jhin,
    Hero::Hwei,
    Hero::Jayce,
    Hero::Viktor,
    Hero::Ornn,
    Hero::Kayle,
    Hero::Morgana,
    Hero::Aatrox,
    Hero::Pantheon,
    Hero::Graves,
    Hero::TwistedFate,
    Hero::Yasuo,
    Hero::Yone,
    Hero::Garen,
    Hero::Darius,
    Hero::Draven,
];

pub const QUEENS: [Hero; 3] = [Hero::Ashe, Hero::Sejuani, Hero::Lissandra];
pub const COPS: [Hero; 2] = [Hero::Caitlyn, Hero::Vi];
pub const NINJAS: [Hero; 4] = [Hero::Shen, Hero::Kennen, Hero::Akali, Hero::Zed];
/// 6 太阳镜防晒：我们的英雄里画上戴墨镜或护目镜遮住眼睛的（agent B 按 league/champions 的待机头像 x4 挑的：薇恩的红墨镜、洛克的
/// 粉墨镜、黑默丁格的蓝镜片护目镜、吉格斯的绿镜片护目镜、图奇的黄铜目镜，英雄联盟的原皮也戴着），加上李青的蒙眼布（用户自己举的
/// 例子）。不算：推到额头或帽子上的护目镜（伊泽瑞尔、崔丝塔娜、提莫、蔚、兰博、泽丽），透明眼镜（芙蕾雅），面具和面罩（烬、
/// 维克托、劫、慎），看不出戴眼镜的（库奇、辛吉德、卢锡安、格雷福斯）。
pub const SUNGLASSES: [Hero; 6] = [Hero::Vayne, Hero::Locke, Hero::Heimerdinger, Hero::Ziggs, Hero::Twitch, Hero::LeeSin];
/// 9 鲨鱼吃小矮子：鲨鱼吞得下的小约德尔人（用户的单子：安妮在英雄联盟的背景里是人类，但用户把她算作小个子）。提莫、黑默丁格
/// 留着尸体（用户：太重 / 头太大）。阿木木不是约德尔人。
pub const SWALLOWED: [Hero; 13] = [
    Hero::Annie,
    Hero::Corki,
    Hero::Gnar,
    Hero::Kennen,
    Hero::Kled,
    Hero::Lulu,
    Hero::Poppy,
    Hero::Rumble,
    Hero::Tristana,
    Hero::Veigar,
    Hero::Vex,
    Hero::Yuumi,
    Hero::Ziggs,
];

impl Hero {
    /// The champion id in the main pack (`entity.name()`).
    pub fn id(self) -> &'static str {
        match self {
            Hero::Rengar => "league_rengar",
            Hero::Khazix => "league_khazix",
            Hero::Ashe => "league_ashe",
            Hero::Sejuani => "league_sejuani",
            Hero::Lissandra => "league_lissandra",
            Hero::Jinx => "league_jinx",
            Hero::Caitlyn => "league_caitlyn",
            Hero::Vi => "league_vi",
            Hero::Thresh => "league_thresh",
            Hero::Senna => "league_senna",
            Hero::Lucian => "league_lucian",
            Hero::Zilean => "league_zilean",
            Hero::Volibear => "league_volibear",
            Hero::Zyra => "league_zyra",
            Hero::Sion => "league_sion",
            Hero::Maokai => "league_maokai",
            Hero::Shen => "league_shen",
            Hero::Kennen => "league_kennen",
            Hero::Akali => "league_akali",
            Hero::Zed => "league_zed",
            Hero::Nidalee => "league_nidalee",
            Hero::Leona => "league_leona",
            Hero::Fizz => "league_fizz",
            Hero::Vayne => "league_vayne",
            Hero::Locke => "league_locke",
            Hero::Heimerdinger => "league_heimerdinger",
            Hero::Ziggs => "league_ziggs",
            Hero::Twitch => "league_twitch",
            Hero::LeeSin => "league_leesin",
            Hero::Annie => "league_annie",
            Hero::Corki => "league_corki",
            Hero::Gnar => "league_gnar",
            Hero::Kled => "league_kled",
            Hero::Lulu => "league_lulu",
            Hero::Poppy => "league_poppy",
            Hero::Rumble => "league_rumble",
            Hero::Tristana => "league_tristana",
            Hero::Veigar => "league_veigar",
            Hero::Vex => "league_vex",
            Hero::Yuumi => "league_yuumi",
            Hero::Cassiopeia => "league_cassiopeia",
            Hero::Xayah => "league_xayah",
            Hero::Rakan => "league_rakan",
            Hero::Nasus => "league_nasus",
            Hero::Renekton => "league_renekton",
            Hero::Jax => "league_jax",
            Hero::Belveth => "league_belveth",
            Hero::Jhin => "league_jhin",
            Hero::Hwei => "league_hwei",
            Hero::Jayce => "league_jayce",
            Hero::Viktor => "league_viktor",
            Hero::Ornn => "league_ornn",
            Hero::Kayle => "league_kayle",
            Hero::Morgana => "league_morgana",
            Hero::Aatrox => "league_aatrox",
            Hero::Pantheon => "league_pantheon",
            Hero::Graves => "league_graves",
            Hero::TwistedFate => "league_twistedfate",
            Hero::Yasuo => "league_yasuo",
            Hero::Yone => "league_yone",
            Hero::Garen => "league_garen",
            Hero::Darius => "league_darius",
            Hero::Draven => "league_draven",
        }
    }

    pub fn of(id: &str) -> Option<Hero> {
        HEROES.iter().copied().find(|h| h.id() == id)
    }
}

/// 一名选手：玩家编号、队伍、英雄（只记彩蛋里的英雄）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    pub player: usize,
    pub team: usize,
    pub hero: Hero,
}

/// 击杀记录的一条，换成玩家编号：谁死了、谁杀的、谁助攻。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Takedown {
    pub tick: usize,
    pub victim: usize,
    pub killer: Option<usize>,
    pub assists: Vec<usize>,
}

impl Takedown {
    /// 这个玩家击杀或助攻了这一次。
    pub fn by(&self, player: usize) -> bool {
        self.killer == Some(player) || self.assists.contains(&player)
    }
}

pub fn seats(cast: &[Seat], hero: Hero) -> Vec<Seat> {
    cast.iter().copied().filter(|s| s.hero == hero).collect()
}

fn hero_of(cast: &[Seat], player: usize) -> Option<Seat> {
    cast.iter().copied().find(|s| s.player == player)
}

// ===================== 一、宿命对决 =====================

/// 1 狩猎开始：雷恩加尔和卡兹克在对面两队 -> (雷恩加尔, 卡兹克) 的玩家编号。
pub fn hunt_pair(cast: &[Seat]) -> Option<(usize, usize)> {
    let r = seats(cast, Hero::Rengar);
    let k = seats(cast, Hero::Khazix);
    r.iter().find_map(|a| k.iter().find(|b| b.team != a.team).map(|b| (a.player, b.player)))
}

/// 两个都到了任务的等级。
pub fn hunt_on(levels: (usize, usize)) -> bool {
    levels.0 >= HUNT_LEVEL && levels.1 >= HUNT_LEVEL
}

/// 任务开始后的一次击杀：谁击杀或助攻了另一个 -> 赢家。
pub fn hunt_winner(td: &Takedown, pair: (usize, usize)) -> Option<usize> {
    let (r, k) = pair;
    if td.victim == k && td.by(r) {
        Some(r)
    } else if td.victim == r && td.by(k) {
        Some(k)
    } else {
        None
    }
}

/// 2 弗雷尔卓德之战：有一名对面的女王的那些女王（艾希、瑟庄妮、丽桑卓里至少两个分在两队；否则空的）。
pub fn queens(cast: &[Seat]) -> Vec<Seat> {
    let q: Vec<Seat> = cast.iter().copied().filter(|s| QUEENS.contains(&s.hero)).collect();
    q.iter().copied().filter(|a| q.iter().any(|b| b.team != a.team)).collect()
}

pub fn queens_on(total_ka: usize) -> bool {
    total_ka >= QUEEN_KA
}

/// 任务开始后的一次击杀：死的是女王，击杀者是对面的女王就是她，否则助攻里第一个对面的女王。
pub fn queen_winner(td: &Takedown, queens: &[Seat]) -> Option<usize> {
    let victim = queens.iter().find(|q| q.player == td.victim)?;
    let rival = |p: usize| queens.iter().any(|q| q.player == p && q.team != victim.team);
    td.killer.filter(|&p| rival(p)).or_else(|| td.assists.iter().copied().find(|&p| rival(p)))
}

/// 3 警察抓小偷：金克丝和对面的凯特琳 / 蔚。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chase {
    /// 有对面警察的金克丝。
    pub robbers: Vec<Seat>,
    /// 有对面金克丝的凯特琳、蔚。
    pub cops: Vec<Seat>,
}

pub fn chase(cast: &[Seat]) -> Option<Chase> {
    let jinx = seats(cast, Hero::Jinx);
    let cops: Vec<Seat> = cast.iter().copied().filter(|s| COPS.contains(&s.hero)).collect();
    let c = Chase {
        robbers: jinx.iter().copied().filter(|j| cops.iter().any(|c| c.team != j.team)).collect(),
        cops: cops.iter().copied().filter(|c| jinx.iter().any(|j| j.team != c.team)).collect(),
    };
    (!c.robbers.is_empty()).then_some(c)
}

/// 一次击杀里记上一笔的人（每人 +1、+`COP_GOLD` 金币）：死的是金克丝，参与的对面警察各一笔（抓捕的罪犯）；死的是警察，
/// 参与的对面金克丝一笔（甩掉的条子）。
pub fn arrests(td: &Takedown, c: &Chase) -> Vec<usize> {
    if let Some(r) = c.robbers.iter().find(|r| r.player == td.victim) {
        return c.cops.iter().filter(|k| k.team != r.team && td.by(k.player)).map(|k| k.player).collect();
    }
    if let Some(k) = c.cops.iter().find(|k| k.player == td.victim) {
        return c.robbers.iter().filter(|r| r.team != k.team && td.by(r.player)).map(|r| r.player).collect();
    }
    Vec::new()
}

/// 4 钓鱼执法：锤石和对面的赛娜 / 卢锡安。
pub fn fishing(cast: &[Seat]) -> Option<(Vec<Seat>, Vec<Seat>)> {
    let thresh = seats(cast, Hero::Thresh);
    let others: Vec<Seat> = cast.iter().copied().filter(|s| matches!(s.hero, Hero::Senna | Hero::Lucian)).collect();
    let t: Vec<Seat> = thresh.iter().copied().filter(|a| others.iter().any(|b| b.team != a.team)).collect();
    let o: Vec<Seat> = others.iter().copied().filter(|b| thresh.iter().any(|a| a.team != b.team)).collect();
    (!t.is_empty()).then_some((t, o))
}

/// 灵魂的去向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Soul {
    /// 锤石杀了赛娜：吸收她的灵魂。
    Taken,
    /// 赛娜杀了锤石：解放灵魂。
    FreedBySenna,
    /// 卢锡安杀了锤石：解放灵魂（少一些）。
    FreedByLucian,
}

/// 一次击杀（只算击杀者）：(得到的人, 怎么得的)。
pub fn soul_event(td: &Takedown, cast: &[Seat]) -> Option<(usize, Soul)> {
    let killer = hero_of(cast, td.killer?)?;
    let victim = hero_of(cast, td.victim)?;
    if killer.team == victim.team {
        return None;
    }
    match (killer.hero, victim.hero) {
        (Hero::Thresh, Hero::Senna) => Some((killer.player, Soul::Taken)),
        (Hero::Senna, Hero::Thresh) => Some((killer.player, Soul::FreedBySenna)),
        (Hero::Lucian, Hero::Thresh) => Some((killer.player, Soul::FreedByLucian)),
        _ => None,
    }
}

/// 叠了 `stacks` 层的属性：锤石 (护甲, 法强)，赛娜 / 卢锡安 (暴击 %, 射程)。
pub fn soul_stats(kind: Soul, stacks: usize) -> (i32, i32, i32, usize) {
    let n = stacks.min(SOUL_CAP);
    match kind {
        Soul::Taken => (SOUL_DEF * n as i32, SOUL_AP * n as i32, 0, 0),
        Soul::FreedBySenna => (0, 0, SENNA_CRIT * n as i32, SENNA_RANGE * n),
        Soul::FreedByLucian => (0, 0, LUCIAN_CRIT * n as i32, LUCIAN_RANGE * n),
    }
}

/// 5 时光老头与装甲熊、7 植物大战僵尸（婕拉 vs 赛恩）：`a`、`b` 在对面两队时，一个击杀另一个 -> (击杀者, 金币)。只算击杀。
pub fn bounty(td: &Takedown, cast: &[Seat], a: Hero, b: Hero, gold: i64) -> Option<(usize, i64)> {
    let killer = hero_of(cast, td.killer?)?;
    let victim = hero_of(cast, td.victim)?;
    let pair = (killer.hero == a && victim.hero == b) || (killer.hero == b && victim.hero == a);
    (pair && killer.team != victim.team).then_some((killer.player, gold))
}

/// 两个英雄在对面两队（基兰 / 沃利贝尔、婕拉 / 赛恩、宿敌互杀等）：(a 的玩家, b 的玩家)。
pub fn rivals(cast: &[Seat], a: Hero, b: Hero) -> Option<(usize, usize)> {
    let x = seats(cast, a);
    let y = seats(cast, b);
    x.iter().find_map(|p| y.iter().find(|q| q.team != p.team).map(|q| (p.player, q.player)))
}

/// 两个英雄在同队：(a 的玩家, b 的玩家)。
pub fn allies(cast: &[Seat], a: Hero, b: Hero) -> Option<(usize, usize)> {
    let x = seats(cast, a);
    let y = seats(cast, b);
    x.iter().find_map(|p| y.iter().find(|q| q.team == p.team && q.player != p.player).map(|q| (p.player, q.player)))
}

// ===================== 0.3.0：S14+/双城 8 组宿命对决 =====================

/// 8 组宿命对决（双方在对面两队、都到 9 级时开启；先击杀或助攻击杀对方者获胜并拿永久属性奖励）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Nemesis {
    /// 怒沙宿仇：内瑟斯 vs 雷克顿
    Sands,
    /// 均衡与暗影：慎 vs 劫
    Balance,
    /// 虚空垂钓：贾克斯 vs 卑尔维斯
    VoidFish,
    /// 艺术之争：烬 vs 彗
    Art,
    /// 光荣进化：杰斯 vs 维克托
    Evolution,
    /// 冰火神匠：奥恩 vs 沃利贝尔
    Forge,
    /// 审判与宽恕：凯尔 vs 莫甘娜
    Sisters,
    /// 弑神之战：亚托克斯 vs 潘森
    Godslayer,
}

pub const NEMESES: [Nemesis; 8] = [
    Nemesis::Sands,
    Nemesis::Balance,
    Nemesis::VoidFish,
    Nemesis::Art,
    Nemesis::Evolution,
    Nemesis::Forge,
    Nemesis::Sisters,
    Nemesis::Godslayer,
];

/// 宿命对决胜者的永久属性与一次性金币奖励。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NemesisReward {
    pub attack_mult: i32,
    pub hp_mult: i32,
    pub magic_power: i32,
    pub magic_power_mult: i32,
    pub defence: i32,
    pub magic_resistance: i32,
    pub attack_speed_mult: i32,
    pub skill_cooldown_mult: i32,
    pub vamp: i32,
    pub crit_chance: i32,
    pub gold: i64,
}

impl Nemesis {
    pub fn pair(self) -> (Hero, Hero) {
        match self {
            Nemesis::Sands => (Hero::Nasus, Hero::Renekton),
            Nemesis::Balance => (Hero::Shen, Hero::Zed),
            Nemesis::VoidFish => (Hero::Jax, Hero::Belveth),
            Nemesis::Art => (Hero::Jhin, Hero::Hwei),
            Nemesis::Evolution => (Hero::Jayce, Hero::Viktor),
            Nemesis::Forge => (Hero::Ornn, Hero::Volibear),
            Nemesis::Sisters => (Hero::Kayle, Hero::Morgana),
            Nemesis::Godslayer => (Hero::Aatrox, Hero::Pantheon),
        }
    }

    pub fn log_name(self) -> &'static str {
        match self {
            Nemesis::Sands => "sands",
            Nemesis::Balance => "balance",
            Nemesis::VoidFish => "voidfish",
            Nemesis::Art => "art",
            Nemesis::Evolution => "evolution",
            Nemesis::Forge => "forge",
            Nemesis::Sisters => "sisters",
            Nemesis::Godslayer => "godslayer",
        }
    }

    pub fn buff_name(self) -> &'static str {
        match self {
            Nemesis::Sands => "league_eggs_q_sands",
            Nemesis::Balance => "league_eggs_q_balance",
            Nemesis::VoidFish => "league_eggs_q_void",
            Nemesis::Art => "league_eggs_q_art",
            Nemesis::Evolution => "league_eggs_q_evo",
            Nemesis::Forge => "league_eggs_q_forge",
            Nemesis::Sisters => "league_eggs_q_sisters",
            Nemesis::Godslayer => "league_eggs_q_god",
        }
    }

    /// 持久化到本局水晶 / 防御塔上的开启时刻前缀（`league_eggs_qo_<短名>:<tick>`，缓存淘汰重建时读回）。
    pub fn open_prefix(self) -> &'static str {
        match self {
            Nemesis::Sands => "league_eggs_qo_sands:",
            Nemesis::Balance => "league_eggs_qo_balance:",
            Nemesis::VoidFish => "league_eggs_qo_void:",
            Nemesis::Art => "league_eggs_qo_art:",
            Nemesis::Evolution => "league_eggs_qo_evo:",
            Nemesis::Forge => "league_eggs_qo_forge:",
            Nemesis::Sisters => "league_eggs_qo_sisters:",
            Nemesis::Godslayer => "league_eggs_qo_god:",
        }
    }

    pub fn open_tag(self, tick: usize) -> String {
        format!("{}{tick}", self.open_prefix())
    }

    pub fn parse_open_tag(self, name: &[u8]) -> Option<usize> {
        std::str::from_utf8(name.strip_prefix(self.open_prefix().as_bytes())?).ok()?.parse().ok()
    }

    /// 持久化到本局水晶 / 防御塔上的胜者标记（缓存淘汰重建时读回，确保不丢胜者、不重复发奖）。
    pub fn win_tag(self, a_won: bool) -> &'static str {
        match (self, a_won) {
            (Nemesis::Sands, true) => "league_eggs_q_sands:a",
            (Nemesis::Sands, false) => "league_eggs_q_sands:b",
            (Nemesis::Balance, true) => "league_eggs_q_balance:a",
            (Nemesis::Balance, false) => "league_eggs_q_balance:b",
            (Nemesis::VoidFish, true) => "league_eggs_q_void:a",
            (Nemesis::VoidFish, false) => "league_eggs_q_void:b",
            (Nemesis::Art, true) => "league_eggs_q_art:a",
            (Nemesis::Art, false) => "league_eggs_q_art:b",
            (Nemesis::Evolution, true) => "league_eggs_q_evo:a",
            (Nemesis::Evolution, false) => "league_eggs_q_evo:b",
            (Nemesis::Forge, true) => "league_eggs_q_forge:a",
            (Nemesis::Forge, false) => "league_eggs_q_forge:b",
            (Nemesis::Sisters, true) => "league_eggs_q_sisters:a",
            (Nemesis::Sisters, false) => "league_eggs_q_sisters:b",
            (Nemesis::Godslayer, true) => "league_eggs_q_god:a",
            (Nemesis::Godslayer, false) => "league_eggs_q_god:b",
        }
    }

    /// `a_won == true` 表示 `pair().0` 获胜，`false` 表示 `pair().1` 获胜。
    pub fn reward(self, a_won: bool) -> NemesisReward {
        let r = NemesisReward::default();
        match (self, a_won) {
            // 怒沙宿仇（内瑟斯 / 雷克顿）：胜者均获「飞升之力」+10% 攻击力、+10% 最大生命
            (Nemesis::Sands, _) => NemesisReward { attack_mult: 10, hp_mult: 10, ..r },
            // 均衡与暗影：慎胜 +10 护甲/+10 魔抗/+8% 生命；劫胜 +10% 攻击/+8% 攻速
            (Nemesis::Balance, true) => NemesisReward { defence: 10, magic_resistance: 10, hp_mult: 8, ..r },
            (Nemesis::Balance, false) => NemesisReward { attack_mult: 10, attack_speed_mult: 8, ..r },
            // 虚空垂钓：贾克斯胜 +15 法强/+8% 攻速；卑尔维斯胜 +10% 攻速/+5% 全能吸血
            (Nemesis::VoidFish, true) => NemesisReward { magic_power: 15, attack_speed_mult: 8, ..r },
            (Nemesis::VoidFish, false) => NemesisReward { attack_speed_mult: 10, vamp: 5, ..r },
            // 艺术之争：烬胜 +4% 攻击/+4% 暴击/+44 金币；彗胜 +4% 法强/+4 技能急速/+44 金币
            (Nemesis::Art, true) => NemesisReward { attack_mult: 4, crit_chance: 4, gold: ART_GOLD, ..r },
            (Nemesis::Art, false) => NemesisReward { magic_power_mult: 4, skill_cooldown_mult: 4, gold: ART_GOLD, ..r },
            // 光荣进化：杰斯胜 +8% 攻击/+8 技能急速；维克托胜 +18 法强/+8 技能急速
            (Nemesis::Evolution, true) => NemesisReward { attack_mult: 8, skill_cooldown_mult: 8, ..r },
            (Nemesis::Evolution, false) => NemesisReward { magic_power: 18, skill_cooldown_mult: 8, ..r },
            // 冰火神匠：奥恩胜 +12 护甲/+12 魔抗；沃利贝尔胜 +10% 攻击/+15 法强
            (Nemesis::Forge, true) => NemesisReward { defence: 12, magic_resistance: 12, ..r },
            (Nemesis::Forge, false) => NemesisReward { attack_mult: 10, magic_power: 15, ..r },
            // 审判与宽恕：凯尔胜 +8% 攻速/+10 法强；莫甘娜胜 +15 法强/+8 技能急速
            (Nemesis::Sisters, true) => NemesisReward { attack_speed_mult: 8, magic_power: 10, ..r },
            (Nemesis::Sisters, false) => NemesisReward { magic_power: 15, skill_cooldown_mult: 8, ..r },
            // 弑神之战：亚托克斯胜 +10% 攻击/+5% 吸血；潘森胜 +8% 攻击/+10 护甲/+10 魔抗
            (Nemesis::Godslayer, true) => NemesisReward { attack_mult: 10, vamp: 5, ..r },
            (Nemesis::Godslayer, false) => NemesisReward { attack_mult: 8, defence: 10, magic_resistance: 10, ..r },
        }
    }
}

/// 这一局里对上的所有宿命对决：(任务种类, a 玩家, b 玩家)。
pub fn nemeses(cast: &[Seat]) -> Vec<(Nemesis, usize, usize)> {
    NEMESES.iter().filter_map(|&q| {
        let (ha, hb) = q.pair();
        rivals(cast, ha, hb).map(|(pa, pb)| (q, pa, pb))
    }).collect()
}

/// 宿命对决的等级门槛（双方都到 9 级）。
pub fn nemesis_on(levels: (usize, usize)) -> bool {
    levels.0 >= NEMESIS_LEVEL && levels.1 >= NEMESIS_LEVEL
}

/// 宿命对决胜者（与狩猎相同：先击杀或助攻击杀对方者胜）。
pub fn nemesis_winner(td: &Takedown, pair: (usize, usize)) -> Option<usize> {
    hunt_winner(td, pair)
}

// ===================== 0.3.0：经典同队拍档与阵营宿敌 =====================

/// 同队拍档联合击杀彩蛋（一人击杀、另一人助攻 -> 各 +1 金币）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PartnerKind {
    /// 皮城最佳拍档：凯特琳 + 蔚（另有同行 +1% 移速）
    Piltover,
    /// 法外拍档：格雷福斯 + 崔斯特
    Outlaws,
    /// 光之哨兵：卢锡安 + 赛娜
    Sentinels,
    /// 双风宿缘：亚索 + 永恩
    Wind,
    /// 血脉兄弟：德莱厄斯 + 德莱文
    Blood,
}

impl PartnerKind {
    pub fn pair(self) -> (Hero, Hero) {
        match self {
            PartnerKind::Piltover => (Hero::Caitlyn, Hero::Vi),
            PartnerKind::Outlaws => (Hero::Graves, Hero::TwistedFate),
            PartnerKind::Sentinels => (Hero::Lucian, Hero::Senna),
            PartnerKind::Wind => (Hero::Yasuo, Hero::Yone),
            PartnerKind::Blood => (Hero::Darius, Hero::Draven),
        }
    }

    pub fn log_name(self) -> &'static str {
        match self {
            PartnerKind::Piltover => "piltover",
            PartnerKind::Outlaws => "outlaws",
            PartnerKind::Sentinels => "sentinels",
            PartnerKind::Wind => "wind_allies",
            PartnerKind::Blood => "blood_brothers",
        }
    }
}

pub const PARTNER_KINDS: [PartnerKind; 5] = [
    PartnerKind::Piltover,
    PartnerKind::Outlaws,
    PartnerKind::Sentinels,
    PartnerKind::Wind,
    PartnerKind::Blood,
];

/// 对面宿敌互杀赏金彩蛋（击杀对方 -> 击杀者 +2 金币）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RivalKind {
    /// 比尔吉沃特恩怨：格雷福斯 vs 崔斯特
    Bilgewater,
    /// 双风宿缘：亚索 vs 永恩
    Wind,
    /// 德玛西亚 vs 诺克萨斯：盖伦 vs 德莱厄斯
    DemaciaNoxus,
}

impl RivalKind {
    pub fn pair(self) -> (Hero, Hero) {
        match self {
            RivalKind::Bilgewater => (Hero::Graves, Hero::TwistedFate),
            RivalKind::Wind => (Hero::Yasuo, Hero::Yone),
            RivalKind::DemaciaNoxus => (Hero::Garen, Hero::Darius),
        }
    }

    pub fn log_name(self) -> &'static str {
        match self {
            RivalKind::Bilgewater => "bilgewater",
            RivalKind::Wind => "wind_rivals",
            RivalKind::DemaciaNoxus => "demacia_noxus",
        }
    }
}

pub const RIVAL_KINDS: [RivalKind; 3] = [
    RivalKind::Bilgewater,
    RivalKind::Wind,
    RivalKind::DemaciaNoxus,
];

pub fn partners(cast: &[Seat]) -> Vec<(PartnerKind, usize, usize)> {
    PARTNER_KINDS.iter().filter_map(|&k| {
        let (ha, hb) = k.pair();
        allies(cast, ha, hb).map(|(pa, pb)| (k, pa, pb))
    }).collect()
}

pub fn rival_bounties(cast: &[Seat]) -> Vec<(RivalKind, usize, usize)> {
    RIVAL_KINDS.iter().filter_map(|&k| {
        let (ha, hb) = k.pair();
        rivals(cast, ha, hb).map(|(pa, pb)| (k, pa, pb))
    }).collect()
}

/// 同队拍档联合击杀：一人拿人头、另一人拿助攻 -> `Some((击杀者, 助攻搭档))`。
pub fn joint_takedown(td: &Takedown, pair: (usize, usize)) -> Option<(usize, usize)> {
    let killer = td.killer?;
    let (a, b) = pair;
    if killer == a && td.assists.contains(&b) {
        Some((a, b))
    } else if killer == b && td.assists.contains(&a) {
        Some((b, a))
    } else {
        None
    }
}

/// 同队两人是否都活着且距离在 `PARTNERS_R` 以内（皮城最佳拍档、为爱加速）。
pub fn pair_near(alive: (bool, bool), dist_sq: u64) -> bool {
    let r = game_places::skill_scale::sk(PARTNERS_R);
    alive.0 && alive.1 && dist_sq <= r * r
}

/// 为爱加速：同队的 (兰博, 崔丝塔娜)。
pub fn rumble_love(cast: &[Seat]) -> Option<(usize, usize)> {
    allies(cast, Hero::Rumble, Hero::Tristana)
}

// ===================== 二、趣味属性互动 =====================

/// 7 婕拉和茂凯同队：(婕拉, 茂凯)。
pub fn plant_pair(cast: &[Seat]) -> Option<(usize, usize)> {
    let z = seats(cast, Hero::Zyra);
    let m = seats(cast, Hero::Maokai);
    z.iter().find_map(|a| m.iter().find(|b| b.team == a.team).map(|b| (a.player, b.player)))
}

/// 两个都活着、离得够近。
pub fn plants_near(alive: (bool, bool), dist_sq: u64) -> bool {
    let r = game_places::skill_scale::sk(PLANTS_R);
    alive.0 && alive.1 && dist_sq <= r * r
}

/// 8 忍者的孤独：每个忍者少的最大生命（同队有 n 个忍者时各少 n - 1；只有一个时不在表里）。
pub fn ninja_hp(cast: &[Seat]) -> Vec<(usize, i32)> {
    let ninjas: Vec<Seat> = cast.iter().copied().filter(|s| NINJAS.contains(&s.hero)).collect();
    ninjas
        .iter()
        .filter_map(|a| {
            let others = ninjas.iter().filter(|b| b.team == a.team && b.player != a.player).count() as i32;
            (others > 0).then_some((a.player, -NINJA_HP * others))
        })
        .collect()
}

/// 11 熟女的魅力：这一 tick 该发了（开局后每 `CHARM_EVERY` tick）。
pub fn charm_due(tick: usize) -> bool {
    tick > 0 && tick % CHARM_EVERY == 0
}

/// 身边的一名队友：(玩家, 等级, 活着, 离她的距离平方)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Near {
    pub player: usize,
    pub level: usize,
    pub alive: bool,
    pub dist_sq: u64,
}

/// 美洲狮形态的她身边、等级比她低的活着的队友。
pub fn charmed(her_level: usize, cougar: bool, allies: &[Near]) -> Vec<usize> {
    if !cougar {
        return Vec::new();
    }
    let r = game_places::skill_scale::sk(CHARM_R);
    allies.iter().filter(|a| a.alive && a.level < her_level && a.dist_sq <= r * r).map(|a| a.player).collect()
}

/// 6 太阳镜防晒：对面有莱昂娜的戴墨镜的英雄（玩家）。
pub fn shaded(cast: &[Seat]) -> Vec<usize> {
    let leona = seats(cast, Hero::Leona);
    cast.iter().filter(|s| SUNGLASSES.contains(&s.hero) && leona.iter().any(|l| l.team != s.team)).map(|s| s.player).collect()
}

/// 9 鲨鱼吃小矮子：对面有菲兹的小约德尔人（玩家）。
pub fn prey(cast: &[Seat]) -> Vec<usize> {
    let fizz = seats(cast, Hero::Fizz);
    cast.iter().filter(|s| SWALLOWED.contains(&s.hero) && fizz.iter().any(|f| f.team != s.team)).map(|s| s.player).collect()
}

/// 6 一个戴墨镜的人对面的莱昂娜（提示里的名字）。
pub fn leona_across(cast: &[Seat], wearer: usize) -> Option<usize> {
    let w = hero_of(cast, wearer)?;
    seats(cast, Hero::Leona).into_iter().find(|l| l.team != w.team).map(|l| l.player)
}

/// 7 光合作用：(婕拉, 蕾欧娜)，哪一边都算（league_zyra 的 sun.rs：她的阳光落在植物上就长，同队、对面都一样）。
pub fn sun_pair(cast: &[Seat]) -> Option<(usize, usize)> {
    let z = seats(cast, Hero::Zyra);
    let l = seats(cast, Hero::Leona);
    Some((z.first()?.player, l.first()?.player))
}

/// 10 蛇女不需要鞋：卡西奥佩娅（玩家；不穿鞋是 league_cassiopeia 的装备钩子，移速成长在主包她的数据里）。
pub fn barefoot(cast: &[Seat]) -> Vec<usize> {
    seats(cast, Hero::Cassiopeia).into_iter().map(|s| s.player).collect()
}

/// 霞洛联动：同队的 (霞, 洛)（主包的数据：她的普攻、W 给身边的队友挂标记，洛的数据读到了才有联动）。
pub fn duo(cast: &[Seat]) -> Option<(usize, usize)> {
    let x = seats(cast, Hero::Xayah);
    let r = seats(cast, Hero::Rakan);
    x.iter().find_map(|a| r.iter().find(|b| b.team == a.team).map(|b| (a.player, b.player)))
}

/// 这一局开了哪些彩蛋（开局按阵容定）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Active {
    pub hunt: Option<(usize, usize)>,
    pub queens: Vec<Seat>,
    pub chase: Option<Chase>,
    pub fishing: Option<(Vec<Seat>, Vec<Seat>)>,
    pub bears: Option<(usize, usize)>,
    pub zombies: Option<(usize, usize)>,
    pub plants: Option<(usize, usize)>,
    pub ninjas: Vec<(usize, i32)>,
    pub nidalee: Vec<Seat>,
    /// 6 对面有莱昂娜的戴墨镜的玩家；9 对面有菲兹的小约德尔人。
    pub shades: Vec<usize>,
    pub prey: Vec<usize>,
    /// 0.2.0，玩法在别处、本包只放提示：7 光合作用的 (婕拉, 蕾欧娜)；10 卡西奥佩娅；霞洛联动的 (霞, 洛)。
    pub sun: Option<(usize, usize)>,
    pub barefoot: Vec<usize>,
    pub duo: Option<(usize, usize)>,
    /// 0.3.0：8 组 S14+/双城宿命对决；5 组同队拍档联合击杀；3 组对面宿敌赏金；为爱加速 (兰博, 崔丝塔娜)。
    pub nemeses: Vec<(Nemesis, usize, usize)>,
    pub partners: Vec<(PartnerKind, usize, usize)>,
    pub rival_bounties: Vec<(RivalKind, usize, usize)>,
    pub rumble_love: Option<(usize, usize)>,
}

impl Active {
    pub fn of(cast: &[Seat]) -> Active {
        Active {
            hunt: hunt_pair(cast),
            queens: queens(cast),
            chase: chase(cast),
            fishing: fishing(cast),
            bears: rivals(cast, Hero::Zilean, Hero::Volibear),
            zombies: rivals(cast, Hero::Zyra, Hero::Sion),
            plants: plant_pair(cast),
            ninjas: ninja_hp(cast),
            nidalee: seats(cast, Hero::Nidalee),
            shades: shaded(cast),
            prey: prey(cast),
            sun: sun_pair(cast),
            barefoot: barefoot(cast),
            duo: duo(cast),
            nemeses: nemeses(cast),
            partners: partners(cast),
            rival_bounties: rival_bounties(cast),
            rumble_love: rumble_love(cast),
        }
    }

    pub fn any(&self) -> bool {
        *self != Active::default()
    }

    /// One word an egg for the log line.
    pub fn names(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.hunt.is_some() {
            v.push("hunt");
        }
        if !self.queens.is_empty() {
            v.push("queens");
        }
        if self.chase.is_some() {
            v.push("cops");
        }
        if self.fishing.is_some() {
            v.push("souls");
        }
        if self.bears.is_some() {
            v.push("bears");
        }
        if self.zombies.is_some() {
            v.push("zombies");
        }
        if self.plants.is_some() {
            v.push("plants");
        }
        if !self.ninjas.is_empty() {
            v.push("ninjas");
        }
        if !self.nidalee.is_empty() {
            v.push("charm");
        }
        if !self.shades.is_empty() {
            v.push("shades");
        }
        if !self.prey.is_empty() {
            v.push("shark");
        }
        if self.sun.is_some() {
            v.push("sun");
        }
        if !self.barefoot.is_empty() {
            v.push("barefoot");
        }
        if self.duo.is_some() {
            v.push("duo");
        }
        for &(q, _, _) in &self.nemeses {
            v.push(q.log_name());
        }
        for &(k, _, _) in &self.partners {
            v.push(k.log_name());
        }
        for &(k, _, _) in &self.rival_bounties {
            v.push(k.log_name());
        }
        if self.rumble_love.is_some() {
            v.push("love");
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(player: usize, team: usize, hero: Hero) -> Seat {
        Seat { player, team, hero }
    }

    fn td(victim: usize, killer: Option<usize>, assists: &[usize]) -> Takedown {
        Takedown { tick: 100, victim, killer, assists: assists.to_vec() }
    }

    #[test]
    fn every_hero_id_reads_back() {
        for h in HEROES {
            assert_eq!(Hero::of(h.id()), Some(h));
        }
        assert_eq!(Hero::of("league_malphite"), None);
    }

    #[test]
    fn the_stage_is_level_11_of_12() {
        // League's 16 of 18 on TFM2's 12 levels
        assert_eq!((1.0 + 15.0 * (MAX_LEVEL - 1) as f64 / 17.0_f64).round() as usize, HUNT_LEVEL);
        assert!(hunt_on((11, 11)) && hunt_on((12, 11)));
        assert!(!hunt_on((10, 12)) && !hunt_on((12, 10)));
    }

    #[test]
    fn the_hunt_needs_them_on_opposing_teams() {
        assert_eq!(hunt_pair(&[s(1, 0, Hero::Rengar), s(6, 1, Hero::Khazix)]), Some((1, 6)));
        assert_eq!(hunt_pair(&[s(1, 0, Hero::Rengar), s(2, 0, Hero::Khazix)]), None);
        assert_eq!(hunt_pair(&[s(1, 0, Hero::Rengar)]), None);
    }

    #[test]
    fn the_first_kill_or_assist_on_the_other_wins_the_hunt() {
        let pair = (1, 6);
        assert_eq!(hunt_winner(&td(6, Some(1), &[]), pair), Some(1));
        assert_eq!(hunt_winner(&td(6, Some(2), &[1]), pair), Some(1)); // an assist counts
        assert_eq!(hunt_winner(&td(1, Some(7), &[6, 8]), pair), Some(6));
        assert_eq!(hunt_winner(&td(1, Some(7), &[8]), pair), None); // Kha'Zix not in it
        assert_eq!(hunt_winner(&td(3, Some(6), &[]), pair), None); // another victim
    }

    #[test]
    fn queens_need_a_queen_across() {
        let all = [s(0, 0, Hero::Ashe), s(1, 0, Hero::Sejuani), s(7, 1, Hero::Lissandra)];
        assert_eq!(queens(&all).len(), 3);
        assert!(queens(&[s(0, 0, Hero::Ashe), s(1, 0, Hero::Sejuani)]).is_empty());
        assert!(queens(&[s(0, 0, Hero::Ashe)]).is_empty());
        assert!(!queens_on(19) && queens_on(20));
    }

    #[test]
    fn the_queen_is_the_killer_or_the_first_assisting_rival_queen() {
        let q = [s(0, 0, Hero::Ashe), s(1, 0, Hero::Sejuani), s(7, 1, Hero::Lissandra)];
        assert_eq!(queen_winner(&td(7, Some(0), &[1]), &q), Some(0));
        assert_eq!(queen_winner(&td(7, Some(3), &[1, 0]), &q), Some(1));
        assert_eq!(queen_winner(&td(0, Some(7), &[]), &q), Some(7));
        // her own team's queen cannot win on her; a non-queen victim wins nothing
        assert_eq!(queen_winner(&td(0, Some(5), &[1]), &q), None);
        assert_eq!(queen_winner(&td(5, Some(0), &[]), &q), None);
    }

    #[test]
    fn cops_count_takedowns_both_ways() {
        let cast = [s(3, 0, Hero::Jinx), s(8, 1, Hero::Caitlyn), s(9, 1, Hero::Vi)];
        let c = chase(&cast).expect("a chase");
        assert_eq!(c.cops.len(), 2);
        // Jinx down: every cop in it
        assert_eq!(arrests(&td(3, Some(8), &[9]), &c), vec![8, 9]);
        assert_eq!(arrests(&td(3, Some(5), &[9]), &c), vec![9]);
        // a cop down by Jinx (an assist counts too)
        assert_eq!(arrests(&td(8, Some(4), &[3]), &c), vec![3]);
        assert!(arrests(&td(8, Some(4), &[]), &c).is_empty());
        assert!(arrests(&td(5, Some(3), &[]), &c).is_empty());
    }

    #[test]
    fn a_cop_on_jinx_s_own_team_is_no_cop() {
        let cast = [s(3, 0, Hero::Jinx), s(2, 0, Hero::Vi), s(8, 1, Hero::Caitlyn)];
        let c = chase(&cast).expect("a chase");
        assert_eq!(c.cops, vec![s(8, 1, Hero::Caitlyn)]);
        assert!(chase(&[s(3, 0, Hero::Jinx), s(2, 0, Hero::Vi)]).is_none());
        assert!(chase(&[s(8, 1, Hero::Caitlyn)]).is_none());
    }

    #[test]
    fn souls_go_by_the_killer() {
        let cast = [s(4, 0, Hero::Thresh), s(8, 1, Hero::Senna), s(9, 1, Hero::Lucian)];
        assert!(fishing(&cast).is_some());
        assert_eq!(soul_event(&td(8, Some(4), &[]), &cast), Some((4, Soul::Taken)));
        assert_eq!(soul_event(&td(4, Some(8), &[]), &cast), Some((8, Soul::FreedBySenna)));
        assert_eq!(soul_event(&td(4, Some(9), &[8]), &cast), Some((9, Soul::FreedByLucian)));
        // an assist is not a kill; Thresh killing Lucian takes no soul
        assert_eq!(soul_event(&td(8, Some(2), &[4]), &cast), None);
        assert_eq!(soul_event(&td(9, Some(4), &[]), &cast), None);
        assert!(fishing(&[s(4, 0, Hero::Thresh), s(1, 0, Hero::Senna)]).is_none());
    }

    #[test]
    fn soul_stats_stack_to_the_cap() {
        assert_eq!(soul_stats(Soul::Taken, 1), (SOUL_DEF, SOUL_AP, 0, 0));
        assert_eq!(soul_stats(Soul::Taken, 5), (SOUL_DEF * 3, SOUL_AP * 3, 0, 0));
        assert_eq!(soul_stats(Soul::FreedBySenna, 2), (0, 0, 2 * SENNA_CRIT, 2 * SENNA_RANGE));
        // Lucian's is the smaller one
        let (_, _, c, r) = soul_stats(Soul::FreedByLucian, 1);
        assert!(c < SENNA_CRIT && r < SENNA_RANGE);
    }

    #[test]
    fn bounties_pay_the_killer_only() {
        let cast = [s(2, 0, Hero::Zilean), s(6, 1, Hero::Volibear), s(1, 0, Hero::Zyra), s(5, 1, Hero::Sion)];
        assert_eq!(bounty(&td(6, Some(2), &[]), &cast, Hero::Zilean, Hero::Volibear, BEAR_GOLD), Some((2, 11)));
        assert_eq!(bounty(&td(2, Some(6), &[]), &cast, Hero::Zilean, Hero::Volibear, BEAR_GOLD), Some((6, 11)));
        assert_eq!(bounty(&td(6, Some(1), &[2]), &cast, Hero::Zilean, Hero::Volibear, BEAR_GOLD), None);
        assert_eq!(bounty(&td(5, Some(1), &[]), &cast, Hero::Zyra, Hero::Sion, ZOMBIE_GOLD), Some((1, 2)));
        assert_eq!(bounty(&td(1, Some(5), &[]), &cast, Hero::Zyra, Hero::Sion, ZOMBIE_GOLD), Some((5, 2)));
        assert_eq!(rivals(&cast, Hero::Zilean, Hero::Volibear), Some((2, 6)));
        assert_eq!(rivals(&[s(2, 0, Hero::Zilean), s(3, 0, Hero::Volibear)], Hero::Zilean, Hero::Volibear), None);
    }

    #[test]
    fn plants_walk_together_on_one_team() {
        assert_eq!(plant_pair(&[s(1, 0, Hero::Zyra), s(3, 0, Hero::Maokai)]), Some((1, 3)));
        assert_eq!(plant_pair(&[s(1, 0, Hero::Zyra), s(8, 1, Hero::Maokai)]), None);
        assert!(plants_near((true, true), PLANTS_R * PLANTS_R));
        assert!(!plants_near((true, true), PLANTS_R * PLANTS_R + 1));
        assert!(!plants_near((true, false), 0));
    }

    #[test]
    fn ninjas_lose_one_max_health_per_other_ninja() {
        let cast = [s(0, 0, Hero::Shen), s(1, 0, Hero::Zed), s(2, 0, Hero::Akali), s(7, 1, Hero::Kennen)];
        let mut hp = ninja_hp(&cast);
        hp.sort();
        assert_eq!(hp, vec![(0, -2), (1, -2), (2, -2)]); // Kennen alone on his team: untouched
        assert!(ninja_hp(&[s(0, 0, Hero::Shen), s(7, 1, Hero::Zed)]).is_empty());
    }

    #[test]
    fn the_cougar_charms_lower_level_allies_near_her() {
        let near = |player, level, dist: u64| Near { player, level, alive: true, dist_sq: dist * dist };
        let allies = [near(1, 6, 10_000), near(2, 8, 10_000), near(3, 5, CHARM_R + 1), near(4, 7, CHARM_R)];
        assert_eq!(charmed(8, true, &allies), vec![1, 4]);
        assert!(charmed(8, false, &allies).is_empty());
        let dead = Near { alive: false, ..near(1, 1, 0) };
        assert!(charmed(8, true, &[dead]).is_empty());
        assert!(!charm_due(0) && charm_due(CHARM_EVERY) && !charm_due(CHARM_EVERY + 1));
    }

    #[test]
    fn sunglasses_only_against_a_leona_across() {
        let cast = [s(0, 0, Hero::Leona), s(1, 0, Hero::Vayne), s(6, 1, Hero::LeeSin), s(7, 1, Hero::Ziggs), s(8, 1, Hero::Zed)];
        assert_eq!(shaded(&cast), vec![6, 7]); // Vayne is on Leona's own team; Zed's mask is no sunglasses
        assert!(shaded(&[s(1, 0, Hero::Vayne), s(6, 1, Hero::Twitch)]).is_empty(), "no Leona");
        assert_eq!(SUNGLASSES.len(), 6);
    }

    #[test]
    fn the_shark_hunts_the_yordles_across() {
        let cast = [s(0, 0, Hero::Fizz), s(1, 0, Hero::Lulu), s(5, 1, Hero::Kennen), s(6, 1, Hero::Ziggs), s(7, 1, Hero::Heimerdinger)];
        assert_eq!(prey(&cast), vec![5, 6]); // Lulu is his ally; Heimerdinger's head is too big
        assert!(prey(&[s(1, 0, Hero::Lulu), s(5, 1, Hero::Annie)]).is_empty(), "no Fizz");
        assert!(!SWALLOWED.contains(&Hero::Heimerdinger));
    }

    #[test]
    fn the_cast_turns_on_its_eggs() {
        let cast = [s(0, 0, Hero::Rengar), s(5, 1, Hero::Khazix), s(1, 0, Hero::Nidalee)];
        let a = Active::of(&cast);
        assert_eq!(a.names(), vec!["hunt", "charm"]);
        assert!(a.any());
        assert!(!Active::of(&[]).any());
        let b = Active::of(&[s(0, 0, Hero::Leona), s(5, 1, Hero::Vayne), s(1, 0, Hero::Fizz), s(6, 1, Hero::Tristana)]);
        assert_eq!(b.names(), vec!["shades", "shark"]);
        // a wearer or a yordle alone turns nothing on
        assert!(!Active::of(&[s(5, 1, Hero::Vayne), s(6, 1, Hero::Tristana)]).any());
    }

    #[test]
    fn the_eggs_played_elsewhere_read_the_cast_too() {
        // 6: the Leona across names the wearer's notice; her own team's wearer has none
        let cast = [s(0, 0, Hero::Leona), s(1, 0, Hero::Vayne), s(6, 1, Hero::LeeSin)];
        assert_eq!(leona_across(&cast, 6), Some(0));
        assert_eq!(leona_across(&cast, 1), None);
        assert_eq!(leona_across(&cast, 9), None, "not in the cast");
        // 7 photosynthesis: Zyra and Leona on either side
        assert_eq!(sun_pair(&[s(2, 0, Hero::Zyra), s(7, 1, Hero::Leona)]), Some((2, 7)));
        assert_eq!(sun_pair(&[s(2, 0, Hero::Zyra), s(3, 0, Hero::Leona)]), Some((2, 3)));
        assert_eq!(sun_pair(&[s(2, 0, Hero::Zyra)]), None);
        // 10: every Cassiopeia
        assert_eq!(barefoot(&[s(4, 0, Hero::Cassiopeia), s(5, 1, Hero::Zyra)]), vec![4]);
        // the duo: Xayah and Rakan on one team only
        assert_eq!(duo(&[s(3, 0, Hero::Xayah), s(4, 0, Hero::Rakan)]), Some((3, 4)));
        assert_eq!(duo(&[s(3, 0, Hero::Xayah), s(9, 1, Hero::Rakan)]), None);
        let a = Active::of(&[s(3, 0, Hero::Xayah), s(4, 0, Hero::Rakan), s(5, 1, Hero::Cassiopeia), s(6, 1, Hero::Zyra),
                             s(1, 0, Hero::Leona)]);
        assert_eq!(a.names(), vec!["sun", "barefoot", "duo"]);
        // Cassiopeia alone is an egg (her opening notice); Xayah alone is none
        assert!(Active::of(&[s(5, 1, Hero::Cassiopeia)]).any());
        assert!(!Active::of(&[s(3, 0, Hero::Xayah)]).any());
    }

    #[test]
    fn all_eight_nemesis_quests_trigger_at_level_9_and_award_their_rewards() {
        assert!(!nemesis_on((8, 9)) && !nemesis_on((9, 8)) && nemesis_on((9, 9)) && nemesis_on((12, 9)));
        for q in NEMESES {
            let (ha, hb) = q.pair();
            // opposing teams: detected
            let opp = [s(0, 0, ha), s(5, 1, hb)];
            assert_eq!(nemeses(&opp), vec![(q, 0, 5)], "{q:?}");
            // same team: not a nemesis quest
            assert!(nemeses(&[s(0, 0, ha), s(1, 0, hb)]).is_empty(), "{q:?}");
            // kill or assist on rival wins
            assert_eq!(nemesis_winner(&td(5, Some(0), &[]), (0, 5)), Some(0));
            assert_eq!(nemesis_winner(&td(5, Some(1), &[0]), (0, 5)), Some(0));
            assert_eq!(nemesis_winner(&td(0, Some(6), &[5]), (0, 5)), Some(5));
            assert_eq!(nemesis_winner(&td(0, Some(6), &[7]), (0, 5)), None);
            // both sides have a non-empty reward
            assert_ne!(q.reward(true), NemesisReward::default(), "{q:?} a");
            assert_ne!(q.reward(false), NemesisReward::default(), "{q:?} b");
        }
        // spot-check key rewards
        assert_eq!(Nemesis::Sands.reward(true), NemesisReward { attack_mult: 10, hp_mult: 10, ..Default::default() });
        assert_eq!(Nemesis::Art.reward(true).gold, 44);
        assert_eq!(Nemesis::Art.reward(false).gold, 44);
        assert_eq!(Nemesis::Forge.reward(true), NemesisReward { defence: 12, magic_resistance: 12, ..Default::default() });
        assert_eq!(Nemesis::Godslayer.reward(true), NemesisReward { attack_mult: 10, vamp: 5, ..Default::default() });
    }

    #[test]
    fn partners_joint_takedowns_rival_bounties_and_rumble_love() {
        // 5 allied partner pairs
        for k in PARTNER_KINDS {
            let (ha, hb) = k.pair();
            assert_eq!(partners(&[s(1, 0, ha), s(2, 0, hb)]), vec![(k, 1, 2)], "{k:?}");
            assert!(partners(&[s(1, 0, ha), s(6, 1, hb)]).is_empty(), "{k:?} opposing");
        }
        // joint takedown requires one killer + one assist from the pair
        assert_eq!(joint_takedown(&td(7, Some(1), &[2]), (1, 2)), Some((1, 2)));
        assert_eq!(joint_takedown(&td(7, Some(2), &[3, 1]), (1, 2)), Some((2, 1)));
        assert_eq!(joint_takedown(&td(7, Some(1), &[3]), (1, 2)), None);
        assert_eq!(joint_takedown(&td(7, Some(3), &[1, 2]), (1, 2)), None);

        // 3 opposing rival bounties
        for k in RIVAL_KINDS {
            let (ha, hb) = k.pair();
            assert_eq!(rival_bounties(&[s(1, 0, ha), s(6, 1, hb)]), vec![(k, 1, 6)], "{k:?}");
            assert!(rival_bounties(&[s(1, 0, ha), s(2, 0, hb)]).is_empty(), "{k:?} same team");
        }

        // Rumble + Tristana love speed: same team & within PARTNERS_R
        assert_eq!(rumble_love(&[s(0, 0, Hero::Rumble), s(3, 0, Hero::Tristana)]), Some((0, 3)));
        assert_eq!(rumble_love(&[s(0, 0, Hero::Rumble), s(8, 1, Hero::Tristana)]), None);
        assert!(pair_near((true, true), PARTNERS_R * PARTNERS_R));
        assert!(!pair_near((true, true), PARTNERS_R * PARTNERS_R + 1));
        assert!(!pair_near((true, false), 0));
    }
}
