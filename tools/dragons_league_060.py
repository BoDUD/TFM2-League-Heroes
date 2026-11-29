"""英雄联盟大小龙 0.6.0 第三步（lib.rs）：峡谷上的龙魂、远古龙之力、纳什男爵之手照英雄联盟；小龙的打法（起飞、龙息、海克斯科技
亚龙的连锁闪电、炼金科技亚龙的攻速、远古龙之怒）。用户 2026-11-29：「按推荐都做」。一次性脚本，每处替换核对次数。
    python -I -X utf8 tools/dragons_league_060.py
"""
import pathlib
import sys

SRC = pathlib.Path(__file__).resolve().parents[1] / "addons" / "league_dragons" / "src"
path = SRC / "lib.rs"
t = path.read_text(encoding="utf-8")


def rep(old, new, n=1):
    global t
    c = t.count(old)
    if c != n:
        sys.exit(f"lib.rs: {old[:80]!r} found {c}, want {n}")
    t = t.replace(old, new)


# ---- 开头的说明
rep('''//!   身边 140000 以内的己方小兵受到的伤害 -40%、攻击力 +30%（游戏自己给兵线的大龙 buff 照旧）。
''', '''//!   身边 140000 以内的己方小兵受到的伤害 -40%、攻击力 +30%（游戏自己给兵线的大龙 buff 照旧）。
//! - **召唤师峡谷上照英雄联盟**（0.6.0）：Rin 的大地图一局和英雄联盟一样长，上面这些数换成英雄联盟的原数值（[`rules::LEAGUE`]）：
//!   每层炼狱 3%、山脉 5%、海洋 2%、云端脱战移速 5%、海克斯科技攻速 5% 和技能急速 5、炼金科技韧性 6%；龙魂照维基；远古龙之力
//!   150 秒（点燃三下 25–75 真实伤害，低于 20% 后 0.5 秒斩），纳什男爵之手 180 秒（+12–48 攻击力、+20–80 法强，按拿下时的分钟）。
//! - **小龙的打法**（0.6.0，[`Sim::drake_fight`]）：开打时起飞推开身边的人；龙息（每下普攻多打目标当前生命 5%、30% 护甲穿透）；
//!   海克斯科技亚龙每第 4 下连锁闪电减速；炼金科技亚龙越残血攻速越快（最多 +200%）；远古龙之怒（元素亚龙受到屠龙者的伤害每层
//!   -15%，最多 -60%）。settings.ini 的 drake_fighting = 0 关掉。
''')

# ---- 每个玩家多记的
rep('''    /// 云端脱战：上次看的统计 `deal`（跟着玩家）。
    calm_deal: Option<u64>,
}''', '''    /// 云端脱战：上次看的统计 `deal`（跟着玩家）。
    calm_deal: Option<u64>,
    /// 第一次看见他的英雄时的攻击力、最大生命（跟着玩家）：峡谷上的龙魂照英雄联盟按「额外」的算，就是比这多出来的。
    start: Option<(usize, usize)>,
    /// 云端龙魂放大招的移速下次能有的 tick（峡谷 30 秒一次；跟着玩家）。
    haste_at: usize,
}''')
rep('''                self.pls[i] = Pl { ent: Some(ent), alive, last_hurt: now, nat_told: old.nat_told, cd: old.cd, deal: old.deal,
                                   calm_deal: old.calm_deal,
                                   ..Pl::default() };''', '''                let start = old.start.or_else(|| sim.get_entity(ent).map(|e| (e.stat().attack, e.hp().1)));
                self.pls[i] = Pl { ent: Some(ent), alive, last_hurt: now, nat_told: old.nat_told, cd: old.cd, deal: old.deal,
                                   calm_deal: old.calm_deal, start, haste_at: old.haste_at,
                                   ..Pl::default() };''')

# ---- 远古龙之力 / 纳什男爵之手、点燃
rep('''    executes: u32,
    boosted: usize,
    scans: u32,
}''', '''    executes: u32,
    boosted: usize,
    scans: u32,
    /// 峡谷上纳什男爵之手的攻击力、法强（拿下时按分钟定下，之后不变）。
    flat: Option<(i32, i32)>,
}''')
rep('''    next: usize,
    left: u8,
    per: usize,
}''', '''    next: usize,
    /// 每几 tick 一下。
    every: usize,
    left: u8,
    per: usize,
}''')

