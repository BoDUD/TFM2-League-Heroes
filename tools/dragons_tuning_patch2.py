"""英雄联盟大小龙 0.6.0 第二步：云端脱战移速（峡谷）、Sim::tune、画面文字跟着屏幕那一场的地图。
    python -I -X utf8 tools/dragons_tuning_patch2.py
"""
import pathlib
import sys

SRC = pathlib.Path(__file__).resolve().parents[1] / "addons" / "league_dragons" / "src"


def edit(rel, pairs):
    path = SRC / rel
    text = path.read_text(encoding="utf-8")
    for old, new, n in pairs:
        found = text.count(old)
        if found != n:
            sys.exit(f"{rel}: 「{old[:70]}」 找到 {found} 处，应该 {n} 处")
        text = text.replace(old, new)
    path.write_text(text, encoding="utf-8")
    print(f"{rel}: {len(pairs)} 处")


if "fn cloud_calm(" not in (SRC / "lib.rs").read_text(encoding="utf-8"):
  edit("lib.rs", [
    # 每个玩家多记的：云端脱战
    ('''    /// 统计 `deal` 上次读到的数和那个 tick（跟着玩家，不跟着命）。
    deal: Option<(u64, usize)>,
}''', '''    /// 统计 `deal` 上次读到的数和那个 tick（跟着玩家，不跟着命）。
    deal: Option<(u64, usize)>,
    // * 云端脱战（峡谷）：上次看的生命 + 护盾、最后一次打人或挨打的 tick、身上挂着几层的脱战移速
    calm_hp: Option<usize>,
    calm_busy: usize,
    calm_on: u8,
    /// 云端脱战：上次看的统计 `deal`（跟着玩家）。
    calm_deal: Option<u64>,
}''', 1),
    ("self.pls[i] = Pl { ent: Some(ent), alive, last_hurt: now, nat_told: old.nat_told, cd: old.cd, deal: old.deal,\n",
     "self.pls[i] = Pl { ent: Some(ent), alive, last_hurt: now, nat_told: old.nat_told, cd: old.cd, deal: old.deal,\n"
     "                                   calm_deal: old.calm_deal,\n", 1),
    ('''            self.ocean(sim, now);
            self.combat(sim, now, screen);''', '''            self.ocean(sim, now);
            self.cloud_calm(sim, now);
            self.combat(sim, now, screen);''', 1),
    ('''impl Sim {
    fn new(''', '''impl Sim {
    /// 这一场用的数值：Rin 的召唤师峡谷用英雄联盟的原数值，别的地图用放大过的（`rules::tuning`）。
    fn tune(&self) -> &'static rules::Tuning {
        rules::tuning(self.map == Map::Rift)
    }

    fn new(''', 1),
    ('''    // ---------- 龙魂、远古龙之力：谁打到了谁 ----------
''', '''    // ---------- 云端亚龙（峡谷：脱战才有移速，英雄联盟的规矩） ----------

    /// 每 `CALM_CHECK` tick 看一次拿了云端亚龙的英雄：这段时间挨打（生命 + 护盾少了）或打出伤害（统计 `deal` 涨了）就算在战斗里；
    /// `CALM_T` 里都没有就挂上脱战移速（层数 × 每层），一进战斗就拿掉。
    fn cloud_calm(&mut self, sim: &mut StableSim<'_>, now: usize) {
        let t = self.tune();
        if !t.cloud_calm || now % rules::CALM_CHECK != 0 {
            return;
        }
        let slot = Element::Cloud.slot().unwrap_or(3);
        for i in 0..self.seats.len() {
            let n = self.stacks[self.seats[i].team][slot];
            let Some(ent) = self.pls[i].ent.filter(|_| n > 0 && self.pls[i].alive) else { continue };
            let Some(now_hp) = sim.get_entity(ent).filter(|e| e.is_alive()).map(|e| e.hp().0 + e.shield()) else { continue };
            let deal = sim.get_player(self.seats[i].player).and_then(|p| p.statistics_json("deal")).as_deref().and_then(parse_num);
            let pl = &mut self.pls[i];
            let hurt = pl.calm_hp.is_some_and(|before| now_hp < before);
            let dealt = matches!((pl.calm_deal, deal), (Some(a), Some(b)) if b > a);
            pl.calm_hp = Some(now_hp);
            if deal.is_some() {
                pl.calm_deal = deal;
            }
            if hurt || dealt {
                pl.calm_busy = now;
            }
            let want = if now >= pl.calm_busy + rules::CALM_T { n } else { 0 };
            if want != pl.calm_on {
                if pl.calm_on > 0 {
                    sim.entity_remove_buff(ent, rules::CLOUD_CALM);
                }
                if want > 0 {
                    sim.add_buff(ent, &rules::cloud_calm_buff(t, want));
                }
                pl.calm_on = want;
            }
        }
    }

    // ---------- 龙魂、远古龙之力：谁打到了谁 ----------
''', 1),
])

