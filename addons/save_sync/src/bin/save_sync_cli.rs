//! 存档对齐的命令行版（和 league_addons.dll 里跑的是同一套代码）：
//!
//!     save_sync_cli check   SAVE --game DIR [--workshop DIR|none]       看标记对不对得上、要换几份副本（不写）
//!     save_sync_cli refresh SAVE OUT --game DIR [--workshop ..] [--force] 写刷好的存档到 OUT（--force：标记对得上也全刷，
//!                                                                          和 tools/save/refresh_save_heroes.py 一样）
//!     save_sync_cli auto    DATA --game DIR [--workshop ..]               对一个 data 文件夹跑一遍游戏里那一遍（拿副本测）
//!     save_sync_cli body    SAVE OUT                                      解出正文
//!     save_sync_cli defs    OUT --game DIR [--workshop ..]                现在装着的我们英雄的定义（每行 id、文件、JSON）
//!
//! --workshop 不给时按游戏目录找 <steamapps>\workshop\content\3009300；none = 不看创意工坊（只看本地 mods，和 Python 版一样）。

use save_sync::sync::{self, Log, Paths, State, PREFIXES};
use save_sync::{mods, refresh, save};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

struct Args {
    pos: Vec<String>,
    game: Option<PathBuf>,
    workshop: Option<String>,
    force: bool,
}

fn args() -> Args {
    let mut a = Args { pos: Vec::new(), game: None, workshop: None, force: false };
    let mut it = std::env::args().skip(1);
    while let Some(x) = it.next() {
        match x.as_str() {
            "--game" => a.game = it.next().map(PathBuf::from),
            "--workshop" => a.workshop = it.next(),
            "--force" => a.force = true,
            _ => a.pos.push(x),
        }
    }
    a
}

/// 输出里的中文转成 \u 转义（Windows 控制台的代码页不一定认 UTF-8）
fn say(s: &str) {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            out.push_str(&format!("\\u{:04x}", c as u32));
        }
    }
    println!("{out}");
}

fn workshop(a: &Args, game: &Path) -> Option<PathBuf> {
    match a.workshop.as_deref() {
        Some("none") => None,
        Some(w) => Some(PathBuf::from(w)),
        None => sync::workshop_of(game),
    }
}

fn read_save(p: &str) -> Result<(Vec<u8>, Vec<u8>), String> {
    let b = std::fs::read(p).map_err(|e| format!("{p}: {e}"))?;
    let off = save::split(&b)?;
    let body = save::body(&b, off)?;
    Ok((b[..off].to_vec(), body))
}

fn main() -> ExitCode {
    let a = args();
    let r = match a.pos.first().map(String::as_str) {
        Some("check") if a.pos.len() == 2 => check(&a, false, None),
        Some("refresh") if a.pos.len() == 3 => check(&a, true, Some(a.pos[2].clone())),
        Some("auto") if a.pos.len() == 2 => auto(&a),
        Some("body") if a.pos.len() == 3 => read_save(&a.pos[1]).and_then(|(_, body)| std::fs::write(&a.pos[2], body).map_err(|e| e.to_string())),
        Some("defs") if a.pos.len() == 2 => defs(&a),
        _ => Err("用法见 src/bin/save_sync_cli.rs 开头".into()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            say(&format!("error: {e}"));
            ExitCode::FAILURE
        }
    }
}

fn game(a: &Args) -> Result<PathBuf, String> {
    a.game.clone().ok_or_else(|| "要 --game 游戏目录".to_string())
}

