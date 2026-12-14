//! 亚当（`ragnarok_adam`）数据做不到的部分：神虚视自动反击和声音。数据（tools/kit/build_adam.py）的 `passive` 是这里的
//! `ragnarok_adam:voice`，参数 `p_cnt`（神虚视开启期间受敌方英雄攻击时自动反击的物理伤害比例%）从 params 读；
//! 神虚视的闪避和记录、模仿反击、超越时间之拳在数据里。
//!
//! 神虚视反击：开启神虚视（`ragnarok_adam_eye` 生效期间）被敌方英雄命中或攻击时（每 0.6 秒最多触发一次），
//! 立即以神虚视反击对方，造成 `p_cnt`% 攻击力物理伤害并刷新一次模仿记录（`ragnarok_adam_rec`）。
//!
//! 配音（齐藤壮马的原声，Codex 截的七句，用法照 Codex 的 audio/voice_cuts.json）：一局第一次和敌方英雄交手说一句
//! （与神交手的决意、自报姓名，偶尔是保护孩子那句）、杀了英雄、放超越时间之拳时偶尔喊一句全力出拳、复活时说最早的
//! 人类或大家认得我吗。每类有自己的冷却，任意两句之间至少隔一会儿。
//! 倒地：死的时候放 Codex 的倒地声（延迟在 sound_info 里，对上死亡动作第 6 帧着地）。
//!
//! 日志写在本包的 ragnarok.log 里（行首 `adam`）。

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use mod_api_stable::*;

const ID: &str = "ragnarok_adam";
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn vo(x: &str) -> String {
    format!("{ID}_{x}")
}

// 日志只记前面这些行，之后每一百行记一行
const LOG_FIRST: usize = 60;
const LOG_EVERY: usize = 100;
static LOGGED: AtomicUsize = AtomicUsize::new(0);

fn log(sim: &StableSim<'_>, msg: String) {
    let n = LOGGED.fetch_add(1, Ordering::Relaxed) + 1;
    if n <= LOG_FIRST || n % LOG_EVERY == 0 {
        crate::wlog(format!("adam [t={}] #{n} {msg}", sim.tick()));
    }
}

// ===================== 配音规则（单元测试用） =====================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    /// 一局里第一次和敌方英雄交手
    Start,
    /// 杀了敌方英雄
    Kill,
    /// 放了超越时间之拳（蓄势那一下）
    Ult,
    /// 复活回来
    Respawn,
}

pub const SECOND: usize = 60;
/// 任意两句之间至少隔这么久
pub const VOICE_GAP: usize = 8 * SECOND;

pub fn lines_of(cue: Cue) -> &'static [&'static str] {
    match cue {
        // 五份里一份是保护孩子那句（Codex 标的 intro_rare）
        Cue::Start => &["v_duel_resolve", "v_introduce", "v_duel_resolve", "v_introduce", "v_protect"],
        Cue::Kill => &["v_unfazed"],
        Cue::Ult => &["v_full_force"],
        Cue::Respawn => &["v_first_human", "v_recognized"],
    }
}

pub fn cue_cooldown(cue: Cue) -> usize {
    match cue {
        Cue::Start => usize::MAX,
        Cue::Kill => 25 * SECOND,
        Cue::Ult => 40 * SECOND,
        Cue::Respawn => 60 * SECOND,
    }
}

/// 放大招时喊不喊：冷却到了也只有三成多的时候开口（Codex 标的 signature_windup_rare）
pub const ULT_CHANCE: u64 = 35;

/// 一份模拟里的配音节奏：上一句的拍数、每类上次的拍数、每类轮到第几句。
#[derive(Clone, Debug, Default)]
pub struct Voice {
    last_any: Option<usize>,
    last: HashMap<&'static str, usize>,
    turn: HashMap<&'static str, usize>,
    started: bool,
}

impl Voice {
    fn key(cue: Cue) -> &'static str {
        match cue {
            Cue::Start => "start",
            Cue::Kill => "kill",
            Cue::Ult => "ult",
            Cue::Respawn => "respawn",
        }
    }

    /// 现在能不能说这一类，能就返回这次说哪句并记下来。交手那句一局只说一次，按拍数挑（同一局的几份模拟挑的一样），
    /// 别的按顺序轮。
    pub fn pick(&mut self, cue: Cue, tick: usize) -> Option<&'static str> {
        if cue == Cue::Start && self.started {
            return None;
        }
        if self.last_any.is_some_and(|t| tick < t + VOICE_GAP) {
            return None;
        }
        let k = Self::key(cue);
        if self.last.get(k).is_some_and(|&t| tick < t.saturating_add(cue_cooldown(cue))) {
            return None;
        }
        let lines = lines_of(cue);
        let line = if cue == Cue::Start {
            self.started = true;
            lines[tick % lines.len()]
        } else {
            let turn = self.turn.entry(k).or_insert(0);
            *turn += 1;
            lines[(*turn - 1) % lines.len()]
        };
        self.last.insert(k, tick);
        self.last_any = Some(tick);
        Some(line)
    }
}

