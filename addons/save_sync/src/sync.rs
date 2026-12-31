//! 游戏启动时自动对齐存档（用户 2026-12-12：「做自动刷新」「不然玩家会问啊 不会自动刷新存档的人」）。
//!
//! 生涯存档里每个英雄都有一份自己的定义副本，开生涯时从 mod 里抄进去，之后游戏再也不读 mod 里改过的英雄。所以开关大地图 mod
//! （league_bigmap，技能距离 x1.3）以后，老生涯里我们英雄的技能还是原来那版，要重开生涯或者手动刷存档。这里在游戏启动时
//! 后台跑一遍：
//!
//! 1. 看每个 save_*.data：存档里我们英雄副本的大地图标记（"rift_skill"）和现在装着的定义的对不对得上。
//!    对得上就不动——没用过大地图 mod 的玩家永远不会被碰。
//! 2. 对不上（开了或关了大地图 mod）：照 tools/save/refresh_save_heroes.py 把我们英雄的副本全换成现在的定义（打过的平衡
//!    补丁留着），先在旁边写好新文件、读回核对，原存档备份到 data\league_save_sync\<存档>.before，再整个换过去。
//! 3. 只在玩家还没读档的时候换：看到标题画面以后又换了画面（读档、新生涯、数据库编辑……）就不换了，下次启动再来。
//!
//! 结果记在 data\league_save_sync.log；data\league_save_sync\cache.txt 记着查过的存档（大小、修改时间）和当时的 mod 状态，
//! 都没变就不再解压存档。

use crate::mods::{self, Def, Mods};
use crate::refresh;
use crate::save;
use std::collections::{BTreeMap, HashMap};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Instant, UNIX_EPOCH};

/// 我们的英雄（大地图 mod 放大的就是这几个包的）
pub const PREFIXES: [&str; 3] = ["league_", "tft_", "ragnarok_"];
pub const BIGMAP: &str = "league_bigmap";
const CACHE_HEAD: &str = "league_save_sync cache 1";
const WORK_DIR: &str = "league_save_sync";

// ---------------------------------------------------------------- 画面闸门

/// 0 = 启动中，1 = 到过标题画面，2 = 离开过标题画面（或进了别的画面）：之后不再换存档
static SCENE: AtomicU8 = AtomicU8::new(0);

/// 闸门往前走：到标题画面记 1；到过标题以后再换画面（读档时又是 Loading）、或者一开始就是别的画面，记 2
fn gate_after(cur: u8, code: Option<u32>) -> u8 {
    match code {
        Some(1) => cur.max(1),
        Some(0) | None => {
            if cur >= 1 {
                2
            } else {
                cur
            }
        }
        Some(_) => 2,
    }
}

/// league_addons.dll 每帧报一次当前画面（SceneKindV1 的编号：0 Loading、1 Title，别的都是离开了标题）
pub fn note_scene(code: Option<u32>) {
    let mut cur = SCENE.load(Ordering::SeqCst);
    loop {
        let next = gate_after(cur, code);
        if next == cur {
            break;
        }
        match SCENE.compare_exchange_weak(cur, next, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => break,
            Err(actual) => cur = actual,
        }
    }
}

pub fn swap_allowed() -> bool {
    SCENE.load(Ordering::SeqCst) < 2
}

// ---------------------------------------------------------------- 路径、日志

#[derive(Clone, Debug)]
pub struct Paths {
    /// %APPDATA%\TeamSamoyed\TeamfightManager2\data（存档、日志）
    pub data: PathBuf,
    /// 游戏目录（mods、config\game\mods.json）
    pub game: PathBuf,
    /// <steamapps>\workshop\content\3009300
    pub workshop: Option<PathBuf>,
}

impl Paths {
    /// 游戏进程里：存档在 APPDATA 下，游戏目录是 exe 所在的文件夹，创意工坊在同一个 steamapps 下
    pub fn from_process() -> Option<Paths> {
        let appdata = std::env::var_os("APPDATA")?;
        let data = PathBuf::from(appdata).join("TeamSamoyed").join("TeamfightManager2").join("data");
        let game = std::env::current_exe().ok()?.parent()?.to_path_buf();
        Some(Paths { data, workshop: workshop_of(&game), game })
    }
}