# ---- 小龙打架的样子、等着处决的
rep('''/// 一份模拟里的大小龙。
struct Sim {''', '''/// 活着的小龙在打架：开打的 tick（满血后第一次掉血）、按它的攻速数到第几下、它身上挂着的龙息 / 炼金科技攻速 / 远古龙之怒。
#[derive(Clone, Copy, Debug, Default)]
struct Fight {
    ent: usize,
    on: bool,
    start: usize,
    attacks: u32,
    breath: usize,
    chem: i32,
    raged: bool,
    grudge: usize,
}

/// 小龙身边的一个英雄（离它的距离²、座位、实体、位置、生命）。
#[derive(Clone, Copy, Debug)]
struct Near {
    d: u64,
    seat: usize,
    ent: usize,
    pos: (u64, u64),
    hp: usize,
    max: usize,
}

/// 等着被处决的（峡谷：生命低于 20% 后 0.5 秒）：着火的座位和实体、点火的座位和实体、到哪个 tick。
#[derive(Clone, Copy, Debug)]
struct Doom {
    victim: usize,
    vent: usize,
    holder: usize,
    hent: usize,
    at: usize,
}

/// 一份模拟里的大小龙。
struct Sim {''')
rep('''    /// 这一场的地图（读阵容那一 tick 认的：塔和水晶在原版地图外就是峡谷）。
    map: Map,
}''', '''    /// 这一场的地图（读阵容那一 tick 认的：塔和水晶在原版地图外就是峡谷）。
    map: Map,
    /// 活着的小龙在打架的样子（[`Self::drake_fight`]）。
    fight: Option<Fight>,
    /// 等着处决的（[`rules::execute_delay`]）。
    doom: Vec<Doom>,
    // ---- END 的统计：小龙起飞几次、海克斯科技亚龙的连锁闪电几次
    flights: usize,
    chains: usize,
}''')
rep('''            map: Map::Native,
        }
    }''', '''            map: Map::Native,
            fight: None,
            doom: Vec::new(),
            flights: 0,
            chains: 0,
        }
    }''')
rep('''    fn tune(&self) -> &'static rules::Tuning {
        rules::tuning(self.map == Map::Rift)
    }''', '''    fn tune(&self) -> &'static rules::Tuning {
        rules::tuning(self.rift())
    }

    /// 这一场在 Rin 的召唤师峡谷上。
    fn rift(&self) -> bool {
        self.map == Map::Rift
    }

    /// 龙魂算数用的 (攻击力, 法强, 生命)：峡谷上照英雄联盟用额外的（比第一次看见他时多出来的攻击力、最大生命），别的地图用全部
    /// 的攻击力和最大生命。
    fn power(&self, sim: &StableSim<'_>, seat: usize, ent: usize, max: usize) -> (usize, usize, usize) {
        let (ad, ap) = ad_ap(sim, ent);
        if !self.tune().league {
            return (ad, ap, max);
        }
        let (ad0, max0) = self.pls[seat].start.unwrap_or((ad, max));
        (ad.saturating_sub(ad0), ap, max.saturating_sub(max0))
    }''')
rep('''            self.keep(sim, now, screen);
            self.ocean(sim, now);''', '''            self.keep(sim, now, screen);
            self.drake_fight(sim, now, screen);
            self.ocean(sim, now);''')

# ---- 持续时间按地图；纳什男爵之手的攻击力法强
rep('''holders.join(", "), now + settings::elder_t()));''', '''holders.join(", "), now + settings::elder_t(self.rift())));''')
rep('''                let lanes = self.start_hold(sim, now, false, team);
                let holders = self.holder_names(false, team);
                say(screen.is_some(), "baron", format!("{} BARON ON sim #{} {} took Baron Nashor (by {how}{late}): Hand of Baron on [{}] until t={} (minions within {} of them stronger)",
                                                       head(sim), self.no, side(team), holders.join(", "), now + settings::baron_t(), rules::MINION_R));''',
    '''                let lanes = self.start_hold(sim, now, false, team);
                let holders = self.holder_names(false, team);
                let flat = self.baron[team].as_ref().and_then(|h| h.flat)
                    .map_or_else(|| format!("+{}% AD and AP", rules::BARON_PCT), |(a, p)| format!("+{a} AD +{p} AP"));
                say(screen.is_some(), "baron", format!("{} BARON ON sim #{} {} took Baron Nashor (by {how}{late}): Hand of Baron ({flat}) on [{}] until t={} (minions within {} of them stronger)",
                                                       head(sim), self.no, side(team), holders.join(", "), now + settings::baron_t(self.rift()), rules::MINION_R));''')