// ===================== 神虚视反击参数（单元测试用） =====================

pub const EYE_BUFF: &str = "ragnarok_adam_eye";
pub const REC_BUFF: &str = "ragnarok_adam_rec";
/// 神虚视自动反击内置冷却（0.6 秒 = 36 拍）
pub const COUNTER_ICD: usize = 36;
/// 自动反击最大射程（游戏单位，覆盖中近距离交锋）
pub const COUNTER_RANGE: usize = 45_000;
/// 刷新记录的持续时间（5.5 秒 = 330 拍）
pub const REC_TICKS: usize = 330;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    /// 神虚视期间受击自动反击的攻击力百分比
    pub p_cnt: usize,
}

impl Default for Params {
    fn default() -> Self {
        Self { p_cnt: 65 }
    }
}

pub fn parse_params(json: &str) -> Params {
    let mut p = Params::default();
    for part in json.trim().trim_start_matches('{').trim_end_matches('}').split(',') {
        let mut kv = part.splitn(2, ':');
        let (Some(k), Some(v)) = (kv.next(), kv.next()) else { continue };
        let k = k.trim().trim_matches('"');
        let Ok(v) = v.trim().parse::<i64>() else { continue };
        let u = v.max(0) as usize;
        if k == "p_cnt" {
            p.p_cnt = u.min(300);
        }
    }
    p
}

pub fn counter_damage(attack: usize, p: &Params) -> usize {
    attack * p.p_cnt / 100
}

pub fn in_counter_range(a: (u64, u64), b: (u64, u64)) -> bool {
    let dx = (a.0 as f64) - (b.0 as f64);
    let dy = (a.1 as f64) - (b.1 as f64);
    dx * dx + dy * dy <= (COUNTER_RANGE as f64) * (COUNTER_RANGE as f64)
}

fn has_buff(e: &StableEntity<'_, '_>, name: &str) -> bool {
    e.any_buff(|b| b.name() == name)
}

fn rec_buff() -> BuffV1 {
    let mut b = BuffV1::named(REC_BUFF);
    b.duration_kind = BuffDurationV1::Time.code();
    b.duration_tick = REC_TICKS;
    b
}

// ===================== 游戏里 =====================

#[derive(Clone, Default)]
struct AdamVoice {
    p: Params,
    me: usize,
    was_alive: bool,
    lives: usize,
    /// 大招的冷却上一拍是多少，用来认出这一拍刚放了大招
    r_cd: usize,
    /// 上一次神虚视自动反击的拍数
    last_counter: Option<usize>,
    /// 防止反击伤害递归触发
    busy: bool,
    voice: Voice,
}

impl AdamVoice {
    fn say(&mut self, sim: &mut StableSim<'_>, cue: Cue) {
        let tick = sim.tick();
        let Some(line) = self.voice.pick(cue, tick) else { return };
        let me = self.me;
        sim.play_sfx(&vo(line), me, &InputTargetV1::target(me));
        log(sim, format!("VOICE #{me}: {cue:?} -> {line}"));
    }
}

impl StablePassive for AdamVoice {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn configure(&mut self, params_json: &str) {
        self.p = parse_params(params_json);
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, player: usize, me: usize) {
        // 复活是新的单位，死着的时候 on_update 不跑：先当成死的，下一拍活了就是新的一条命
        self.was_alive = false;
        self.me = me;
        self.last_counter = None;
        let team = sim.get_entity(me).map_or(0, |e| e.team());
        log(sim, format!("SPAWN #{me}: ragnarok.dll's Adam (player {player}, team {team}), {:?}", self.p));
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, rng: u64, player: usize, me: usize) {
        self.me = me;
        let Some(alive) = sim.get_entity(me).map(|e| e.is_alive()) else { return };
        if alive && !self.was_alive {
            self.lives += 1;
            if self.lives > 1 {
                self.say(sim, Cue::Respawn);
            }
        }
        self.was_alive = alive;
        if !alive {
            return;
        }
        // 大招的冷却从 0 跳上去就是刚放了
        let r_cd = sim.get_player(player).and_then(|p| p.cooldowns()).map_or(0, |c| c.3);
        let ult = r_cd > self.r_cd + 30;
        self.r_cd = r_cd;
        if ult && (rng % 100) < ULT_CHANCE {
            self.say(sim, Cue::Ult);
        }
    }

    fn on_attack(&mut self, sim: &mut StableSim<'_>, _: usize, me: usize, target: usize, _damage: &mut usize) {
        self.me = me;
        let Some(my_team) = sim.get_entity(me).map(|e| e.team()) else { return };
        let enemy_champion = sim.get_entity(target).is_some_and(|t| t.team() != my_team && t.is_champion());
        if enemy_champion {
            self.say(sim, Cue::Start);
        }
    }

