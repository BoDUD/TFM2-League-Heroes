"""硬控打断冲刺的第二层（用户 2026-11-30：「先做一二层」）：我们代码挪的冲刺被控停下、挪的时候挂标记。
- 给自己挂强制位移的冲刺（卡蜜尔 E、诺提勒斯 Q 拉自己、奇亚娜 W、库奇 W、佛耶戈扑魂、阿兹尔 R、李青 W）：挂的同时
  push_rules::mark_force_dash（带速度），league_dash_cut 在他被控时只停这一下。
- 代码一 tick 一 tick 挪的冲刺：悠娜拉 E、阿克尚 E 每 tick push_rules::mark_dashing（波比的 W 认得出）；扎赫恩 E、
  李青 R 绕后原来被控也照挪，加上 push_rules::dash_cut 停下。
- 穿墙的（塔隆 E、斯莫德 E、巴德 E、凯隐 E）照旧「被控先停、控完走完」，不然停在墙里；永恩 R 英雄联盟里近于闪现，不动。
一次性脚本，每处替换核对次数；缺 push_rules 依赖的补上；版本各加一个小版本。
    python -I -X utf8 tools/dash_cut_layer2.py
"""
import pathlib
import re
import sys

ADDONS = pathlib.Path(__file__).resolve().parents[1] / "addons"
NOTE = "（用户 2026-11-30：「先做一二层」）"


def edit(addon, pairs):
    path = ADDONS / addon / "src" / "lib.rs"
    text = path.read_text(encoding="utf-8")
    for old, new in pairs:
        c = text.count(old)
        if c != 1:
            sys.exit(f"{addon}: {old[:70]!r} found {c}")
        text = text.replace(old, new)
    path.write_text(text, encoding="utf-8")


def bump(addon):
    cargo = ADDONS / addon / "Cargo.toml"
    t = cargo.read_text(encoding="utf-8")
    m = re.search(r'^version = "(\d+)\.(\d+)\.(\d+)"', t, re.M)
    old = f"{m.group(1)}.{m.group(2)}.{m.group(3)}"
    new = f"{m.group(1)}.{m.group(2)}.{int(m.group(3)) + 1}"
    t = t.replace(f'version = "{old}"', f'version = "{new}"', 1)
    if "push_rules" not in t:
        dep = 'mod-api-stable = { path = "../vendor/mod-api-stable" }\n'
        assert t.count(dep) == 1, addon
        t = t.replace(dep, dep + 'push_rules = { path = "../push_rules" }\n')
    cargo.write_text(t, encoding="utf-8")
    info = ADDONS / addon / "mod.mod_info"
    s = info.read_text(encoding="utf-8")
    assert s.count(f'  "version": "{old}"') == 1, (addon, old)
    info.write_text(s.replace(f'  "version": "{old}"', f'  "version": "{new}"'), encoding="utf-8")
    return old, new


FM_TAIL = """    cc.speed = (d / ticks).ceil() as u64;
    sim.apply_cc({who}, &cc);
    ticks as usize
}}"""


def fm_mark(who, ver):
    old = FM_TAIL.format(who=who)
    new = old.replace(
        "    ticks as usize\n}",
        f"    // {ver}：他自己的冲刺挂上标记（带速度），被眩晕、嘲讽、恐惧、魅惑时 league_dash_cut 只停这一下{NOTE}\n"
        f"    push_rules::mark_force_dash(sim, {who}, cc.speed, ticks as usize);\n"
        "    ticks as usize\n}")
    return old, new


changes = {}

# ---- 给自己挂强制位移的冲刺
for addon, who in [("league_camille_wall", "id"), ("league_viego_soul", "id"), ("league_leesin_hop", "lee"),
                   ("league_qiyana", "me")]:
    old, new = bump(addon)
    changes[addon] = (old, new)
    edit(addon, [fm_mark(who, new)])

old, new = bump("league_nautilus")
changes["league_nautilus"] = (old, new)
edit("league_nautilus", [("    sim.apply_cc(caster, &mv);\n    let mut refund",
                          f"    sim.apply_cc(caster, &mv);\n    // {new}：拉自己过去也是他自己的冲刺：挂上标记，被控时 league_dash_cut 停下这一下{NOTE}\n"
                          "    push_rules::mark_force_dash(sim, caster, mv.speed, ticks as usize);\n    let mut refund")])

old, new = bump("league_corki")
changes["league_corki"] = (old, new)
edit("league_corki", [("    sim.apply_cc(caster, &cc);\n    if tally(sim, if package {",
                       f"    sim.apply_cc(caster, &cc);\n    // {new}：俯冲挂上标记，被控时 league_dash_cut 停下这一下{NOTE}\n"
                       "    push_rules::mark_force_dash(sim, caster, cc.speed, ticks as usize);\n    if tally(sim, if package {")])

