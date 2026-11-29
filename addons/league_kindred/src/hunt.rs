//! 千珏之印的狩猎（0.2.0，2026-11-11）。用户：「千珏印记是不是不能印记英雄啊 你看看 如果不能的话就要改了」。
//!
//! 主包是纯数据：读不到别人身上的东西，也没法「指名」一个英雄，所以那里的千珏之印是个近似——她普攻打过的敌方英雄 3 秒内
//! 阵亡就加一层印记，谁都算，没有哪个英雄头上有印记，她一死印记就清空。英雄联盟的规则（客户端 zh_CN 的说明和 wiki，
//! 2026-11-11 读）：羊灵指名一名敌方英雄作为狩猎目标（最近 6 秒没和她交过手的），8 秒后狩猎生效；参与击杀（击杀或助攻）
//! 被狩猎的目标得一层印记，印记永久保留；成功狩猎过的英雄 240 秒内不会再被指名；每 75 秒指名一次（狼灵狩猎野怪，本包不做）。
//!
//! 本包的千珏副本（make_override.py：build_kindred 的 `p_native=1`）去掉普攻里数据的那套近似，印记全由这个被动
//! `league_kindred:hunt` 给：
//!
//! - **指名**：开局 [`FIRST_PICK`] tick 起每 [`PICK_EVERY`] tick 一次。活着的敌方英雄里，[`IMMUNE_T`] 内没被她成功狩猎过、
//!   [`COMBAT_T`] tick 内没和她交过手（她打中过他、他打中过她）的，挑最脆的（最大生命最少；一样就当前生命比例低的）
//!   ——AI 点不了头像，挑最可能被拿下的。他头顶出现半透明、一闪一闪的印记（[`WAIT`]，本包图 `league_kindred_hunt` 的
//!   `wait`），[`ARM_T`] tick 后换成完整的印记（[`HUNTED`]，`on`）：狩猎生效。
//! - **完成**：他阵亡时看击杀记录——她是击杀者或助攻者，而且狩猎已经生效：一层印记。主包的 `league_kindred_p_mark`
//!   （攻速、法强照主包，由副本的 params 传来；射程是 league.dll 的 league:range 按这个名字给的）、`league_kindred_p_has`
//!   （横生惧意读它）、她头顶主包的得印记画面 `league_kindred_p_stack` 和音效 `league_kindred_p`；他 [`IMMUNE_T`] 内不会再被
//!   指名。不是她参与的、或还没生效就死了：这次落空。不管哪种，印记都从尸体上去掉。
//! - **作罢**：到下一次指名时他还活着，这次狩猎作罢（印记去掉），重新指名（还可以是他）。
//! - **0.2.3 指名谁**（用户 2026-11-29：「千珏的印记是永远只会锁定一个人吗 现在？ 好奇怪 而且很难叠出来」，选「挑离她最近的，
//!   作罢的不连挑」）：以前挑最脆的（最大生命最少），一局里总是同一个——11-29 的日志，一局开头连着 5 次都是金克丝，每次 75 秒没
//!   杀掉就作罢、再挑回她，第 17 分钟才拿到第一层。英雄联盟是玩家自己挑马上打得到的人：现在挑离她最近的（一样近就当前生命
//!   比例低的），上一轮作罢的那个，有别人可挑时这一轮不挑他（[`pick`]）。
//! - **0.2.3 狼灵的野怪狩猎**（用户选「两边野区都算」）：英雄联盟里千珏的层数大多从这里来——狼灵自动挑一只大型野怪，2:53 起
//!   （[`WOLF_FIRST`]），每次 [`WOLF_T`]（180 秒），打掉或到时间后歇 [`WOLF_REST`]（45 秒）再挑；她 [`WOLF_HIT_T`]（6 秒）内
//!   打过它、它倒下就得一层。英雄联盟只挑敌方野区的，本游戏的 AI 很少进对面野区，所以两边都算。按层数分档（[`wolf_pool`]，
//!   英雄联盟：0 层河蟹、1–3 层蛤蟆 / 锋喙鸟、4–7 层红蓝 / 石甲虫 / 狼、8 层起先锋 / 大龙 / 小龙）：这里没有河蟹、各张地图的野怪
//!   名字不一样，就按种类和血量分——0–7 层挑营地里最大的那只普通野怪（`Jungle`，[`CAMP_R`] 内最大生命最高的），4–7 层只挑
//!   其中最大生命排在上半的；8 层起只挑小龙、大龙一类（`Serpen` / `Epic`，名字带 voidgrub 的虚空潮虫不算）。挑哪只按比赛的
//!   种子定（两份模拟一样）。它头顶是完整的千珏之印（[`HUNTED`]）。击杀者是谁游戏只给英雄记，野怪这里只看她 6 秒内打没打过它。
//! - **印记死了不掉**：活着时记下身上的每一层（和 league_veigar_power 一样，按完整的数值配对），少了（阵亡、复活时引擎
//!   清掉）就补回；她死着时完成的狩猎记成欠的，复活后补上。
//!
//! 日志（league_kindred.log）：每次指名、生效、完成、落空、作罢一行（`HUNT PICK / ARMED / DONE / LOST / LAPSED`），
//! 狼灵的 `WOLF PICK / DONE / LOST / LAPSED`，每次补回一行（`MARKS KEPT`）。