OCEAN_TEXT = """            pick(lang, format!("每 {s} 秒回复 {p}% 已损生命"), format!("每 {s} 秒回復 {p}% 已損生命"),
                 format!("{p}% missing health back every {s} s"), format!("{s}초마다 잃은 체력의 {p}% 회복"),
                 format!("{s} 秒ごとに失った体力の {p}% を回復"))
        }
        Element::Cloud => {
            let p = b.move_speed_mult;"""


def calm_arm(p):
    return f"""        Element::Cloud if tune().cloud_calm => {{
            let p = {p};
            pick(lang, format!("脱战时移速 +{{p}}%"), format!("脫戰時移速 +{{p}}%"), format!("+{{p}}% move speed out of combat"),
                 format!("비전투 시 이동 속도 +{{p}}%"), format!("非戦闘時の移動速度 +{{p}}%"))
        }}
"""


def ocean_cloud(before, after, p):
    old = before + "\n" + OCEAN_TEXT
    head, tail = OCEAN_TEXT.split("        Element::Cloud => {", 1)
    return old, after + "\n" + head + calm_arm(p) + "        Element::Cloud => {" + tail, 1


edit("words.rs", [
    ('''/// 海克斯每层的「技能冷却 -x%」：`skill_cooldown_mult` 9 把冷却封顶在 100 / 109（92%）-> 8（四舍五入）。
pub fn hextech_cd_pct() -> i32 {
    let cd = rules::HEXTECH_CD;''', '''thread_local! {
    static RIFT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 屏幕上这一场是不是 Rin 的召唤师峡谷（画面每帧开头设）：说明里的数字跟着这一场用的那一套（`rules::tuning`）。
pub fn set_rift(rift: bool) {
    RIFT.with(|r| r.set(rift));
}

/// 说明文字用的数值。
pub fn tune() -> &'static rules::Tuning {
    rules::tuning(RIFT.with(|r| r.get()))
}

/// 千分比写成百分比：30 -> "3"，25 -> "2.5"。
pub fn permille(pm: usize) -> String {
    if pm % 10 == 0 { (pm / 10).to_string() } else { format!("{}.{}", pm / 10, pm % 10) }
}

/// 海克斯每层的「技能冷却 -x%」：`skill_cooldown_mult` x 把冷却变成 100 / (100 + x)（就是英雄联盟的技能急速），
/// 9 -> 8%，5 -> 5%（四舍五入）。
pub fn hextech_cd_pct() -> i32 {
    let cd = tune().hextech_cd;''', 1),
    ("    let b = rules::drake_buff(e, 1);\n", "    let b = rules::drake_buff(tune(), e, 1);\n", 1),
    ("    let b = rules::drake_buff(e, n);\n", "    let b = rules::drake_buff(tune(), e, n);\n", 1),
    ocean_cloud("            let (s, p) = (secs(rules::OCEAN_EVERY), rules::OCEAN_PCT);",
                "            let (s, p) = (secs(rules::OCEAN_EVERY), permille(tune().ocean_pm));", "tune().cloud"),
    ocean_cloud("            let (s, p) = (secs(rules::OCEAN_EVERY), rules::OCEAN_PCT * n as usize);",
                "            let (s, p) = (secs(rules::OCEAN_EVERY), permille(tune().ocean_pm * n as usize));",
                "tune().cloud * n as i32"),
])

edit("screen.rs", [
    ("    let Some((m, s)) = feed::current() else { return };\n    // the match over on screen",
     "    let Some((m, s)) = feed::current() else { return };\n"
     "    // 说明文字里的数字跟着这一场的地图（峡谷用英雄联盟的原数值）\n"
     "    words::set_rift(feed::is_rift(m, s));\n"
     "    // the match over on screen", 1),
])
