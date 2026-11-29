"""英雄联盟大小龙 0.6.0 第四步（words.rs、screen.rs）：说明文字跟着屏幕上这一场的地图——峡谷上龙魂、远古龙之力、纳什男爵之手
照英雄联盟的数写；悬停说明加两行：小龙的打法、远古积怨。一次性脚本，每处替换核对次数。
    python -I -X utf8 tools/dragons_words_060.py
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
            sys.exit(f"{rel}: {old[:80]!r} found {found}, want {n}")
        text = text.replace(old, new)
    path.write_text(text, encoding="utf-8")
    print(f"{rel}: {len(pairs)} 处")


edit("screen.rs", [
    ("    words::set_rift(feed::is_rift(m, s));\n", "    words::set_screen(feed::is_rift(m, s), t);\n", 1),
])

edit("words.rs", [
    # 屏幕上这一场：地图和时间
    ('''thread_local! {
    static RIFT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 屏幕上这一场是不是 Rin 的召唤师峡谷（画面每帧开头设）：说明里的数字跟着这一场用的那一套（`rules::tuning`）。
pub fn set_rift(rift: bool) {
    RIFT.with(|r| r.set(rift));
}

/// 说明文字用的数值。
pub fn tune() -> &'static rules::Tuning {
    rules::tuning(RIFT.with(|r| r.get()))
}''', '''thread_local! {
    static RIFT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static TICK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 屏幕上这一场是不是 Rin 的召唤师峡谷、比赛到了哪个 tick（画面每帧开头设）：说明里的数字跟着这一场用的那一套
/// （`rules::tuning`），按分钟涨的（纳什男爵之手的攻击力、法强，小兵的减伤）按现在的时间写。
pub fn set_screen(rift: bool, tick: usize) {
    RIFT.with(|r| r.set(rift));
    TICK.with(|t| t.set(tick));
}

fn is_rift() -> bool {
    RIFT.with(|r| r.get())
}

fn now() -> usize {
    TICK.with(|t| t.get())
}

/// 说明文字用的数值。
pub fn tune() -> &'static rules::Tuning {
    rules::tuning(is_rift())
}

/// 纳什男爵之手的攻击力、法强那一句：别的地图「攻击力、法强 +20%」，峡谷「攻击力 +30、法强 +50」（按现在的分钟）。
fn baron_power(lang: Lang) -> String {
    match rules::baron_flat(tune(), now()) {
        None => {
            let p = rules::BARON_PCT;
            pick(lang, format!("攻击力、法强 +{p}%"), format!("攻擊力、法強 +{p}%"), format!("+{p}% attack damage and ability power"),
                 format!("공격력, 주문력 +{p}%"), format!("攻撃力と魔力 +{p}%"))
        }
        Some((a, p)) => pick(lang, format!("攻击力 +{a}、法强 +{p}"), format!("攻擊力 +{a}、法強 +{p}"),
                             format!("+{a} attack damage and +{p} ability power"), format!("공격력 +{a}, 주문력 +{p}"),
                             format!("攻撃力 +{a}、魔力 +{p}")),
    }
}''', 1),
    # 云端龙魂：峡谷 +60%，30 秒一次
    ('''        Element::Cloud => {
            let (m, h, s) = (rules::CLOUD_SOUL_MS, rules::CLOUD_HASTE_MS, secs(rules::CLOUD_HASTE_T));
            pick(lang, format!("移速 +{m}%，放大招后移速再 +{h}%（{s} 秒）"),
                 format!("移速 +{m}%，放大招後移速再 +{h}%（{s} 秒）"),
                 format!("+{m}% move speed, +{h}% more for {s} s after the ultimate"),
                 format!("이동 속도 +{m}%, 궁극기 사용 후 {s}초 동안 이동 속도 추가 +{h}%"),
                 format!("移動速度 +{m}%、アルティメット使用後 {s} 秒間さらに +{h}%"))
        }''', '''        Element::Cloud if rules::cloud_haste_cd(tune()) > 0 => {
            let (m, h, s, c) = (rules::CLOUD_SOUL_MS, rules::cloud_haste_ms(tune()), secs(rules::CLOUD_HASTE_T),
                                secs(rules::cloud_haste_cd(tune())));
            pick(lang, format!("移速 +{m}%，放大招后移速再 +{h}%（{s} 秒，{c} 秒一次）"),
                 format!("移速 +{m}%，放大招後移速再 +{h}%（{s} 秒，{c} 秒一次）"),
                 format!("+{m}% move speed, +{h}% more for {s} s after the ultimate (once every {c} s)"),
                 format!("이동 속도 +{m}%, 궁극기 사용 후 {s}초 동안 이동 속도 추가 +{h}% ({c}초마다 1회)"),
                 format!("移動速度 +{m}%、アルティメット使用後 {s} 秒間さらに +{h}%（{c} 秒に 1 回）"))
        }
        Element::Cloud => {
            let (m, h, s) = (rules::CLOUD_SOUL_MS, rules::CLOUD_HASTE_MS, secs(rules::CLOUD_HASTE_T));
            pick(lang, format!("移速 +{m}%，放大招后移速再 +{h}%（{s} 秒）"),
                 format!("移速 +{m}%，放大招後移速再 +{h}%（{s} 秒）"),
                 format!("+{m}% move speed, +{h}% more for {s} s after the ultimate"),
                 format!("이동 속도 +{m}%, 궁극기 사용 후 {s}초 동안 이동 속도 추가 +{h}%"),
                 format!("移動速度 +{m}%、アルティメット使用後 {s} 秒間さらに +{h}%"))
        }''', 1),
    # 海克斯龙魂：峡谷 8 秒、真实伤害、减速 40% 慢慢减完
    ('''        Element::Hextech => {
            let s = secs(rules::HEXTECH_SOUL_CD);
            pick(lang, format!("每 {s} 秒，下一次命中放出连锁闪电，减速敌人"),''', '''        Element::Hextech if tune().league => {
            let (s, p, d) = (secs(rules::hextech_soul_cd(tune())), rules::HEX_SOUL_SLOW, secs(rules::SLOW_DECAY_T));
            pick(lang, format!("每 {s} 秒，下一次命中放出连锁闪电（真实伤害），减速敌人 {p}%（{d} 秒里减完）"),
                 format!("每 {s} 秒，下一次命中放出連鎖閃電（真實傷害），減速敵人 {p}%（{d} 秒內遞減）"),
                 format!("every {s} s the next hit chains lightning (true damage) that slows by {p}%, fading over {d} s"),
                 format!("{s}초마다 다음 적중 시 연쇄 번개(고정 피해)가 튀어 적을 {p}% 둔화({d}초에 걸쳐 감소)"),
                 format!("{s} 秒ごとに、次の命中で連鎖する稲妻（確定ダメージ）を放ち敵を {p}% スロウ（{d} 秒かけて減衰）"))
        }
        Element::Hextech => {
            let s = secs(rules::HEXTECH_SOUL_CD);
            pick(lang, format!("每 {s} 秒，下一次命中放出连锁闪电，减速敌人"),''', 1),
    # 炼金科技龙魂：峡谷没有韧性
    ('''        Element::Chemtech => {
            let b = rules::chem_low_buff();
            let (p, t, d, r) = (rules::CHEM_LOW_PCT, b.toughness, b.attack_mult, b.damaged_reduce);''', '''        Element::Chemtech if rules::chem_low_buff_for(tune()).toughness == 0 => {
            let b = rules::chem_low_buff_for(tune());
            let (p, d, r) = (rules::CHEM_LOW_PCT, b.attack_mult, b.damaged_reduce);
            pick(lang, format!("生命低于 {p}% 时伤害 +{d}%、受到的伤害 -{r}%"), format!("生命低於 {p}% 時傷害 +{d}%、受到的傷害 -{r}%"),
                 format!("below {p}% health: +{d}% damage, {r}% less damage taken"),
                 format!("체력 {p}% 미만일 때 피해량 +{d}%, 받는 피해 -{r}%"),
                 format!("体力 {p}% 未満で与ダメージ +{d}%、被ダメージ -{r}%"))
        }
        Element::Chemtech => {
            let b = rules::chem_low_buff();
            let (p, t, d, r) = (rules::CHEM_LOW_PCT, b.toughness, b.attack_mult, b.damaged_reduce);''', 1),
    # 远古龙之力、纳什男爵之手的秒数跟着地图
    ("            let (s, p) = (secs(super::settings::elder_t()), rules::EXECUTE_PCT);\n",
     "            let (s, p) = (secs(super::settings::elder_t(is_rift())), rules::EXECUTE_PCT);\n", 1),
    ("    let (s, p) = (secs(super::settings::elder_t()), rules::EXECUTE_PCT);\n",
     "    let (s, p) = (secs(super::settings::elder_t(is_rift())), rules::EXECUTE_PCT);\n", 1),
    # 纳什男爵之手：公告
    ('''            let (s, p, r, a) = (secs(super::settings::baron_t()), rules::BARON_PCT, rules::MINION_REDUCE, rules::MINION_ATTACK);
            let (tm, w) = (team(lang, *t), holders(lang, ids, name));
            match lang {
                Hans => (format!("{tm}击杀了纳什男爵！小兵得到强化"),
                         format!("{w}获得纳什男爵之手 {s} 秒：攻击力、法强 +{p}%，身边的己方小兵受到的伤害 -{r}%、攻击力 +{a}%")),
                Hant => (format!("{tm}擊殺了巴龍！小兵得到強化"),
                         format!("{w}獲得巴龍之手 {s} 秒：攻擊力、法強 +{p}%，身邊的己方小兵受到的傷害 -{r}%、攻擊力 +{a}%")),
                En => {
                    let fx = format!("Hand of Baron for {s} s - +{p}% attack damage and ability power, minions near them take {r}% less \\
                                      damage and hit {a}% harder");''', '''            let (s, r, a) = (secs(super::settings::baron_t(is_rift())), rules::minion_reduce(tune(), now()), rules::MINION_ATTACK);
            let bp = baron_power(lang);
            let (tm, w) = (team(lang, *t), holders(lang, ids, name));
            match lang {
                Hans => (format!("{tm}击杀了纳什男爵！小兵得到强化"),
                         format!("{w}获得纳什男爵之手 {s} 秒：{bp}，身边的己方小兵受到的伤害 -{r}%、攻击力 +{a}%")),
                Hant => (format!("{tm}擊殺了巴龍！小兵得到強化"),
                         format!("{w}獲得巴龍之手 {s} 秒：{bp}，身邊的己方小兵受到的傷害 -{r}%、攻擊力 +{a}%")),
                En => {
                    let fx = format!("Hand of Baron for {s} s - {bp}, minions near them take {r}% less \\
                                      damage and hit {a}% harder");''', 1),
    ('''                    let fx = format!("내셔 남작의 손아귀 {s}초 — 공격력, 주문력 +{p}%, 주변 아군 미니언이 받는 피해 -{r}%, 공격력 +{a}%");''',
     '''                    let fx = format!("내셔 남작의 손아귀 {s}초 — {bp}, 주변 아군 미니언이 받는 피해 -{r}%, 공격력 +{a}%");''', 1),
    ('''                    let fx = format!("ハンド・オブ・バロン {s} 秒 — 攻撃力と魔力 +{p}%、周囲の味方ミニオンの被ダメージ -{r}%、攻撃力 +{a}%");''',
     '''                    let fx = format!("ハンド・オブ・バロン {s} 秒 — {bp}、周囲の味方ミニオンの被ダメージ -{r}%、攻撃力 +{a}%");''', 1),
    # 纳什男爵之手：悬停说明
    ('''    let (s, p, r, a) = (secs(super::settings::baron_t()), rules::BARON_PCT, rules::MINION_REDUCE, rules::MINION_ATTACK);
    out.push((pick(lang, format!("纳什男爵之手：{s} 秒攻击力、法强 +{p}%，身边己方小兵受到的伤害 -{r}%、攻击力 +{a}%"),
                     format!("巴龍之手：{s} 秒攻擊力、法強 +{p}%，身邊己方小兵受到的傷害 -{r}%、攻擊力 +{a}%"),
                     format!("Hand of Baron: {s} s of +{p}% attack damage and ability power; minions near take {r}% less damage, hit {a}% harder"),
                     format!("내셔 남작의 손아귀: {s}초 동안 공격력, 주문력 +{p}%, 주변 아군 미니언이 받는 피해 -{r}%, 공격력 +{a}%"),
                     format!("ハンド・オブ・バロン：{s} 秒間、攻撃力と魔力 +{p}%、周囲の味方ミニオンの被ダメージ -{r}%、攻撃力 +{a}%")),''',
     '''    let (s, r, a) = (secs(super::settings::baron_t(is_rift())), rules::minion_reduce(tune(), now()), rules::MINION_ATTACK);
    let bp = baron_power(lang);
    out.push((pick(lang, format!("纳什男爵之手：{s} 秒{bp}，身边己方小兵受到的伤害 -{r}%、攻击力 +{a}%"),
                     format!("巴龍之手：{s} 秒{bp}，身邊己方小兵受到的傷害 -{r}%、攻擊力 +{a}%"),
                     format!("Hand of Baron: {s} s of {bp}; minions near take {r}% less damage, hit {a}% harder"),
                     format!("내셔 남작의 손아귀: {s}초 동안 {bp}, 주변 아군 미니언이 받는 피해 -{r}%, 공격력 +{a}%"),
                     format!("ハンド・オブ・バロン：{s} 秒間、{bp}、周囲の味方ミニオンの被ダメージ -{r}%、攻撃力 +{a}%")),''', 1),
    # 悬停说明：每一层后面加小龙的打法、远古积怨
    ('''    for e in rules::DRAKES {
        out.push((format!("  {}  {}", drake(lang, e), stack_effect(lang, e)), colour_text(e), false));
    }''', '''    for e in rules::DRAKES {
        out.push((format!("  {}  {}", drake(lang, e), stack_effect(lang, e)), colour_text(e), false));
    }
    if super::settings::fighting_on() {
        for line in fighting_lines(lang) {
            out.push((line, DIM, false));
        }
    }''', 1),
    ('''/// 说明框里一种元素的字色（元素颜色，太暗的提亮）。''', '''/// 悬停说明里小龙的打法（英雄联盟的规矩）和远古积怨（Ancient Grudge，国服的名字没查到，直译）两行。
pub fn fighting_lines(lang: Lang) -> [String; 2] {
    let (hex, chem) = (drake(lang, Element::Hextech), drake(lang, Element::Chemtech));
    let (p, m) = (rules::GRUDGE_PER, rules::GRUDGE_MAX);
    [
        pick(lang, format!("小龙会还手：开打时击退身边的人，每下攻击多打目标当前生命的 5%；{hex}每第 4 下攻击连锁闪电减速，{chem}越残血攻速越快"),
             format!("小龍會還手：開打時擊退身邊的人，每下攻擊多打目標當前生命的 5%；{hex}每第 4 下攻擊連鎖閃電減速，{chem}越殘血攻速越快"),
             format!("Drakes fight back: a knock-back when the fight starts, every attack takes 5% of the target's current health; \\
                      the {hex} chains lightning every 4th attack, the {chem} attacks faster the lower it gets"),
             format!("드래곤의 반격: 전투가 시작되면 주변을 밀쳐내고, 공격마다 대상 현재 체력의 5% 추가 피해; {hex}은 4번째 공격마다 \\
                      연쇄 번개와 둔화, {chem}은 체력이 낮을수록 공격 속도 증가"),
             format!("ドラゴンの反撃：戦闘開始時に周囲をノックバック、攻撃ごとに対象の現在体力の 5% を追加；{hex}は 4 回目の攻撃ごとに\\
                      連鎖する稲妻とスロウ、{chem}は体力が減るほど攻撃速度が上がる")),
        pick(lang, format!("远古积怨：一队每拿 1 条元素亚龙，元素亚龙受到这一队的伤害 -{p}%（最多 -{m}%）"),
             format!("遠古積怨：一隊每拿 1 隻元素亞龍，元素亞龍受到這一隊的傷害 -{p}%（最多 -{m}%）"),
             format!("Ancient Grudge: elemental drakes take {p}% less damage from a team for each drake it has slain (up to {m}%)"),
             format!("고대의 원한: 원소 드래곤은 그 팀이 처치한 드래곤 1마리당 그 팀에게 받는 피해 -{p}% (최대 -{m}%)"),
             format!("古の怨恨：エレメンタルドラゴンは、そのチームが倒したドラゴン 1 体につき受けるダメージ -{p}%（最大 -{m}%）")),
    ]
}

/// 说明框里一种元素的字色（元素颜色，太暗的提亮）。''', 1),
])