use mod_api_stable::*;

use super::{counted, head, team_lane, who, wlog};

/// 第一次指名（开局 1 秒）。
pub const FIRST_PICK: usize = 60;
/// 每 75 秒指名一次（英雄联盟的羊灵：75 秒一轮）。
pub const PICK_EVERY: usize = 75 * 60;
/// 指名 8 秒后狩猎生效。
pub const ARM_T: usize = 8 * 60;
/// 成功狩猎过的英雄 240 秒内不会再被指名。
pub const IMMUNE_T: usize = 240 * 60;
/// 最近 6 秒和她交过手的不指名。
pub const COMBAT_T: usize = 6 * 60;
/// 他阵亡后最多等几 tick 击杀记录（记录和阵亡同一 tick 写，多等几 tick 保险）。
pub const KILL_WAIT: usize = 6;

/// 0.2.3 狼灵：第一次 2:53 挑野怪（英雄联盟的 wiki）。
pub const WOLF_FIRST: usize = 173 * 60;
/// 一次狩猎 180 秒，打掉或到时间后歇 45 秒再挑。
pub const WOLF_T: usize = 180 * 60;
pub const WOLF_REST: usize = 45 * 60;
/// 她这么多 tick 内打过它、它倒下才算她的。
pub const WOLF_HIT_T: usize = 6 * 60;
/// 一个营地：这么近以内的普通野怪算一窝，最大生命最高的那只是「大型野怪」。
pub const CAMP_R: f64 = 30_000.0;
/// 狼灵挑不到野怪（都死了）时隔多久再看。
pub const WOLF_RETRY: usize = 60;

/// 头顶的印记：指名后、生效前（她的队伍 0 蓝 / 1 红各一个名字：两边都有千珏时互不干扰）。
pub const WAIT: [&str; 2] = ["league_kindred_hunt_wait_b", "league_kindred_hunt_wait_r"];
/// 头顶的印记：狩猎生效后。
pub const HUNTED: [&str; 2] = ["league_kindred_hunted_b", "league_kindred_hunted_r"];
/// 主包的一层印记、「有印记」的旗子、得印记的画面、音效。
pub const MARK: &str = "league_kindred_p_mark";
pub const HAS: &str = "league_kindred_p_has";
pub const SHOW: &str = "league_kindred_p_stack";
pub const SOUND: &str = "league_kindred_p";

/// 副本的 params：一层印记的攻速、法强，得印记画面停几 tick（主包 build_kindred 的 p_as / p_ap / p_show）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    pub attack_speed: i32,
    pub magic_power: i32,
    pub show: usize,
}

impl Default for Params {
    fn default() -> Self {
        Params { attack_speed: 4, magic_power: 1, show: 90 }
    }
}

/// `{"ap":1,"as":4,"show":90}` -> Params（没写的用默认）。
pub fn parse_params(json: &str) -> Params {
    let mut p = Params::default();
    let body = json.trim().trim_start_matches('{').trim_end_matches('}');
    for pair in body.split(',') {
        let Some((k, v)) = pair.split_once(':') else { continue };
        let Ok(v) = v.trim().parse::<i64>() else { continue };
        match k.trim().trim_matches('"') {
            "as" => p.attack_speed = v as i32,
            "ap" => p.magic_power = v as i32,
            "show" => p.show = v.max(1) as usize,
            _ => {}
        }
    }
    p
}