    fn on_damaged(&mut self, sim: &mut StableSim<'_>, _: usize, me: usize, attacker: usize, _damage: usize) {
        if self.busy || self.p.p_cnt == 0 {
            return;
        }
        self.me = me;
        let now = sim.tick();
        if self.last_counter.is_some_and(|t| now < t + COUNTER_ICD) {
            return;
        }
        let Some((alive, my_team, my_pos, atk, eye_on)) = sim
            .get_entity(me)
            .map(|e| (e.is_alive(), e.team(), e.pos(), e.stat().attack, has_buff(&e, EYE_BUFF)))
        else {
            return;
        };
        if !alive || !eye_on {
            return;
        }
        let Some((t_alive, t_team, t_champ, t_pos)) = sim
            .get_entity(attacker)
            .map(|t| (t.is_alive(), t.team(), t.is_champion(), t.pos()))
        else {
            return;
        };
        if !t_alive || t_team == my_team || !t_champ || !in_counter_range(my_pos, t_pos) {
            return;
        }
        let dmg = counter_damage(atk, &self.p);
        if dmg == 0 {
            return;
        }
        self.last_counter = Some(now);
        let on = InputTargetV1::target(attacker);
        sim.play_view_effect(&vo("p_counter"), me, &on, 0, 0, 0);
        sim.play_sfx(&vo("e_hit"), me, &on);
        sim.add_buff(me, &rec_buff());
        self.busy = true;
        sim.deal_damage(me, attacker, dmg, 0, AttackTypeV1::Skill);
        self.busy = false;
        log(sim, format!("EYE COUNTER #{me} -> #{attacker}: {dmg} physical, refreshed rec"));
    }

    fn on_kill(&mut self, sim: &mut StableSim<'_>, _: usize, me: usize, victim: usize) {
        self.me = me;
        if sim.get_entity(victim).is_some_and(|v| v.is_champion()) {
            self.say(sim, Cue::Kill);
        }
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, _: usize) {
        self.was_alive = false;
        let me = self.me;
        sim.play_sfx(&vo("dead"), me, &InputTargetV1::target(me));
    }
}

// ===================== 注册 =====================

/// 亚当的被动，注册进本包的模块（lib.rs 的 init）。
pub fn register(host: &StableHost, module: &mut StableMod) {
    crate::wlog(format!("adam: {ID} v{VERSION} (Adam: voice lines, the fall) registered"));
    module.add_native_passive(format!("{ID}:voice"), AdamVoice::default());
    host.log(LogLevel::Info, "ragnarok.dll: Adam (voice lines).");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_line_once_a_match_sometimes_the_rare_one() {
        let mut v = Voice::default();
        assert_eq!(v.pick(Cue::Start, 300), Some("v_duel_resolve"));
        assert_eq!(v.pick(Cue::Start, 300 + 600 * SECOND), None);
        let mut w = Voice::default();
        assert_eq!(w.pick(Cue::Start, 304), Some("v_protect"));
        let mut x = Voice::default();
        assert_eq!(x.pick(Cue::Start, 301), Some("v_introduce"));
    }

    #[test]
    fn lines_keep_their_distance() {
        let mut v = Voice::default();
        assert_eq!(v.pick(Cue::Kill, 1000), Some("v_unfazed"));
        // 刚说完，别的也不说
        assert_eq!(v.pick(Cue::Ult, 1000 + VOICE_GAP - 1), None);
        assert_eq!(v.pick(Cue::Ult, 1000 + VOICE_GAP), Some("v_full_force"));
        // 杀人那句有自己的冷却
        assert_eq!(v.pick(Cue::Kill, 1000 + 25 * SECOND - 1), None);
        assert_eq!(v.pick(Cue::Kill, 1000 + 25 * SECOND), Some("v_unfazed"));
        // 复活两句轮着说
        let mut r = Voice::default();
        let said: Vec<_> = (0..3).map(|i| r.pick(Cue::Respawn, i * 61 * SECOND)).collect();
        assert_eq!(said, [Some("v_first_human"), Some("v_recognized"), Some("v_first_human")]);
    }

    /// Codex 的七句都用上，每句只在一类里。
    #[test]
    fn every_line_is_one_of_codexs_seven() {
        let seven = ["introduce", "recognized", "first_human", "duel_resolve", "unfazed", "full_force", "protect"];
        let mut used: Vec<&str> = Vec::new();
        for cue in [Cue::Start, Cue::Kill, Cue::Ult, Cue::Respawn] {
            for line in lines_of(cue) {
                let clip = line.trim_start_matches("v_");
                assert!(seven.contains(&clip), "{line}");
                if !used.contains(&clip) {
                    used.push(clip);
                }
            }
        }
        used.sort();
        let mut all = seven.to_vec();
        all.sort();
        assert_eq!(used, all);
    }

    #[test]
    fn eyes_of_the_lord_counter_params_and_math() {
        let p = parse_params(r#"{"p_cnt": 65}"#);
        assert_eq!(p, Params::default());
        assert_eq!(parse_params("{}"), Params::default());
        assert_eq!(parse_params(r#"{"p_cnt": 999}"#).p_cnt, 300);
        assert_eq!(counter_damage(120, &p), 78);
        assert!(in_counter_range((0, 0), (45_000, 0)));
        assert!(!in_counter_range((0, 0), (45_001, 0)));
    }
}