rep('''        let t = if elder { settings::elder_t() } else { settings::baron_t() };
        let hold = Hold { team, start: now, until: now + t, holders, executes: 0, boosted: 0, scans: 0 };''',
    '''        let t = if elder { settings::elder_t(self.rift()) } else { settings::baron_t(self.rift()) };
        let flat = if elder { None } else { rules::baron_flat(self.tune(), now) };
        let hold = Hold { team, start: now, until: now + t, holders, executes: 0, boosted: 0, scans: 0, flat };''')
rep('''            let hold = Hold { team: h.team, start: now, until: h.until, holders, executes: 0, boosted: 0, scans: 0 };''',
    '''            // 纳什男爵之手的攻击力法强按拿下时的分钟：状态记录里没有拿下的 tick，按结束的 tick 往回推
            let flat = if elder { None } else {
                rules::baron_flat(self.tune(), h.until.saturating_sub(settings::baron_t(self.rift())))
            };
            let hold = Hold { team: h.team, start: now, until: h.until, holders, executes: 0, boosted: 0, scans: 0, flat };''')
rep('''        if let Some(until) = self.holding(false, seat, ent, now) {
            want.push(rules::baron_buff(until - now));
        }''', '''        if let Some(until) = self.holding(false, seat, ent, now) {
            let flat = self.baron[team].as_ref().and_then(|h| h.flat);
            want.push(rules::baron_buff_for(until - now, flat));
        }''')

# ---- 云端脱战：状态重建后英雄身上可能还挂着上一份的
rep('''            let Some(now_hp) = sim.get_entity(ent).filter(|e| e.is_alive()).map(|e| e.hp().0 + e.shield()) else { continue };
            let deal = sim.get_player(self.seats[i].player).and_then(|p| p.statistics_json("deal")).as_deref().and_then(parse_num);''',
    '''            let Some(now_hp) = sim.get_entity(ent).filter(|e| e.is_alive()).map(|e| e.hp().0 + e.shield()) else { continue };
            // 这条命第一次看：状态重建过的话身上可能还挂着上一份的脱战移速，先拿掉
            if self.pls[i].calm_hp.is_none() && buffs_on(sim, ent).iter().any(|b| b.name() == rules::CLOUD_CALM) {
                sim.entity_remove_buff(ent, rules::CLOUD_CALM);
            }
            let deal = sim.get_player(self.seats[i].player).and_then(|p| p.statistics_json("deal")).as_deref().and_then(parse_num);''')

# ---- 龙魂按地图
rep('''                        let (ad, ap) = ad_ap(sim, l.ent);
                        let want = rules::mountain_soul_shield(ad, ap, l.max);''',
    '''                        let (ad, ap, hp) = self.power(sim, i, l.ent, l.max);
                        let want = rules::mountain_soul(self.tune(), ad, ap, hp);''')
rep('''                            sim.add_buff(l.ent, &rules::chem_low_buff());''',
    '''                            sim.add_buff(l.ent, &rules::chem_low_buff_for(self.tune()));''')
rep('''                        if u > prev + rules::ULT_JUMP {
                            sim.entity_remove_buff(l.ent, rules::CLOUD_HASTE);
                            sim.add_buff(l.ent, &rules::cloud_haste());
                            self.procs[3] += 1;
                            self.proc_say(screen, format!("{} PROC cloud soul {}: ultimate cast - +{}% move speed for 6 s",
                                                                  head(sim), self.who(i), rules::CLOUD_HASTE_MS));''',
    '''                        if u > prev + rules::ULT_JUMP && now >= self.pls[i].haste_at {
                            let t = self.tune();
                            self.pls[i].haste_at = now + rules::cloud_haste_cd(t);
                            sim.entity_remove_buff(l.ent, rules::CLOUD_HASTE);
                            sim.add_buff(l.ent, &rules::cloud_haste_for(t));
                            self.procs[3] += 1;
                            self.proc_say(screen, format!("{} PROC cloud soul {}: ultimate cast - +{}% move speed for 6 s",
                                                                  head(sim), self.who(i), rules::cloud_haste_ms(t)));''')