/// 一个能被指名的敌方英雄：实体、(当前, 最大) 生命、站在哪。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub entity: usize,
    pub hp: (usize, usize),
    pub at: (f64, f64),
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// 这一 tick 指名谁：`from` 她站的地方，`immune` 是 (实体, 到哪一 tick)，`fought` 是 (实体, 最后一次交手的 tick)，`skip`
/// 上一轮作罢的那个（有别人可挑时不挑他）。0.2.3：挑离她最近的（一样近就当前生命比例低的）；以前挑最脆的，一局里总是同一个。
pub fn pick(cands: &[Candidate], from: (f64, f64), immune: &[(usize, usize)], fought: &[(usize, usize)], skip: Option<usize>,
            tick: usize) -> Option<usize> {
    let ok: Vec<&Candidate> = cands
        .iter()
        .filter(|c| !immune.iter().any(|&(e, until)| e == c.entity && until > tick))
        .filter(|c| !fought.iter().any(|&(e, last)| e == c.entity && last + COMBAT_T > tick))
        .collect();
    let others = ok.iter().any(|c| Some(c.entity) != skip);
    let share = |c: &Candidate| c.hp.0 * 1000 / c.hp.1.max(1);
    ok.into_iter()
        .filter(|c| !others || Some(c.entity) != skip)
        .min_by(|a, b| {
            dist(a.at, from).total_cmp(&dist(b.at, from)).then(share(a).cmp(&share(b))).then(a.entity.cmp(&b.entity))
        })
        .map(|c| c.entity)
}

/// 0.2.3 狼灵能挑的一只野怪：实体、是不是小龙 / 大龙一类（`Serpen` / `Epic`）、最大生命、站在哪。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beast {
    pub entity: usize,
    pub epic: bool,
    pub max_hp: usize,
    pub at: (f64, f64),
}

/// 0.2.3 这一轮狼灵能挑的（按编号排好）：`marks` 层印记。0–7 层：营地里最大的那只普通野怪（[`CAMP_R`] 内最大生命最高的，
/// 一样高按编号）；4–7 层只要其中最大生命排在上半的；8 层起只要小龙、大龙一类。
pub fn wolf_pool(beasts: &[Beast], marks: usize) -> Vec<usize> {
    let mut out: Vec<usize> = if marks >= 8 {
        beasts.iter().filter(|b| b.epic).map(|b| b.entity).collect()
    } else {
        let plain: Vec<&Beast> = beasts.iter().filter(|b| !b.epic).collect();
        let big: Vec<&Beast> = plain
            .iter()
            .filter(|b| {
                plain.iter().all(|o| o.entity == b.entity || dist(o.at, b.at) > CAMP_R
                    || (o.max_hp, std::cmp::Reverse(o.entity)) < (b.max_hp, std::cmp::Reverse(b.entity)))
            })
            .copied()
            .collect();
        if marks >= 4 {
            let mut hp: Vec<usize> = big.iter().map(|b| b.max_hp).collect();
            hp.sort_unstable();
            let mid = hp.get(hp.len() / 2).copied().unwrap_or(0);
            big.iter().filter(|b| b.max_hp >= mid).map(|b| b.entity).collect()
        } else {
            big.iter().map(|b| b.entity).collect()
        }
    };
    out.sort_unstable();
    out
}

/// 0.2.3：从 `n` 只里挑第几只（按比赛的种子、这一 tick、她的编号定：两份模拟一样，每轮不一样）。
pub fn roll(seed: u64, tick: usize, me: usize, n: usize) -> usize {
    let mut z = seed ^ (tick as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ ((me as u64) << 32) ^ 0x5EED;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z % n.max(1) as u64) as usize
}