/// <库>\steamapps\common\<游戏> -> <库>\steamapps\workshop\content\3009300
pub fn workshop_of(game: &Path) -> Option<PathBuf> {
    let ws = game.parent()?.parent()?.join("workshop").join("content").join("3009300");
    ws.is_dir().then_some(ws)
}

pub struct Log {
    file: Option<std::fs::File>,
    pub echo: bool,
}

impl Log {
    pub fn open(data: &Path) -> Log {
        let p = data.join("league_save_sync.log");
        // 太大了就从头写
        let append = std::fs::metadata(&p).map(|m| m.len() < 512 * 1024).unwrap_or(false);
        let file = std::fs::OpenOptions::new().create(true).write(true).append(append).truncate(!append).open(&p).ok();
        Log { file, echo: false }
    }

    pub fn quiet() -> Log {
        Log { file: None, echo: false }
    }

    pub fn line(&mut self, msg: &str) {
        let line = format!("{} {msg}\n", now_text());
        if let Some(f) = self.file.as_mut() {
            let _ = f.write_all(line.as_bytes());
            let _ = f.flush();
        }
        if self.echo {
            // 命令行版：中文转成 \u 转义（控制台的代码页不一定认 UTF-8）
            let ascii: String = line.chars().map(|c| if c.is_ascii() { c.to_string() } else { format!("\\u{:04x}", c as u32) }).collect();
            print!("{ascii}");
        }
    }
}

#[cfg(windows)]
fn now_text() -> String {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime16 {
        year: u16,
        month: u16,
        dow: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        ms: u16,
    }
    extern "system" {
        fn GetLocalTime(t: *mut SystemTime16);
    }
    let mut t = SystemTime16::default();
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}", t.year, t.month, t.day, t.hour, t.minute, t.second, t.ms)
}

#[cfg(not(windows))]
fn now_text() -> String {
    let s = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    format!("{s}")
}

#[cfg(windows)]
fn lower_priority() {
    extern "system" {
        fn GetCurrentThread() -> *mut core::ffi::c_void;
        fn SetThreadPriority(h: *mut core::ffi::c_void, priority: i32) -> i32;
    }
    // THREAD_PRIORITY_BELOW_NORMAL：别跟游戏自己的加载抢
    unsafe { SetThreadPriority(GetCurrentThread(), -1) };
}

#[cfg(not(windows))]
fn lower_priority() {}

// ---------------------------------------------------------------- 缓存

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    pub mtime: u128,
}

pub fn stamp(p: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(p).ok()?;
    let mtime = m.modified().ok()?.duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    Some(Stamp { size: m.len(), mtime })
}

#[derive(Debug, Default)]
pub struct Cache {
    pub sig: String,
    /// 这个 mod 状态下我们每个装着的英雄的标记（"" = 没有）
    pub expect: BTreeMap<String, String>,
    /// 存档名 -> (查过时的大小和修改时间, 当时的 mod 状态)
    pub saves: BTreeMap<String, (Stamp, String)>,
}

impl Cache {
    pub fn load(p: &Path) -> Cache {
        let mut c = Cache::default();
        let Ok(text) = std::fs::read_to_string(p) else { return c };
        let mut lines = text.lines();
        if lines.next() != Some(CACHE_HEAD) {
            return c;
        }
        for line in lines {
            let mut f = line.split('\t');
            match f.next() {
                Some("sig") => c.sig = f.next().unwrap_or("").to_string(),
                Some("expect") => {
                    if let (Some(cid), Some(m)) = (f.next(), f.next()) {
                        c.expect.insert(cid.to_string(), if m == "-" { String::new() } else { m.to_string() });
                    }
                }
                Some("save") => {
                    let v: Vec<&str> = f.collect();
                    if let [name, size, mtime, sig] = v[..] {
                        if let (Ok(size), Ok(mtime)) = (size.parse(), mtime.parse()) {
                            c.saves.insert(name.to_string(), (Stamp { size, mtime }, sig.to_string()));
                        }
                    }
                }
                _ => {}
            }
        }
        c
    }