rep('''        self.pls[h].cd[0] = now + rules::INFERNAL_SOUL_CD;
        let (ad, ap) = ad_ap(sim, looks[h].ent);
        let amount = rules::infernal_soul_damage(ad, ap);''', '''        self.pls[h].cd[0] = now + rules::INFERNAL_SOUL_CD;
        let (ad, ap, hp) = self.power(sim, h, looks[h].ent, looks[h].max);
        let amount = rules::infernal_soul(self.tune(), ad, ap, hp);''')
rep('''        let (ad, ap) = ad_ap(sim, looks[h].ent);
        let total = rules::ocean_soul_heal(ad, ap, looks[h].max);''', '''        let (ad, ap, hp) = self.power(sim, h, looks[h].ent, looks[h].max);
        let total = rules::ocean_soul(self.tune(), ad, ap, hp);''')
rep('''        self.pls[h].cd[2] = now + rules::HEXTECH_SOUL_CD;
        let (ad, ap) = ad_ap(sim, looks[h].ent);
        let amount = rules::hextech_soul_damage(ad, ap);''', '''        let t = self.tune();
        self.pls[h].cd[2] = now + rules::hextech_soul_cd(t);
        let (ad, ap) = ad_ap(sim, looks[h].ent);
        let level = sim.get_entity(looks[h].ent).map_or(1, |e| e.level());
        let (amount, kind) = rules::hextech_soul_hit(t, ad, ap, level);''')
rep('''        for &x in &chain {
            sim.deal_damage_typed(looks[h].ent, looks[x].ent, amount, DamageTypeV1::Ap, AttackTypeV1::Skill);
            if sim.entity_stack_buff(looks[x].ent, &rules::hex_slow(), 1, true) == 0 {
                sim.entity_remove_buff(looks[x].ent, rules::HEX_SLOW);
                sim.add_buff(looks[x].ent, &rules::hex_slow());
            }
        }''', '''        for &x in &chain {
            sim.deal_damage_typed(looks[h].ent, looks[x].ent, amount, kind, AttackTypeV1::Skill);
            if t.league {
                timed_on(sim, looks[x].ent, &rules::decaying_slow(rules::HEX_SOUL_SLOW_NAME, rules::HEX_SOUL_SLOW, rules::SLOW_DECAY_T));
            } else {
                timed_on(sim, looks[x].ent, &[rules::hex_slow()]);
            }
        }''')
rep('''        self.proc_say(screen, format!("{} PROC hextech soul {}: lightning {amount} magic damage and a slow on [{}]",
                                              head(sim), self.who(h), names.join(", ")));''',
    '''        self.proc_say(screen, format!("{} PROC hextech soul {}: lightning {amount} {} damage and a slow on [{}]",
                                              head(sim), self.who(h), if t.league { "true" } else { "magic" }, names.join(", ")));''')

# ---- 远古龙之力：点燃按地图，峡谷上处决等 0.5 秒
rep('''        let (ad, _) = ad_ap(sim, looks[h].ent);
        let per = (rules::burn_total(ad) / rules::BURN_PULSES as usize).max(1);''', '''        let (ad, _) = ad_ap(sim, looks[h].ent);
        let t = self.tune();
        let (per, first, every, pulses) = rules::burn_plan(t, ad, now);''')
rep('''        self.burns.retain(|b| b.vent != looks[v].ent);
        self.burns.push(Burn { victim: v, vent: looks[v].ent, holder: h, hent: looks[h].ent, next: now + rules::BURN_EVERY,
                               left: rules::BURN_PULSES, per });
        if sim.entity_stack_buff(looks[v].ent, &BuffV1::timed(rules::BURN, rules::BURN_T), 1, true) == 0 {
            sim.entity_remove_buff(looks[v].ent, rules::BURN);
            sim.add_buff(looks[v].ent, &BuffV1::timed(rules::BURN, rules::BURN_T));
        }
        if rules::executable(looks[v].hp, looks[v].max) {
            self.execute(sim, h, v, looks, now, screen);
        }''', '''        // 峡谷上照英雄联盟：再打到只是续上时长，每秒一下的节奏不变（不然一直打就一直 0.25 秒一下）
        let old = self.burns.iter().find(|b| b.vent == looks[v].ent).map(|b| b.next);
        self.burns.retain(|b| b.vent != looks[v].ent);
        let next = match old {
            Some(n) if t.league => n,
            _ => now + first,
        };
        self.burns.push(Burn { victim: v, vent: looks[v].ent, holder: h, hent: looks[h].ent, next, every, left: pulses, per });
        timed_on(sim, looks[v].ent, &[BuffV1::timed(rules::BURN, rules::burn_t(t))]);
        if rules::executable(looks[v].hp, looks[v].max) {
            self.doom_or_execute(sim, h, looks[h].ent, v, looks, now, screen);
        }''')