/// 被狩猎的 `victim`（队伍, 分路）从 `from` 起阵亡的那一条击杀记录里有没有她 `me`（队伍, 分路）：击杀者或助攻者
/// -> Some(true)；有记录、没有她 -> Some(false)；还没有记录 -> None。
pub fn takedown(log: &[KillLogV1], victim: (usize, u32), me: (usize, u32), from: usize) -> Option<bool> {
    let k = log
        .iter()
        .rev()
        .take_while(|k| k.tick >= from)
        .find(|k| k.killed_position == victim.1 && k.killer_team != victim.0)?;
    if k.killer_team != me.0 {
        return Some(false);
    }
    let assists = &k.assist_positions[..(k.assist_count as usize).min(4)];
    Some(k.killer_position == me.1 || assists.contains(&me.1))
}

/// `kept` 里有、`have` 里没有的那些（按完整的数值配对，league_veigar_power 的 missing）。
pub fn missing(kept: &[BuffV1], have: &[BuffV1]) -> Vec<BuffV1> {
    let mut left: Vec<Option<&BuffV1>> = have.iter().map(Some).collect();
    let mut out = Vec::new();
    for k in kept {
        match left.iter_mut().find(|h| h.is_some_and(|h| h == k)) {
            Some(slot) => *slot = None,
            None => out.push(*k),
        }
    }
    out
}

/// 0.2.3 狼灵正在狩猎的野怪：实体、挑的 tick、她最后一次打中它的 tick。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Prey {
    entity: usize,
    picked: usize,
    hit: Option<usize>,
}

/// 正在狩猎的那个人：实体、(队伍, 分路)、指名的 tick、生效了没有、阵亡后等了几 tick 击杀记录。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Quarry {
    entity: usize,
    who: Option<(usize, u32)>,
    picked: usize,
    armed: bool,
    waited: usize,
}

#[derive(Clone, Default)]
pub struct Hunt {
    p: Params,
    /// 她活着时身上看到的每一层印记和「有印记」的旗子。
    kept: Vec<BuffV1>,
    /// 她死着时完成的狩猎（复活后补上）。
    owed: usize,
    quarry: Option<Quarry>,
    next_pick: Option<usize>,
    immune: Vec<(usize, usize)>,
    fought: Vec<(usize, usize)>,
    was_alive: bool,
    /// 这一局完成的狩猎（日志）。
    done: usize,
    /// 0.2.3：上一轮作罢的那个（这一轮有别人可挑时不挑他）。
    lapsed: Option<usize>,
    /// 0.2.3 狼灵：正在狩猎的野怪、下一次挑的 tick、这一局打掉了几只。
    wolf: Option<Prey>,
    next_wolf: Option<usize>,
    wolf_done: usize,
}

fn buffs_named(sim: &StableSim<'_>, id: usize, names: &[&str]) -> Vec<BuffV1> {
    sim.get_entity(id).map_or_else(Vec::new, |e| {
        (0..e.buff_count()).filter_map(|i| e.buff_at(i)).filter(|b| names.contains(&b.name())).collect()
    })
}

fn has(sim: &StableSim<'_>, id: usize, name: &str) -> bool {
    sim.get_entity(id).is_some_and(|e| (0..e.buff_count()).filter_map(|i| e.buff_at(i)).any(|b| b.name() == name))
}

fn say(kind: &'static str, line: String) {
    if let Some(k) = counted(kind) {
        wlog(format!("{line} #{k}"));
    }
}

impl Hunt {
    fn note_fight(&mut self, sim: &StableSim<'_>, me: usize, other: usize) {
        let (Some(a), Some(b)) = (sim.get_entity(me), sim.get_entity(other)) else { return };
        if !b.is_champion() || a.team() == b.team() {
            return;
        }
        let tick = sim.tick();
        match self.fought.iter_mut().find(|f| f.0 == other) {
            Some(f) => f.1 = tick,
            None => self.fought.push((other, tick)),
        }
    }

    /// 一层印记（她死着就记成欠的）。
    fn gain(&mut self, sim: &mut StableSim<'_>, me: usize, alive: bool) {
        if !alive {
            self.owed += 1;
            return;
        }
        let mut b = BuffV1::named(MARK);
        b.attack_speed_mult = self.p.attack_speed;
        b.magic_power = self.p.magic_power;
        sim.add_buff(me, &b);
        if !has(sim, me, HAS) {
            sim.add_buff(me, &BuffV1::named(HAS));
        }
        sim.entity_remove_buff(me, SHOW);
        sim.add_buff(me, &BuffV1::timed(SHOW, self.p.show));
        sim.play_sfx(SOUND, me, &InputTargetV1::target(me));
    }