old, new = bump("league_azir")
changes["league_azir"] = (old, new)
edit("league_azir", [("        sim.apply_cc(me, &cc);\n        if let Some(k) = tally(sim, \"behind\") {",
                      f"        sim.apply_cc(me, &cc);\n        // {new}：绕到身后挂上标记，被控时 league_dash_cut 停下这一下{NOTE}\n"
                      "        push_rules::mark_force_dash(sim, me, cc.speed, ticks as usize);\n"
                      "        if let Some(k) = tally(sim, \"behind\") {")])

# ---- 代码一 tick 一 tick 挪的冲刺：挂标记
old, new = bump("league_yunara")
changes["league_yunara"] = (old, new)
edit("league_yunara", [("""                    if !sim.entity_set_pos(me, next.0.round() as u64, next.1.round() as u64) {
                        d.refused += 1;
                    }
                    d.left -= 1;""", f"""                    if !sim.entity_set_pos(me, next.0.round() as u64, next.1.round() as u64) {{
                        d.refused += 1;
                    }}
                    // {new}：冲的时候挂「正在冲刺」的标记，波比的 W 认得出{NOTE}
                    push_rules::mark_dashing(sim, me);
                    d.left -= 1;""")])

old, new = bump("league_akshan")
changes["league_akshan"] = (old, new)
edit("league_akshan", [("    sim.entity_set_pos(me, p.0.round() as u64, p.1.round() as u64);\n    if !rope(sim, me, p, a) {",
                        f"    sim.entity_set_pos(me, p.0.round() as u64, p.1.round() as u64);\n"
                        f"    // {new}：荡的时候挂「正在冲刺」的标记，波比的 W 认得出{NOTE}\n"
                        "    push_rules::mark_dashing(sim, me);\n    if !rope(sim, me, p, a) {")])

# ---- 原来被控也照挪的：李青 R 绕后、扎赫恩 E
_, lee_new = changes["league_leesin_hop"]
edit("league_leesin_hop", [("""    // 被放逐（巴德的 R 之类，不可选中）时不挪他：游戏 0.6.4 起放逐中的单位不动
    if off > 1.0 && me.is_targetable() {
        let step = sk(INSEC_SPEED).min(off);
        let next = (here.0 + (spot.0 - here.0) / off * step, here.1 + (spot.1 - here.1) / off * step);
        sim.entity_set_pos(lee, next.0.round().max(0.0) as u64, next.1.round().max(0.0) as u64);
    }""", f"""    // 被放逐（巴德的 R 之类，不可选中）时不挪他：游戏 0.6.4 起放逐中的单位不动。{lee_new} 起被眩晕、击飞、嘲讽、恐惧、
    // 魅惑也不挪（英雄联盟：硬控打断冲刺{NOTE}），挪的时候挂「正在冲刺」的标记
    let cut = push_rules::dash_cut(&me);
    if off > 1.0 && me.is_targetable() && !cut {{
        let step = sk(INSEC_SPEED).min(off);
        let next = (here.0 + (spot.0 - here.0) / off * step, here.1 + (spot.1 - here.1) / off * step);
        sim.entity_set_pos(lee, next.0.round().max(0.0) as u64, next.1.round().max(0.0) as u64);
        push_rules::mark_dashing(sim, lee);
    }}""")])

old, new = bump("league_zaahen")
changes["league_zaahen"] = (old, new)
edit("league_zaahen", [("""        if !sim.get_entity(me).is_some_and(|e| e.is_targetable()) {
            return;   // banished: no steps (0.6.4)
        }
        let k = ((now - d.start) as f64 / DASH_T as f64).min(1.0);
        let (x, y) = (d.from.0 + (d.to.0 - d.from.0) * k, d.from.1 + (d.to.1 - d.from.1) * k);
        sim.entity_set_pos(me, x.max(0.0).round() as u64, y.max(0.0).round() as u64);""",
                        f"""        if !sim.get_entity(me).is_some_and(|e| e.is_targetable()) {{
            return;   // banished: no steps (0.6.4)
        }}
        let k = ((now - d.start) as f64 / DASH_T as f64).min(1.0);
        // {new}：被眩晕、击飞、嘲讽、恐惧、魅惑：冲刺停在这里、不转（英雄联盟：硬控打断冲刺{NOTE}）。他冲的时候
        // 给自己挂的定身不算（push_rules::CUTS 里没有定身）
        if push_rules::dash_cut_id(sim, me) {{
            self.dash = None;
            if let Some(c) = counted("rush_cut") {{
                wlog(format!("{{}} RUSH cut by crowd control at {{:.0}}% of the way #{{c}}", head(sim, me), k * 100.0));
            }}
            return;
        }}
        let (x, y) = (d.from.0 + (d.to.0 - d.from.0) * k, d.from.1 + (d.to.1 - d.from.1) * k);
        sim.entity_set_pos(me, x.max(0.0).round() as u64, y.max(0.0).round() as u64);
        push_rules::mark_dashing(sim, me);""")])

for addon, (old, new) in changes.items():
    print(f"{addon}: {old} -> {new}")