rep('''        self.executed.retain(|&(_, t)| now < t + 60);''', '''        let again = rules::execute_again(self.tune());
        self.executed.retain(|&(_, t)| now < t + again);
        self.dooms_due(sim, looks, now, screen);''')
rep('''                b.left -= 1;
                b.next += rules::BURN_EVERY;''', '''                b.left -= 1;
                b.next += b.every;''')
rep('''            if self.holding(true, b.holder, b.hent, now).is_some() && rules::executable(v.hp, v.max) {
                self.execute(sim, b.holder, b.victim, looks, now, screen);
            }''', '''            if self.holding(true, b.holder, b.hent, now).is_some() && rules::executable(v.hp, v.max) {
                self.doom_or_execute(sim, b.holder, b.hent, b.victim, looks, now, screen);
            }''')
rep('''        if self.soul.is_none() && !elder_on && self.burns.is_empty() {
            return;
        }''', '''        if self.soul.is_none() && !elder_on && self.burns.is_empty() && self.doom.is_empty() {
            return;
        }''')
rep('''    fn execute(&mut self, sim: &mut StableSim<'_>, h: usize, v: usize, looks: &[Look], now: usize, screen: Option<(u64, u64)>) {
        let (hent, vent) = (looks[h].ent, looks[v].ent);''', '''    /// 着火的英雄生命低于 20%：峡谷上 0.5 秒后斩（记进 `doom`，同一个人只记一次），别的地图当下就斩。
    #[allow(clippy::too_many_arguments)]
    fn doom_or_execute(&mut self, sim: &mut StableSim<'_>, h: usize, hent: usize, v: usize, looks: &[Look], now: usize,
                       screen: Option<(u64, u64)>) {
        let delay = rules::execute_delay(self.tune());
        if delay == 0 {
            self.execute(sim, h, hent, v, looks, now, screen);
            return;
        }
        let vent = looks[v].ent;
        if self.doom.iter().any(|d| d.vent == vent) || self.executed.iter().any(|e| e.0 == vent) {
            return;
        }
        self.doom.push(Doom { victim: v, vent, holder: h, hent, at: now + delay });
    }

    /// 到点的处决：他还活着（还是那条命）就斩，这 0.5 秒里回到 20% 以上也照斩（英雄联盟定下来就不会落空，无敌、不死的除外）。
    fn dooms_due(&mut self, sim: &mut StableSim<'_>, looks: &[Look], now: usize, screen: Option<(u64, u64)>) {
        if self.doom.is_empty() {
            return;
        }
        let (due, wait): (Vec<Doom>, Vec<Doom>) = std::mem::take(&mut self.doom).into_iter().partition(|d| now >= d.at);
        self.doom = wait;
        for d in due {
            if looks.get(d.victim).is_some_and(|l| l.alive && l.ent == d.vent) {
                self.execute(sim, d.holder, d.hent, d.victim, looks, now, screen);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn execute(&mut self, sim: &mut StableSim<'_>, h: usize, hent: usize, v: usize, looks: &[Look], now: usize,
               screen: Option<(u64, u64)>) {
        let vent = looks[v].ent;''')

# ---- 纳什男爵之手的小兵：峡谷上按分钟
rep('''            for &m in &minions {
                if sim.entity_stack_buff(m, &rules::minion_boost(), 1, true) == 0 {
                    sim.entity_remove_buff(m, rules::MINION_BOOST);
                    sim.add_buff(m, &rules::minion_boost());
                }
            }''', '''            let boost = rules::minion_boost_for(self.tune(), now);
            for &m in &minions {
                if sim.entity_stack_buff(m, &boost, 1, true) == 0 {
                    sim.entity_remove_buff(m, rules::MINION_BOOST);
                    sim.add_buff(m, &boost);
                }
            }''')