    /// 印记死了不掉。
    fn keep(&mut self, sim: &mut StableSim<'_>, me: usize, alive: bool) {
        if alive {
            for _ in 0..std::mem::take(&mut self.owed) {
                self.gain(sim, me, true);
            }
        }
        let have = buffs_named(sim, me, &[MARK, HAS]);
        let gone = missing(&self.kept, &have);
        if gone.is_empty() {
            if alive && have.len() > self.kept.len() {
                self.kept = have;
            }
            return;
        }
        for b in &gone {
            sim.add_buff(me, b);
        }
        let marks = self.kept.iter().filter(|b| b.name() == MARK).count();
        say("kept", format!("{} MARKS KEPT: {} put back ({}), {marks} marks", head(sim, me), gone.len(),
                            if alive { "alive" } else { "dead" }));
    }

    fn clear_marks(sim: &mut StableSim<'_>, q: &Quarry, team: usize) {
        sim.entity_remove_buff(q.entity, WAIT[team]);
        sim.entity_remove_buff(q.entity, HUNTED[team]);
    }

    fn step(&mut self, sim: &mut StableSim<'_>, me: usize, team: usize, alive: bool) {
        let tick = sim.tick();
        let side = team.min(1);
        let next = *self.next_pick.get_or_insert(FIRST_PICK);
        if let Some(mut q) = self.quarry {
            let target_alive = sim.get_entity(q.entity).is_some_and(|t| t.is_alive());
            if target_alive && !q.armed && tick >= q.picked + ARM_T {
                sim.entity_remove_buff(q.entity, WAIT[side]);
                sim.add_buff(q.entity, &BuffV1::named(HUNTED[side]));
                q.armed = true;
                say("armed", format!("{} HUNT ARMED on {}", head(sim, me), who(sim, q.entity)));
            }
            if !target_alive {
                let log: Vec<KillLogV1> = (0..sim.kill_log_count()).filter_map(|i| sim.kill_log_at(i)).collect();
                let mine = team_lane(sim, me);
                let res = match (q.who, mine) {
                    (Some(v), Some(m)) => takedown(&log, v, m, q.picked),
                    _ => Some(false),
                };
                if res.is_none() && q.waited < KILL_WAIT {
                    q.waited += 1;
                    self.quarry = Some(q);
                    return;
                }
                let name = who(sim, q.entity);
                match res {
                    Some(true) if q.armed => {
                        self.gain(sim, me, alive);
                        self.done += 1;
                        self.immune.retain(|i| i.0 != q.entity);
                        self.immune.push((q.entity, tick + IMMUNE_T));
                        say("done", format!("{} HUNT DONE on {name}: a mark ({} hunts this match{})", head(sim, me),
                                            self.done, if alive { "" } else { ", owed until she is back" }));
                    }
                    Some(true) => say("lost", format!("{} HUNT LOST on {name}: taken down {} ticks after the pick, before it \
                                                       armed", head(sim, me), tick - q.picked)),
                    Some(false) => say("lost", format!("{} HUNT LOST on {name}: died without her", head(sim, me))),
                    None => say("lost", format!("{} HUNT LOST on {name}: no kill record", head(sim, me))),
                }
                Self::clear_marks(sim, &q, side);
                self.quarry = None;
            } else if tick >= q.picked + PICK_EVERY {
                Self::clear_marks(sim, &q, side);
                say("lapsed", format!("{} HUNT LAPSED on {} (alive after {} s)", head(sim, me), who(sim, q.entity),
                                      PICK_EVERY / 60));
                self.quarry = None;
                self.lapsed = Some(q.entity);
            } else {
                self.quarry = Some(q);
            }
        }
        if self.quarry.is_some() || tick < next {
            return;
        }
        let from = sim.get_entity(me).map_or((0.0, 0.0), |e| (e.pos().0 as f64, e.pos().1 as f64));
        let cands: Vec<Candidate> = (0..sim.champion_count())
            .map(|i| sim.champion_id_at(i))
            .filter_map(|id| sim.get_entity(id).map(|e| (id, e.is_alive(), e.team(), e.hp(), e.pos())))
            .filter(|&(_, alive, t, _, _)| alive && t != team)
            .map(|(id, _, _, hp, at)| Candidate { entity: id, hp, at: (at.0 as f64, at.1 as f64) })
            .collect();
        match pick(&cands, from, &self.immune, &self.fought, self.lapsed, tick) {
            Some(target) => {
                self.lapsed = None;
                sim.add_buff(target, &BuffV1::timed(WAIT[side], ARM_T + 2));
                self.quarry = Some(Quarry { entity: target, who: team_lane(sim, target), picked: tick, armed: false,
                                            waited: 0 });
                self.next_pick = Some(tick + PICK_EVERY);
                let (hp, far) = cands.iter().find(|c| c.entity == target).map_or(((0, 0), 0.0), |c| (c.hp, dist(c.at, from)));
                say("pick", format!("{} HUNT PICK {} (hp {}/{}, {far:.0} from her, {} candidates)", head(sim, me),
                                    who(sim, target), hp.0, hp.1, cands.len()));
            }
            // nobody to name (all fought just now, hunted or dead): try again in a second
            None => self.next_pick = Some(tick + 60),
        }
    }
}