fn check(a: &Args, write: bool, out: Option<String>) -> Result<(), String> {
    let g = game(a)?;
    let t0 = Instant::now();
    let (head, body) = read_save(&a.pos[1])?;
    let runs = save::lists(&body)?;
    say(&format!("{}: {} lists of {:?}; read {:.2} s", a.pos[1], runs.len(), runs.iter().map(|r| r.len()).collect::<Vec<_>>(), t0.elapsed().as_secs_f64()));
    let m = mods::Mods::discover(&g, workshop(a, &g).as_deref())?;
    let mut state = State::new(&m);
    let t1 = Instant::now();
    let defs = state.defs()?.clone();
    say(&format!("installed: {} of ours ({:.2} s); bigmap loaded: {}; sig {}", defs.len(), t1.elapsed().as_secs_f64(), m.is_loaded(sync::BIGMAP), state.sig));
    let marks = sync::save_markers(&body, &runs);
    let expect: std::collections::BTreeMap<String, String> =
        defs.iter().map(|(c, d)| (c.clone(), refresh::marker_of_value(&d.json).unwrap_or_default())).collect();
    let bad = sync::mismatches(&marks, &expect);
    let with_mark = marks.iter().filter(|(_, m, _)| !m.is_empty()).count();
    say(&format!("copies of ours: {}, with the marker: {with_mark}; heroes whose marker differs from the installed: {} {:?}", marks.len(), bad.len(), bad.iter().take(8).collect::<Vec<_>>()));
    if !write {
        let t2 = Instant::now();
        let (_, applied) = refresh::plan(&body, &runs, &defs, &PREFIXES)?;
        say(&format!(
            "a full refresh would replace {} copies of {} heroes (unpatched list {}, {} match); not installed: {:?} ({:.2} s)",
            applied.replaced,
            applied.report.len(),
            applied.base,
            applied.base_matched,
            applied.missing,
            t2.elapsed().as_secs_f64()
        ));
        return Ok(());
    }
    if bad.is_empty() && !a.force {
        say("markers match: nothing to do (--force to refresh anyway)");
        return Ok(());
    }
    let out = out.unwrap();
    let t2 = Instant::now();
    let mut applied = None;
    let mut f = std::fs::File::create(&out).map_err(|e| format!("{out}: {e}"))?;
    let (len, crc) = save::write_streaming(&mut f, &head, &mut |sink| {
        applied = Some(refresh::apply(&body, &runs, &defs, &PREFIXES, sink)?);
        Ok(())
    })?;
    drop(f);
    let t3 = Instant::now();
    let written = std::fs::read(&out).map_err(|e| e.to_string())?;
    save::verify_streaming(&written, &head, len, crc)?;
    let applied = applied.unwrap();
    say(&format!(
        "{out}: {} copies of {} heroes replaced (unpatched list {}); body {} -> {len}, file {} bytes; write {:.2} s, read back {:.2} s",
        applied.replaced,
        applied.report.len(),
        applied.base,
        body.len(),
        written.len(),
        (t3 - t2).as_secs_f64(),
        t3.elapsed().as_secs_f64()
    ));
    Ok(())
}

fn auto(a: &Args) -> Result<(), String> {
    let g = game(a)?;
    let paths = Paths { data: PathBuf::from(&a.pos[1]), workshop: workshop(a, &g), game: g };
    let mut log = Log::open(&paths.data);
    log.echo = true;
    let t0 = Instant::now();
    let r = sync::run(&paths, &mut log, &|| true);
    for (name, o) in r {
        say(&format!("{name}: {o:?}"));
    }
    say(&format!("{:.2} s", t0.elapsed().as_secs_f64()));
    Ok(())
}

fn defs(a: &Args) -> Result<(), String> {
    let g = game(a)?;
    let m = mods::Mods::discover(&g, workshop(a, &g).as_deref())?;
    let d = mods::installed(&m, &PREFIXES)?;
    let mut ids: Vec<&String> = d.keys().collect();
    ids.sort();
    let mut s = String::new();
    for id in ids {
        s += &format!("{id}\t{}\t{}\n", d[id].file.display(), save_sync::json::to_py_json(&d[id].json));
    }
    std::fs::write(&a.pos[1], s).map_err(|e| e.to_string())
}