    pub fn store(&self, p: &Path) -> std::io::Result<()> {
        let mut s = format!("{CACHE_HEAD}\nsig\t{}\n", self.sig);
        for (cid, m) in &self.expect {
            s += &format!("expect\t{cid}\t{}\n", if m.is_empty() { "-" } else { m });
        }
        for (name, (st, sig)) in &self.saves {
            if *sig == self.sig {
                s += &format!("save\t{name}\t{}\t{}\t{sig}\n", st.size, st.mtime);
            }
        }
        let tmp = p.with_extension("txt.tmp");
        std::fs::write(&tmp, s)?;
        std::fs::rename(&tmp, p)
    }
}

/// mod 状态的签名：只算真会影响我们英雄定义和大地图开关的内容（见 [`mods::signature_inputs`]）；
/// 游戏改写 `mods.json` 里的工坊同步状态 / 存档签名，或者别的 mod 在自己目录里写运行文件都不会让缓存作废。
pub fn signature(mods: &Mods) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |b: &[u8]| {
        for &x in b {
            h ^= x as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    eat(b"league_save_sync sig 2");
    eat(PREFIXES.join(",").as_bytes());
    mods::signature_inputs(mods, &PREFIXES, BIGMAP, &mut eat);
    format!("{h:016x}")
}

// ---------------------------------------------------------------- 一遍

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 大小、修改时间、mod 状态都和上次查过时一样
    Unchanged,
    /// 标记都对得上
    Consistent,
    /// 换好了：换了几份副本
    Refreshed(usize),
    /// 要换，但玩家已经离开标题画面（或文件正被改）：下次启动再来
    Deferred(String),
    Failed(String),
}

/// 惰性的 mod 状态：定义只在要用时读（读一遍要翻几百个文件）
pub struct State<'a> {
    pub mods: &'a Mods,
    pub sig: String,
    defs: Option<Result<HashMap<String, Def>, String>>,
}