# ---- 小龙的打法（放在海洋亚龙前面）
rep('''    // ---------- 海洋亚龙 ----------
''', '''    // ---------- 小龙的打法（英雄联盟的规矩） ----------

    /// 每 `FIGHT_EVERY` tick 看一次活着的小龙：满血后第一次掉血、身边有英雄就是开打（起飞，把身边的人推开）；打着的时候按它的
    /// 攻速数它打了几下（海克斯科技亚龙第 4 下连锁闪电）；龙息照它追着的人（离它最近的）现在的生命换；炼金科技亚龙按损失的生命
    /// 加攻速；元素亚龙按身边两队的人数和屠龙者层数减伤（远古龙之怒）。回满血就算打完了。
    fn drake_fight(&mut self, sim: &mut StableSim<'_>, now: usize, screen: Option<(u64, u64)>) {
        if !settings::fighting_on() {
            return;
        }
        let Some(Alive { ent, element: Some(element), .. }) = self.serpen else {
            self.fight = None;
            return;
        };
        if now % rules::FIGHT_EVERY != 0 {
            return;
        }
        let Some(d) = sim.get_entity(ent).filter(|e| e.is_alive()) else { return };
        let ((hp, max), at, every, attack) = (d.hp(), d.pos(), d.attack_interval(), d.stat().attack);
        let mut f = match self.fight {
            Some(f) if f.ent == ent => f,
            _ => Fight { ent, ..Fight::default() },
        };
        let mut near: Vec<Near> = Vec::new();
        for i in 0..self.seats.len() {
            let Some(c) = self.pls[i].ent.filter(|_| self.pls[i].alive) else { continue };
            let Some(e) = sim.get_entity(c).filter(|e| e.is_alive()) else { continue };
            let ((chp, cmax), pos) = (e.hp(), e.pos());
            near.push(Near { d: d2(pos, at), seat: i, ent: c, pos, hp: chp, max: cmax });
        }
        near.sort_by_key(|n| (n.d, n.seat));
        let target = near.first().copied().filter(|n| n.d <= rules::DRAKE_REACH * rules::DRAKE_REACH);
        if !f.on && hp < max && target.is_some() {
            // 开打：起飞，身边的人往外推，越近推得越远
            (f.on, f.start, f.attacks) = (true, now, 0);
            let mut pushed = Vec::new();
            for n in near.iter().filter(|n| n.d <= rules::FLIGHT_R * rules::FLIGHT_R) {
                let push = rules::flight_push((n.d as f64).sqrt() as u64) as usize;
                if sim.entity_knockback(ent, n.ent, (push / rules::FLIGHT_T).max(1), rules::FLIGHT_T) {
                    pushed.push(format!("{} {push}", self.who(n.seat)));
                }
            }
            self.flights += 1;
            show(screen, now, fx::Kind::CloudGust, at, Vec::new());
            say(screen.is_some(), "flight", format!("{} FLIGHT sim #{} {} #{ent} takes flight at {hp}/{max}: pushed [{}]",
                                                    head(sim), self.no, element.key(), pushed.join(", ")));
        } else if f.on && hp >= max {
            // 回满血：打完了（被拉脱了也算）
            f.on = false;
        }
        if f.on {
            let every = if every == 0 { 60 } else { every };
            let n = ((now - f.start) / every) as u32;
            while f.attacks < n {
                f.attacks += 1;
                if element == Element::Hextech && f.attacks % rules::HEXDRAKE_EVERY == 0 {
                    if let Some(t) = target {
                        self.hexdrake_chain(sim, ent, at, attack, t, &near, now, screen);
                    }
                }
            }
        }
        // 龙息：目标当前生命的 5% 换成游戏的最大生命百分比
        if let Some(t) = target {
            let want = rules::breath_now(element, t.hp, t.max);
            if want != f.breath {
                sim.entity_remove_buff(ent, rules::BREATH);
                if want > 0 {
                    sim.add_buff(ent, &rules::breath_buff(want));
                }
                f.breath = want;
            }
        }
        if element == Element::Chemtech {
            let want = rules::chemdrake_as(hp, max);
            if want != f.chem {
                sim.entity_remove_buff(ent, rules::CHEMDRAKE_AS);
                if want > 0 {
                    sim.add_buff(ent, &rules::chemdrake_buff(want));
                }
                if want >= 100 && !f.raged {
                    f.raged = true;
                    show(screen, now, fx::Kind::ChemRage, at, Vec::new());
                    say(screen.is_some(), "chemdrake", format!("{} CHEMDRAKE sim #{} #{ent} at {hp}/{max}: +{want}% attack speed",
                                                               head(sim), self.no));
                }
                f.chem = want;
            }
        }
        if element != Element::Elder {
            let mut by_team = [0usize; 2];
            for n in near.iter().filter(|n| n.d <= rules::GRUDGE_R * rules::GRUDGE_R) {
                by_team[self.seats[n.seat].team.min(1)] += 1;
            }
            let stacks = [self.stacks[0].iter().sum::<u8>(), self.stacks[1].iter().sum::<u8>()];
            let want = rules::grudge(by_team, stacks);
            if want != f.grudge {
                sim.entity_remove_buff(ent, rules::GRUDGE);
                if want > 0 {
                    sim.add_buff(ent, &rules::grudge_buff(want));
                }
                if f.grudge == 0 {
                    say(screen.is_some(), "grudge", format!("{} GRUDGE sim #{} {} #{ent}: -{want}% damage taken (near blue {} red {}, drakes {stacks:?})",
                                                            head(sim), self.no, element.key(), by_team[0], by_team[1]));
                }
                f.grudge = want;
            }
        }
        self.fight = Some(f);
    }

    /// 海克斯科技亚龙的第 4 下：追着的人和他身边最近的两个吃连锁闪电（后两个吃一下它的攻击力），每个都减速 40%、2 秒里减完。
    #[allow(clippy::too_many_arguments)]
    fn hexdrake_chain(&mut self, sim: &mut StableSim<'_>, ent: usize, at: (u64, u64), attack: usize, first: Near, near: &[Near],
                      now: usize, screen: Option<(u64, u64)>) {
        let mut others: Vec<(u64, Near)> = near.iter()
            .filter(|n| n.seat != first.seat)
            .map(|n| (d2(n.pos, first.pos), *n))
            .filter(|&(d, _)| d <= rules::HEXDRAKE_R * rules::HEXDRAKE_R)
            .collect();
        others.sort_by_key(|o| (o.0, o.1.seat));
        let struck: Vec<Near> = std::iter::once(first).chain(others.into_iter().map(|o| o.1)).take(rules::HEXDRAKE_TARGETS).collect();
        let slow = rules::decaying_slow(rules::HEXDRAKE_SLOW_NAME, rules::HEXDRAKE_SLOW, rules::SLOW_DECAY_T);
        for (k, s) in struck.iter().enumerate() {
            if k > 0 {
                sim.deal_damage_typed(ent, s.ent, attack, DamageTypeV1::Ad, AttackTypeV1::Skill);
            }
            timed_on(sim, s.ent, &slow);
        }
        self.chains += 1;
        let names: Vec<String> = struck.iter().map(|s| self.who(s.seat)).collect();
        say(screen.is_some(), "hexdrake", format!("{} HEXDRAKE sim #{} #{ent} 4th attack: chain lightning ({attack} to the others) and a 40% slow on [{}]",
                                                  head(sim), self.no, names.join(", ")));
        show(screen, now, fx::Kind::HexBolt, at, struck.iter().map(|s| s.pos).collect());
    }

    // ---------- 海洋亚龙 ----------
''')