impl Hunt {
    /// 0.2.3 狼灵的野怪狩猎（两边野区都算，[`wolf_pool`]）。
    fn wolf_step(&mut self, sim: &mut StableSim<'_>, me: usize, team: usize, alive: bool) {
        let tick = sim.tick();
        let side = team.min(1);
        let next = *self.next_wolf.get_or_insert(WOLF_FIRST);
        if let Some(p) = self.wolf {
            let prey_alive = sim.get_entity(p.entity).is_some_and(|e| e.is_alive());
            if !prey_alive {
                let name = who(sim, p.entity);
                if p.hit.is_some_and(|h| h + WOLF_HIT_T >= tick) {
                    self.gain(sim, me, alive);
                    self.wolf_done += 1;
                    say("wolf_done", format!("{} WOLF DONE on {name}: a mark ({} wolf hunts this match{})", head(sim, me),
                                             self.wolf_done, if alive { "" } else { ", owed until she is back" }));
                } else {
                    say("wolf_lost", format!("{} WOLF LOST on {name}: it fell without her hit in the last {} s{}",
                                             head(sim, me), WOLF_HIT_T / 60,
                                             p.hit.map_or(String::new(), |h| format!(" (her last {} ticks before)", tick - h))));
                }
                sim.entity_remove_buff(p.entity, HUNTED[side]);
                self.wolf = None;
                self.next_wolf = Some(tick + WOLF_REST);
            } else if tick >= p.picked + WOLF_T {
                sim.entity_remove_buff(p.entity, HUNTED[side]);
                say("wolf_lapsed", format!("{} WOLF LAPSED on {} (alive after {} s)", head(sim, me), who(sim, p.entity),
                                           WOLF_T / 60));
                self.wolf = None;
                self.next_wolf = Some(tick + WOLF_REST);
            }
            return;
        }
        if tick < next {
            return;
        }
        let marks = self.kept.iter().filter(|b| b.name() == MARK).count() + self.owed;
        let beasts: Vec<Beast> = (0..sim.entity_count())
            .filter_map(|i| sim.entity_at(i))
            .filter(|e| e.is_alive() && e.is_targetable())
            .filter_map(|e| {
                let epic = match e.kind() {
                    Some(EntityKindV1::Jungle) => false,
                    Some(EntityKindV1::Epic | EntityKindV1::Serpen) => true,
                    _ => return None,
                };
                if epic && e.name().is_some_and(|n| n.contains("voidgrub")) {
                    return None;
                }
                Some(Beast { entity: e.id(), epic, max_hp: e.hp().1, at: (e.pos().0 as f64, e.pos().1 as f64) })
            })
            .collect();
        let pool = wolf_pool(&beasts, marks);
        if pool.is_empty() {
            self.next_wolf = Some(tick + WOLF_RETRY);
            return;
        }
        let target = pool[roll(sim.seed(), tick, me, pool.len())];
        sim.add_buff(target, &BuffV1::named(HUNTED[side]));
        self.wolf = Some(Prey { entity: target, picked: tick, hit: None });
        say("wolf_pick", format!("{} WOLF PICK {} ({} marks, {} in the pool of {} monsters)", head(sim, me), who(sim, target),
                                 marks, pool.len(), beasts.len()));
    }
}