impl<'a> State<'a> {
    pub fn new(mods: &'a Mods) -> State<'a> {
        State { mods, sig: signature(mods), defs: None }
    }

    pub fn defs(&mut self) -> Result<&HashMap<String, Def>, String> {
        if self.defs.is_none() {
            self.defs = Some(mods::installed(self.mods, &PREFIXES));
        }
        self.defs.as_ref().unwrap().as_ref().map_err(|e| e.clone())
    }

    /// 我们每个装着的英雄现在的标记（缓存里有这个 mod 状态的就用缓存的）
    pub fn expect(&mut self, cache: &mut Cache) -> Result<BTreeMap<String, String>, String> {
        if cache.sig == self.sig && !cache.expect.is_empty() {
            return Ok(cache.expect.clone());
        }
        let ex: BTreeMap<String, String> =
            self.defs()?.iter().map(|(cid, d)| (cid.clone(), refresh::marker_of_value(&d.json).unwrap_or_default())).collect();
        cache.sig = self.sig.clone();
        cache.expect = ex.clone();
        Ok(ex)
    }
}

/// 存档里我们英雄副本的标记：(英雄, 标记, 第几张表)
pub fn save_markers(body: &[u8], runs: &[Vec<save::Entry>]) -> Vec<(String, String, usize)> {
    let mut out = Vec::new();
    for (li, run) in runs.iter().enumerate() {
        for e in run {
            if refresh::ours(&e.id, &PREFIXES) {
                out.push((e.id.clone(), refresh::marker_of_text(e.json(body)).unwrap_or_default(), li));
            }
        }
    }
    out
}

/// 对不上的英雄（按名字排好，去重）
pub fn mismatches(marks: &[(String, String, usize)], expect: &BTreeMap<String, String>) -> Vec<String> {
    let mut v: Vec<String> =
        marks.iter().filter(|(cid, m, _)| expect.get(cid).is_some_and(|e| e != m)).map(|(cid, _, _)| cid.clone()).collect();
    v.sort();
    v.dedup();
    v
}

/// 存档文件名 save_*.data（不含 .bak）
pub fn save_files(data: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = match std::fs::read_dir(data) {
        Ok(rd) => rd
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.path())
            .filter(|p| {
                let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                n.starts_with("save_") && n.ends_with(".data")
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    v.sort();
    v
}

pub struct Pass<'a> {
    pub paths: &'a Paths,
    pub log: &'a mut Log,
    pub cache: Cache,
    /// 换文件前问一下还能不能换（游戏里是画面闸门）
    pub allowed: &'a dyn Fn() -> bool,
}

impl Pass<'_> {
    fn work_dir(&self) -> PathBuf {
        self.paths.data.join(WORK_DIR)
    }

    pub fn cache_path(&self) -> PathBuf {
        self.work_dir().join("cache.txt")
    }

    fn miss_reason(&self, state: &State, name: &str, st0: Stamp) -> String {
        match self.cache.saves.get(name) {
            None if self.cache.sig.is_empty() && self.cache.saves.is_empty() => "首次检查".into(),
            None => "新存档".into(),
            Some((_, old_sig)) if *old_sig != state.sig => format!("mod 签名变了 {old_sig} -> {}", state.sig),
            Some((old_st, _)) if old_st.size != st0.size => format!("大小变了 {} -> {}", old_st.size, st0.size),
            Some((old_st, _)) if old_st.mtime != st0.mtime => "修改时间变了".into(),
            Some(_) => format!("全局签名变了 {} -> {}", self.cache.sig, state.sig),
        }
    }

    /// 一个存档
    pub fn one(&mut self, state: &mut State, path: &Path) -> Outcome {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let Some(st0) = stamp(path) else { return Outcome::Failed("读不到文件信息".into()) };
        if self.cache.sig == state.sig && self.cache.saves.get(&name).is_some_and(|(s, sig)| *s == st0 && *sig == state.sig) {
            return Outcome::Unchanged;
        }
        let why_scan = self.miss_reason(state, &name, st0);
        let t0 = Instant::now();
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => return Outcome::Deferred(format!("读不了：{e}")),
        };
        if stamp(path) != Some(st0) {
            return Outcome::Deferred("读的时候文件在变".into());
        }
        let off = match save::split(&bytes) {
            Ok(o) => o,
            Err(e) => return self.give_up(state, &name, st0, e),
        };
        // 先流式扫一遍标记和表结构（不把几 GB 的正文整份解进内存；99% 的情况标记对得上，看完直接收工）
        let mut marks = Vec::new();
        let list_count = match save::scan_lists(
            &bytes,
            off,
            |id, js| refresh::ours(id, &PREFIXES).then(|| refresh::marker_of_text(js).unwrap_or_default()),
            |li, id, mark| {
                if let Some(m) = mark {
                    marks.push((id.to_string(), m, li));
                }
            },
        ) {
            Ok(n) => n,
            Err(e) => return self.give_up(state, &name, st0, e),
        };
        let t_read = t0.elapsed();
        // 没开大地图、存档里也没有标记：怎么都对得上，不用读 mod 里的定义
        let any_mark = marks.iter().any(|(_, m, _)| !m.is_empty());
        let bad = if !state.mods.is_loaded(BIGMAP) && !any_mark {
            Vec::new()
        } else {
            let expect = match state.expect(&mut self.cache) {
                Ok(e) => e,
                Err(e) => return Outcome::Failed(format!("读不出现在装着的英雄定义：{e}")),
            };
            mismatches(&marks, &expect)
        };
        if bad.is_empty() {
            drop(bytes);
            self.record(state, &name, st0);
            self.log.line(&format!(
                "{name}（{why_scan}）: {list_count} 张表、我们英雄的副本 {} 份，大地图标记和现在的 mod 对得上（大地图 mod {}），不动（{:.2} 秒）",
                marks.len(),
                if state.mods.is_loaded(BIGMAP) { "开着" } else { "没开" },
                t_read.as_secs_f64()
            ));
            return Outcome::Consistent;
        }
        let with_mark = marks.iter().filter(|(_, m, _)| !m.is_empty()).count();
        self.log.line(&format!(
            "{name}（{why_scan}）: 大地图标记对不上的英雄 {} 个（如 {}）；存档里带标记的副本 {with_mark} / {}，大地图 mod {}：刷新",
            bad.len(),
            bad.iter().take(5).cloned().collect::<Vec<_>>().join(" "),
            marks.len(),
            if state.mods.is_loaded(BIGMAP) { "开着" } else { "没开" }
        ));
        // 玩家已经进生涯了：刷了也换不上，连整份正文都不用解
        if !(self.allowed)() {
            return Outcome::Deferred("玩家已经离开标题画面：下次启动再刷".into());
        }
        let defs = match state.defs() {
            Ok(d) => d,
            Err(e) => return Outcome::Failed(format!("读不出现在装着的英雄定义：{e}")),
        };
        let head = bytes[..off].to_vec();
        let body = match save::body(&bytes, off) {
            Ok(b) => b,
            Err(e) => return self.give_up(state, &name, st0, e),
        };
        drop(bytes);
        let runs = match save::lists(&body) {
            Ok(r) => r,
            Err(e) => return self.give_up(state, &name, st0, e),
        };
        let dir = self.work_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return Outcome::Failed(format!("建不了 {}：{e}", dir.display()));
        }
        let tmp = dir.join(format!("{name}.tmp"));
        let backup = dir.join(format!("{name}.before"));
        // 新存档边换边压直接写进临时文件（不在内存里拼整份新正文）
        let mut applied = None;
        let written = std::fs::File::create(&tmp).map_err(|e| format!("建不了临时文件：{e}")).and_then(|mut f| {
            save::write_streaming(&mut f, &head, &mut |sink| {
                applied = Some(refresh::apply(&body, &runs, defs, &PREFIXES, sink)?);
                Ok(())
            })
        });
        let body_len = body.len();
        drop(body);
        let (new_len, new_crc) = match written {
            Ok(x) => x,
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Outcome::Failed(e);
            }
        };
        let applied = applied.unwrap_or_default();
        if applied.replaced == 0 {
            let _ = std::fs::remove_file(&tmp);
            self.record(state, &name, st0);
            return Outcome::Consistent;
        }
        let check = std::fs::read(&tmp).map_err(|e| e.to_string()).and_then(|b| {
            let len = b.len();
            save::verify_streaming(&b, &head, new_len, new_crc).map(|_| len)
        });
        let out_len = match check {
            Ok(n) => n,
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Outcome::Failed(format!("写出的新存档读回核对不过：{e}"));
            }
        };
        // 原存档备份（每个存档留最近一次刷新前的那份）
        if stamp(path) != Some(st0) {
            let _ = std::fs::remove_file(&tmp);
            return Outcome::Deferred("刷新的时候存档被改了".into());
        }
        if let Err(e) = std::fs::copy(path, &backup) {
            let _ = std::fs::remove_file(&tmp);
            return Outcome::Failed(format!("备份不了原存档：{e}"));
        }
        if stamp(&backup).map(|s| s.size) != Some(st0.size) {
            let _ = std::fs::remove_file(&tmp);
            return Outcome::Failed("备份的大小不对".into());
        }
        if !(self.allowed)() || stamp(path) != Some(st0) {
            let _ = std::fs::remove_file(&tmp);
            return Outcome::Deferred("玩家已经离开标题画面（或存档被改了）：下次启动再刷".into());
        }
        if let Err(e) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            return Outcome::Deferred(format!("换不了存档文件：{e}"));
        }
        if let Some(st1) = stamp(path) {
            self.record(state, &name, st1);
        }
        let n = applied.replaced;
        self.log.line(&format!(
            "{name}: 换了 {n} 份副本（{} 个英雄；没打补丁的是第 {} 张表），正文 {body_len} -> {new_len} 字节，文件 {} -> {out_len} 字节，读回核对过；原存档备份在 {}（共 {:.1} 秒）",
            applied.report.len(),
            applied.base,
            st0.size,
            backup.display(),
            t0.elapsed().as_secs_f64()
        ));
        if !applied.missing.is_empty() {
            self.log.line(&format!("{name}: 存档里有、现在没装的我们英雄（不动）：{}", applied.missing.join(" ")));
        }
        Outcome::Refreshed(n)
    }

    /// 读不懂的存档记下来，文件不变就不再试
    fn give_up(&mut self, state: &State, name: &str, st: Stamp, why: String) -> Outcome {
        self.record(state, name, st);
        Outcome::Failed(why)
    }

    fn record(&mut self, state: &State, name: &str, st: Stamp) {
        if self.cache.sig != state.sig {
            self.cache.sig = state.sig.clone();
            self.cache.expect.clear();
        }
        self.cache.saves.insert(name.to_string(), (st, state.sig.clone()));
    }
}