# ---- 挂（或续上）定时 buff 的小工具
rep('''/// 这个玩家现在的英雄（死了还没复活时是他的尸体）：(实体, 活着没有)。''', '''/// 挂上（或续上）几个定时 buff：已经有同名的就重新计时，没有就挂上。
fn timed_on(sim: &mut StableSim<'_>, ent: usize, parts: &[BuffV1]) {
    for b in parts {
        if sim.entity_stack_buff(ent, b, 1, true) == 0 {
            sim.entity_remove_buff(ent, b.name());
            sim.add_buff(ent, b);
        }
    }
}

/// 这个玩家现在的英雄（死了还没复活时是他的尸体）：(实体, 活着没有)。''')

# ---- END 一行多写小龙打架和用的哪套数
rep('''stats {:?} / hits by {:?}",''', '''stats {:?} / hits by {:?}; drake fights: flights {} hextech chains {}; {}",''')
rep('''            self.terrain.slowed, self.terrain.fire_steps, self.terrain.fired, self.stats, self.deal_way));''',
    '''            self.terrain.slowed, self.terrain.fire_steps, self.terrain.fired, self.stats, self.deal_way, self.flights, self.chains,
            if self.tune().league { "League's numbers (the Rift)" } else { "the boosted numbers" }));''')

path.write_text(t, encoding="utf-8")
print("lib.rs ok")