impl StablePassive for Hunt {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
    }

    fn on_attack(&mut self, sim: &mut StableSim<'_>, _player: usize, me: usize, target: usize, _damage: &mut usize) {
        self.note_fight(sim, me, target);
        // 0.2.3：狼灵的野怪她打中过（6 秒内打过它、它倒下才算她的）
        let tick = sim.tick();
        if let Some(p) = self.wolf.as_mut().filter(|p| p.entity == target) {
            p.hit = Some(tick);
        }
    }

    fn on_damaged(&mut self, sim: &mut StableSim<'_>, _player: usize, me: usize, attacker: usize, _damage: usize) {
        self.note_fight(sim, me, attacker);
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _player: usize, me: usize) {
        let Some(e) = sim.get_entity(me) else { return };
        let (alive, team) = (e.is_alive(), e.team());
        if alive != self.was_alive {
            say("life", format!("{} {} with {} marks kept", head(sim, me), if alive { "ALIVE" } else { "DEAD" },
                                self.kept.iter().filter(|b| b.name() == MARK).count()));
            self.was_alive = alive;
        }
        self.keep(sim, me, alive);
        self.step(sim, me, team, alive);
        self.wolf_step(sim, me, team, alive);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(entity: usize, hp: usize, max: usize, x: f64) -> Candidate {
        Candidate { entity, hp: (hp, max), at: (x, 0.0) }
    }

    fn kill(tick: usize, killer: (usize, u32), victim_lane: u32, assists: &[u32]) -> KillLogV1 {
        let mut a = [0u32; 4];
        a[..assists.len()].copy_from_slice(assists);
        KillLogV1 { tick, killer_team: killer.0, killer_position: killer.1, killed_position: victim_lane,
                    assist_count: assists.len() as u32, assist_positions: a }
    }

    /// 0.2.3 (the user 11-29: 「千珏的印记是永远只会锁定一个人吗」, picked 「挑离她最近的，作罢的不连挑」).
    #[test]
    fn she_names_the_nearest_one_she_has_not_just_fought_or_hunted() {
        let me = (0.0, 0.0);
        let cands = [c(10, 900, 1000, 90_000.0), c(11, 300, 700, 30_000.0), c(12, 700, 700, 50_000.0),
                     c(13, 500, 1500, 200_000.0)];
        assert_eq!(pick(&cands, me, &[], &[], None, 1000), Some(11), "the nearest");
        assert_eq!(pick(&cands, me, &[(11, 5000)], &[], None, 1000), Some(12), "hunted: immune until 5000");
        assert_eq!(pick(&cands, me, &[(11, 900)], &[], None, 1000), Some(11), "the immunity ran out");
        assert_eq!(pick(&cands, me, &[], &[(11, 800)], None, 1000), Some(12), "fought 200 ticks ago");
        assert_eq!(pick(&cands, me, &[], &[(11, 1000 - COMBAT_T)], None, 1000), Some(11), "fought 6 s ago: fine again");
        assert_eq!(pick(&[], me, &[], &[], None, 1000), None);
        // the one whose hunt lapsed is skipped once - unless nobody else can be named
        assert_eq!(pick(&cands, me, &[], &[], Some(11), 1000), Some(12));
        assert_eq!(pick(&cands[1..2], me, &[], &[], Some(11), 1000), Some(11), "nobody else");
        // as near: the lower health share
        let tie = [c(20, 900, 1000, 40_000.0), c(21, 300, 1000, -40_000.0)];
        assert_eq!(pick(&tie, me, &[], &[], None, 1000), Some(21));
    }

    fn beast(entity: usize, epic: bool, max_hp: usize, x: f64) -> Beast {
        Beast { entity, epic, max_hp, at: (x, 0.0) }
    }

    /// 0.2.3: Wolf's prey by her marks - the big one of each camp, the top half from 4 marks, the epics from 8.
    #[test]
    fn wolf_hunts_the_big_monster_of_a_camp_and_epics_from_eight_marks() {
        // two camps (a big one and its two small ones; a lone one) and a drake
        let b = [beast(1, false, 1600, 0.0), beast(2, false, 400, 10_000.0), beast(3, false, 400, -10_000.0),
                 beast(4, false, 900, 300_000.0), beast(5, true, 5000, 600_000.0), beast(6, false, 1200, 500_000.0)];
        assert_eq!(wolf_pool(&b, 0), vec![1, 4, 6], "the biggest of each camp, no drake");
        assert_eq!(wolf_pool(&b, 3), vec![1, 4, 6]);
        assert_eq!(wolf_pool(&b, 4), vec![1, 6], "the top half by max health");
        assert_eq!(wolf_pool(&b, 7), vec![1, 6]);
        assert_eq!(wolf_pool(&b, 8), vec![5], "epics only");
        assert!(wolf_pool(&b[..4], 8).is_empty(), "no epic up: nothing to hunt");
        // twins of one camp: one of them
        let twins = [beast(7, false, 800, 0.0), beast(8, false, 800, 5_000.0)];
        assert_eq!(wolf_pool(&twins, 0), vec![7]);
        assert!(wolf_pool(&[], 0).is_empty());
    }

    #[test]
    fn the_wolfs_roll_is_the_matchs() {
        for n in 1..6 {
            assert!(roll(42, 10_380, 24, n) < n);
            assert_eq!(roll(42, 10_380, 24, n), roll(42, 10_380, 24, n), "the same in both presims");
        }
        let picks: std::collections::HashSet<usize> = (0..20).map(|k| roll(42, 10_380 + k * WOLF_REST, 24, 5)).collect();
        assert!(picks.len() > 1, "not always the same camp");
        assert_eq!((WOLF_FIRST, WOLF_T, WOLF_REST, WOLF_HIT_T), (10_380, 10_800, 2700, 360));
    }

    #[test]
    fn a_takedown_is_her_kill_or_her_assist_on_the_hunted_one() {
        let me = (0, 2);
        let victim = (1, 4);
        assert_eq!(takedown(&[kill(500, (0, 2), 4, &[])], victim, me, 100), Some(true), "her kill");
        assert_eq!(takedown(&[kill(500, (0, 3), 4, &[1, 2])], victim, me, 100), Some(true), "her assist");
        assert_eq!(takedown(&[kill(500, (0, 3), 4, &[1])], victim, me, 100), Some(false), "her team without her");
        assert_eq!(takedown(&[kill(500, (0, 3), 4, &[1, 0, 0, 0])], victim, me, 100), Some(false));
        assert_eq!(takedown(&[kill(500, (0, 2), 3, &[])], victim, me, 100), None, "somebody else died");
        assert_eq!(takedown(&[kill(50, (0, 2), 4, &[])], victim, me, 100), None, "before the pick");
        assert_eq!(takedown(&[kill(500, (1, 1), 4, &[])], victim, me, 100), None, "not killed by the other team: no record");
        // an older death of the same champion, then the one after the pick
        let log = [kill(50, (0, 3), 4, &[]), kill(400, (0, 1), 2, &[]), kill(500, (0, 3), 4, &[2])];
        assert_eq!(takedown(&log, victim, me, 100), Some(true));
    }

    #[test]
    fn params_come_from_the_copy() {
        assert_eq!(parse_params(r#"{"ap":2,"as":5,"show":60}"#), Params { attack_speed: 5, magic_power: 2, show: 60 });
        assert_eq!(parse_params("{}"), Params::default());
    }

    #[test]
    fn kept_marks_pair_by_their_numbers() {
        let mut m = BuffV1::named(MARK);
        m.attack_speed_mult = 4;
        let h = BuffV1::named(HAS);
        assert_eq!(missing(&[m, m, h], &[m]), vec![m, h]);
        assert!(missing(&[m], &[m, m]).is_empty());
    }

    #[test]
    fn the_timings_are_league_s() {
        assert_eq!((PICK_EVERY, ARM_T, IMMUNE_T, COMBAT_T), (4500, 480, 14400, 360));
        assert!(ARM_T < PICK_EVERY && FIRST_PICK < PICK_EVERY);
        assert_ne!(WAIT[0], WAIT[1]);
        assert_ne!(HUNTED[0], HUNTED[1]);
    }
}