/// 整个一遍：每个存档看一下，要刷的刷
pub fn run(paths: &Paths, log: &mut Log, allowed: &dyn Fn() -> bool) -> Vec<(String, Outcome)> {
    let t0 = Instant::now();
    let work = paths.data.join(WORK_DIR);
    // 上次没换成的临时文件
    if let Ok(rd) = std::fs::read_dir(&work) {
        for e in rd.flatten() {
            if e.path().extension().is_some_and(|x| x == "tmp") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let saves = save_files(&paths.data);
    if saves.is_empty() {
        return Vec::new();
    }
    let mods = match Mods::discover(&paths.game, paths.workshop.as_deref()) {
        Ok(m) => m,
        Err(e) => {
            log.line(&format!("读不了 mod 列表，这次不查存档：{e}"));
            return Vec::new();
        }
    };
    let mut state = State::new(&mods);
    let cache = Cache::load(&work.join("cache.txt"));
    let mut pass = Pass { paths, log, cache, allowed };
    let mut out = Vec::new();
    for p in &saves {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let r = pass.one(&mut state, p);
        match &r {
            Outcome::Unchanged | Outcome::Consistent | Outcome::Refreshed(_) => {}
            Outcome::Deferred(why) => pass.log.line(&format!("{name}: 这次没换：{why}")),
            Outcome::Failed(why) => pass.log.line(&format!("{name}: 没刷：{why}")),
        }
        out.push((name, r));
    }
    if out.iter().any(|(_, r)| *r != Outcome::Unchanged) || pass.cache.sig != state.sig {
        let sig = state.sig.clone();
        pass.cache.sig = sig.clone();
        pass.cache.saves.retain(|_, (_, s)| *s == sig);
        let _ = std::fs::create_dir_all(&work);
        if let Err(e) = pass.cache.store(&pass.cache_path()) {
            pass.log.line(&format!("记不下 cache.txt：{e}"));
        }
        pass.log.line(&format!("查完 {} 个存档（sig {}，{:.2} 秒）", out.len(), state.sig, t0.elapsed().as_secs_f64()));
    } else {
        pass.log.line(&format!(
            "查完 {} 个存档：都没变，按缓存跳过（sig {}，{:.2} 秒）",
            out.len(),
            state.sig,
            t0.elapsed().as_secs_f64()
        ));
    }
    out
}

/// 游戏里：起一个后台线程跑一遍（每个进程只跑一次）
pub fn start() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let Some(paths) = Paths::from_process() else { return };
        let _ = std::thread::Builder::new().name("league_save_sync".into()).spawn(move || {
            lower_priority();
            let started = Instant::now();
            let mut log = Log::open(&paths.data);
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // 启动后半小时还没轮到换文件就算了（正常几秒）
                let allowed = move || swap_allowed() && started.elapsed().as_secs() < 1800;
                run(&paths, &mut log, &allowed)
            }));
            if r.is_err() {
                log.line("存档对齐出错停下了（存档没动）");
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::tests::{put, sample_game, TempDir};
    use crate::save;

    /// 一个生涯存档：两张表，里面有 league_ahri、league_garen、别人的英雄、没装的 ragnarok_x
    fn sample_save(marked: bool) -> Vec<u8> {
        let m = if marked { ",\"rift_skill\":130" } else { "" };
        let ahri = format!(",\"range\":{},\"passive\":{{\"params\":{{\"a\":1{m}}}}},\"stat\":{{\"hp\":100}}", if marked { 130 } else { 100 });
        let ahri2 = ahri.replace("\"hp\":100", "\"hp\":90");
        let garen = format!(",\"range\":{},\"passive\":{{\"params\":{{{}}}}}", if marked { 16 } else { 12 }, m.trim_start_matches(','));
        let body = save::tests::body_of(&[
            &[("league_ahri", &ahri), ("base_x", ""), ("league_garen", &garen), ("ragnarok_x", ",\"range\":5")],
            &[("league_ahri", &ahri2), ("base_x", ""), ("league_garen", &garen), ("ragnarok_x", ",\"range\":5")],
        ]);
        save::tests::save_of(&body)
    }

    fn data_with(t: &TempDir, save: &[u8]) -> Paths {
        let data = t.0.join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("save_1.data"), save).unwrap();
        std::fs::write(data.join("save_1.data.bak"), b"old").unwrap();
        Paths { data, game: t.0.clone(), workshop: None }
    }

    fn copies(file: &[u8]) -> Vec<String> {
        let off = save::split(file).unwrap();
        let body = save::body(file, off).unwrap();
        save::lists(&body).unwrap().iter().flatten().map(|e| String::from_utf8(e.json(&body).to_vec()).unwrap()).collect()
    }

    #[test]
    fn bigmap_on_refreshes_an_old_career_then_leaves_it() {
        let t = TempDir::new("on");
        sample_game(&t.0, true);
        let paths = data_with(&t, &sample_save(false));
        let mut log = Log::quiet();
        let r = run(&paths, &mut log, &|| true);
        assert_eq!(r, vec![("save_1.data".to_string(), Outcome::Refreshed(4))]);
        let now = std::fs::read(paths.data.join("save_1.data")).unwrap();
        let c = copies(&now);
        assert_eq!(c[0], "{\"id\":\"league_ahri\",\"range\":130,\"passive\":{\"params\":{\"a\":1,\"rift_skill\":130}},\"stat\":{\"hp\":100}}");
        // 第二张表打过补丁：hp 90 留着
        assert_eq!(c[4], "{\"id\":\"league_ahri\",\"range\":130,\"passive\":{\"params\":{\"a\":1,\"rift_skill\":130}},\"stat\":{\"hp\":90}}");
        assert_eq!(c[2], "{\"id\":\"league_garen\",\"range\":16,\"passive\":{\"params\":{\"rift_skill\":130}}}");
        assert_eq!(c[3], "{\"id\":\"ragnarok_x\",\"range\":5}");
        assert_eq!(c[1], "{\"id\":\"base_x\"}");
        assert_eq!(std::fs::read(paths.data.join("save_1.data.bak")).unwrap(), b"old");
        assert_eq!(std::fs::read(paths.data.join("league_save_sync/save_1.data.before")).unwrap(), sample_save(false));
        // 再跑：没变，不解压
        assert_eq!(run(&paths, &mut log, &|| true), vec![("save_1.data".to_string(), Outcome::Unchanged)]);
        // 存档变了（游戏存过）但标记对得上：不动
        std::fs::write(paths.data.join("save_1.data"), &now).unwrap();
        assert_eq!(run(&paths, &mut log, &|| true), vec![("save_1.data".to_string(), Outcome::Consistent)]);
    }

    #[test]
    fn bigmap_off_turns_it_back_and_never_touches_unmarked_saves() {
        let t = TempDir::new("off");
        sample_game(&t.0, false);
        let paths = data_with(&t, &sample_save(true));
        let mut log = Log::quiet();
        let r = run(&paths, &mut log, &|| true);
        assert_eq!(r, vec![("save_1.data".to_string(), Outcome::Refreshed(4))]);
        let c = copies(&std::fs::read(paths.data.join("save_1.data")).unwrap());
        assert_eq!(c[0], "{\"id\":\"league_ahri\",\"range\":100,\"passive\":{\"params\":{\"a\":1}},\"stat\":{\"hp\":100}}");
        assert_eq!(c[2], "{\"id\":\"league_garen\",\"range\":12,\"passive\":{\"params\":{}}}");

        // 没开大地图、存档也没标记：一眼看完，不读英雄定义（这里把 mods 里的定义弄坏了也不影响）
        let t2 = TempDir::new("plain");
        sample_game(&t2.0, false);
        put(&t2.0.join("mods/league/champion/league_ahri.data_champion"), "{broken");
        let plain = sample_save(false);
        let paths2 = data_with(&t2, &plain);
        assert_eq!(run(&paths2, &mut log, &|| true), vec![("save_1.data".to_string(), Outcome::Consistent)]);
        assert_eq!(std::fs::read(paths2.data.join("save_1.data")).unwrap(), plain);
    }

    #[test]
    fn past_the_title_screen_nothing_is_swapped() {
        let t = TempDir::new("late");
        sample_game(&t.0, true);
        let old = sample_save(false);
        let paths = data_with(&t, &old);
        let mut log = Log::quiet();
        let r = run(&paths, &mut log, &|| false);
        assert!(matches!(r[0].1, Outcome::Deferred(_)));
        assert_eq!(std::fs::read(paths.data.join("save_1.data")).unwrap(), old);
        assert!(!paths.data.join("league_save_sync/save_1.data.tmp").exists());
        // 下次启动照样刷
        assert_eq!(run(&paths, &mut log, &|| true)[0].1, Outcome::Refreshed(4));
    }

    #[test]
    fn scene_gate() {
        let mut g = 0u8;
        for (code, want) in [(None, 0), (Some(0), 0), (Some(1), 1), (Some(1), 1), (Some(0), 2), (Some(1), 2)] {
            g = gate_after(g, code);
            assert_eq!(g, want, "{code:?}");
        }
        assert_eq!(gate_after(0, Some(4)), 2);
        assert_eq!(gate_after(1, Some(3)), 2);
    }

    #[test]
    fn signature_ignores_mods_json_noise_and_unrelated_mods_but_catches_hero_edits() {
        let t = TempDir::new("sig");
        sample_game(&t.0, true);
        let paths = data_with(&t, &sample_save(true));
        let mut log = Log::open(&paths.data);
        assert_eq!(run(&paths, &mut log, &|| true), vec![("save_1.data".to_string(), Outcome::Consistent)]);
        assert_eq!(run(&paths, &mut log, &|| true), vec![("save_1.data".to_string(), Outcome::Unchanged)]);

        // 0.8.1 改写 mods.json 里的工坊记录、存档校验签名和格式空白，再加一个启用了且自己写日志的无关装备 mod、以及我们包里无关目录写文件：
        // 都不影响我们英雄定义，缓存照样直接命中跳过
        put(&t.0.join("mods/item_tweak/mod.mod_info"), &crate::mods::tests::info("item_tweak", &["base"]));
        put(&t.0.join("mods/item_tweak/logs/runtime.log"), "changed every launch");
        put(&t.0.join("mods/league_addons/logs/debug.txt"), "runtime note");
        put(&t.0.join("mods/league/ui_sheets/icon.bin"), "png");
        put(
            &t.0.join("config/game/mods.json"),
            "{\n  \"enabled_mods\": [\"league_addons\", \"league_bigmap\", \"item_tweak\"],\n  \
               \"known_workshop_items\": [3808793258, 3813786493],\n  \
               \"accepted_save_mod_mismatch_warnings\": [{\"save_name\": \"save_1.data\", \"saved_mod_signature\": \"abc\"}]\n}",
        );
        assert_eq!(run(&paths, &mut log, &|| true), vec![("save_1.data".to_string(), Outcome::Unchanged)]);

        // 真改了我们英雄的 merge / 定义文件（原地改内容）：签名立刻变化，触发重查并刷新，日志记下签名变了的原因
        put(&t.0.join("mods/league_bigmap/merge/league_ahri.json"), "{\"range\":140,\"passive\":{\"params\":{\"rift_skill\":140}}}");
        assert_eq!(run(&paths, &mut log, &|| true), vec![("save_1.data".to_string(), Outcome::Refreshed(2))]);
        let log_text = std::fs::read_to_string(paths.data.join("league_save_sync.log")).unwrap();
        assert!(log_text.contains("按缓存跳过"), "{log_text}");
        assert!(log_text.contains("mod 签名变了"), "{log_text}");
    }
}
