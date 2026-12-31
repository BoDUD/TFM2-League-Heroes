//! 装着的 mod 里我们英雄现在的定义（refresh_save_heroes.py 的 installed()），多认了创意工坊：
//!
//! - mod 从哪来：游戏目录的 mods\<文件夹>（本地），和 <steamapps>\workshop\content\3009300\<物品> 的根目录或下一层子文件夹
//!   （创意工坊，游戏日志 "Workshop item ... has no mod.mod_info at the install root or in one-level child folders"）。
//!   同一个 mod id 本地的盖过创意工坊的。
//! - 哪些算加载：游戏目录 config\game\mods.json 的 enabled_mods，加上它们一层层依赖的（主包 league 不在列表里，是附加包把它
//!   带进来的）。
//! - asset/<mod id>/<路径> 指那个 mod 文件夹里的 <路径>。
//! - 一个英雄的定义：加载的 mod 里 champion\<id>.data_champion；有 mod 用 "override" 把它换成别的文件就用那个（两个 mod
//!   都换时，依赖另一个的那个赢）；再把指向这个文件的 "merge" 叠上去（对象逐键合并，别的整个换掉；目标文件不在就跳过，
//!   游戏也跳过）。
//!
//! 只管 id 以 prefixes 开头的英雄：别人的包有歧义不拦我们（Python 版碰到任何英雄有歧义都整个停下）。

use crate::json::{self, Obj, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ModInfo {
    pub id: String,
    pub version: String,
    pub deps: Vec<String>,
    pub dir: PathBuf,
    pub workshop: bool,
}

#[derive(Debug, Default)]
pub struct Mods {
    /// mod id -> 用的那份
    pub by_id: HashMap<String, ModInfo>,
    /// 有两份以上、分不清用哪份的 mod id（本地两份，或者没有本地、创意工坊两份）
    pub ambiguous: HashMap<String, Vec<PathBuf>>,
    /// 游戏会加载的 mod id（mods.json 的 enabled_mods 加依赖）
    pub loaded: HashSet<String>,
    /// mods.json 原文（签名用）
    pub mods_json: Vec<u8>,
}

fn read_info(dir: &Path, workshop: bool) -> Option<ModInfo> {
    let text = std::fs::read(dir.join("mod.mod_info")).ok()?;
    let v = json::parse_bytes(&text).ok()?;
    let id = match v.get("mod_id") {
        Some(Value::Str(s)) => s.clone(),
        _ => return None,
    };
    let version = match v.get("version") {
        Some(Value::Str(s)) => s.clone(),
        _ => String::new(),
    };
    let deps = match v.get("dependencies") {
        Some(Value::Arr(a)) => a
            .iter()
            .filter_map(|d| match d.get("mod_id") {
                Some(Value::Str(s)) => Some(s.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    Some(ModInfo { id, version, deps, dir: dir.to_path_buf(), workshop })
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect(),
        Err(_) => Vec::new(),
    };
    out.sort();
    out
}

impl Mods {
    /// game：游戏目录（里面有 mods 和 config\game\mods.json）；workshop：创意工坊的 content\3009300（None = 不看）
    pub fn discover(game: &Path, workshop: Option<&Path>) -> Result<Mods, String> {
        let mut local: HashMap<String, Vec<ModInfo>> = HashMap::new();
        for d in subdirs(&game.join("mods")) {
            if let Some(info) = read_info(&d, false) {
                local.entry(info.id.clone()).or_default().push(info);
            }
        }
        let mut shop: HashMap<String, Vec<ModInfo>> = HashMap::new();
        if let Some(w) = workshop {
            for item in subdirs(w) {
                if item.join("mod.mod_info").is_file() {
                    if let Some(info) = read_info(&item, true) {
                        shop.entry(info.id.clone()).or_default().push(info);
                    }
                    continue;
                }
                for child in subdirs(&item) {
                    if let Some(info) = read_info(&child, true) {
                        shop.entry(info.id.clone()).or_default().push(info);
                    }
                }
            }
        }
        let mut mods = Mods::default();
        let ids: HashSet<String> = local.keys().chain(shop.keys()).cloned().collect();
        for id in ids {
            let cands = match local.get(&id) {
                Some(l) => l.clone(),
                None => shop.get(&id).cloned().unwrap_or_default(),
            };
            if cands.len() == 1 {
                mods.by_id.insert(id, cands.into_iter().next().unwrap());
            } else {
                mods.ambiguous.insert(id, cands.into_iter().map(|c| c.dir).collect());
            }
        }
        let cfg = game.join("config").join("game").join("mods.json");
        mods.mods_json = std::fs::read(&cfg).map_err(|e| format!("读不了 {}：{e}", cfg.display()))?;
        let enabled = match json::parse_bytes(&mods.mods_json)?.get("enabled_mods") {
            Some(Value::Arr(a)) => a
                .iter()
                .filter_map(|v| match v {
                    Value::Str(s) => Some(s.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            _ => return Err(format!("{} 里没有 enabled_mods", cfg.display())),
        };
        let mut todo = enabled;
        let mut seen = HashSet::new();
        while let Some(m) = todo.pop() {
            if seen.insert(m.clone()) {
                if let Some(info) = mods.by_id.get(&m) {
                    todo.extend(info.deps.iter().cloned());
                }
            }
        }
        mods.loaded = seen.into_iter().filter(|m| mods.by_id.contains_key(m) || mods.ambiguous.contains_key(m)).collect();
        Ok(mods)
    }

    pub fn is_loaded(&self, id: &str) -> bool {
        self.loaded.contains(id) && self.by_id.contains_key(id)
    }

    /// 加载的、分不清用哪份的 mod
    pub fn loaded_ambiguous(&self) -> Vec<String> {
        let mut v: Vec<String> = self.ambiguous.keys().filter(|m| self.loaded.contains(*m)).cloned().collect();
        v.sort();
        v
    }

    /// 加载的 mod，按 id 排好
    pub fn loaded_sorted(&self) -> Vec<&ModInfo> {
        let mut v: Vec<&ModInfo> = self.loaded.iter().filter_map(|m| self.by_id.get(m)).collect();
        v.sort_by(|a, b| a.id.cmp(&b.id));
        v
    }

    /// a 是不是（一层层地）依赖 b
    pub fn depends_on(&self, a: &str, b: &str) -> bool {
        let mut todo: Vec<String> = self.by_id.get(a).map(|i| i.deps.clone()).unwrap_or_default();
        let mut seen = HashSet::new();
        while let Some(m) = todo.pop() {
            if m == b {
                return true;
            }
            if seen.insert(m.clone()) {
                if let Some(i) = self.by_id.get(&m) {
                    todo.extend(i.deps.iter().cloned());
                }
            }
        }
        false
    }

    /// asset/<mod id>/<路径> 加上 ext 的文件（不管加不加载）：(文件, mod id)
    fn asset_file(&self, asset: &str, ext: &str) -> Option<(PathBuf, String)> {
        let mut parts = asset.split('/').skip(1);
        let id = parts.next()?;
        let info = self.by_id.get(id)?;
        let rest: Vec<&str> = parts.collect();
        if rest.is_empty() {
            return None;
        }
        let mut p = info.dir.clone();
        for (n, part) in rest.iter().enumerate() {
            if n + 1 == rest.len() {
                p.push(format!("{part}{ext}"));
            } else {
                p.push(part);
            }
        }
        p.is_file().then(|| (p, id.to_string()))
    }

    /// 加载的 mod 里，asset 加上这些扩展名之一的文件
    fn present(&self, asset: &str, exts: &[&str]) -> Vec<(PathBuf, String)> {
        exts.iter().filter_map(|ext| self.asset_file(asset, ext)).filter(|(_, id)| self.is_loaded(id)).collect()
    }
}

/// 比较路径用（Windows 不分大小写、两种斜杠）
fn norm(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").to_lowercase()
}

fn champion_id(file: &Path) -> Option<String> {
    let name = file.file_name()?.to_string_lossy().to_string();
    Some(name.split('.').next().unwrap_or("").to_string())
}

fn ours(cid: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| cid.starts_with(p))
}

pub fn read_json_file(p: &Path) -> Result<Value, String> {
    let b = std::fs::read(p).map_err(|e| format!("读不了 {}：{e}", p.display()))?;
    json::parse_bytes(&b).map_err(|e| format!("{}：{e}", p.display()))
}

/// 游戏套 "merge" 的规则：两边都是对象就逐键合并（源里多的键加在后面），别的整个换成源的
pub fn merged(target: &Value, source: &Value) -> Value {
    match (target, source) {
        (Value::Obj(t), Value::Obj(s)) => {
            let mut out: Obj = t.clone();
            for (k, v) in s.iter() {
                let nv = match t.get(k) {
                    Some(tv) => merged(tv, v),
                    None => v.clone(),
                };
                out.insert(k, nv);
            }
            Value::Obj(out)
        }
        _ => source.clone(),
    }
}

#[derive(Clone, Debug)]
pub struct Def {
    /// 最后叠上去的那个文件（报告用）
    pub file: PathBuf,
    pub json: Value,
}

/// 我们英雄现在的定义：id -> 定义
pub fn installed(mods: &Mods, prefixes: &[&str]) -> Result<HashMap<String, Def>, String> {
    let amb = mods.loaded_ambiguous();
    if !amb.is_empty() {
        return Err(format!("这些加载的 mod 有两份以上、分不清游戏用哪份：{}", amb.join(", ")));
    }
    let mut files: HashMap<String, Vec<(PathBuf, String)>> = HashMap::new();
    let mut over: HashMap<String, Vec<(PathBuf, String)>> = HashMap::new();
    let mut merges: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for info in mods.loaded_sorted() {
        if let Ok(rd) = std::fs::read_dir(info.dir.join("champion")) {
            let mut names: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
            names.sort();
            for p in names {
                let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                if !name.ends_with(".data_champion") || name.starts_with('.') || !p.is_file() {
                    continue;
                }
                let cid = champion_id(&p).unwrap_or_default();
                if ours(&cid, prefixes) {
                    files.entry(cid).or_default().push((p, info.id.clone()));
                }
            }
        }
        let oi = info.dir.join("mod.override_info");
        if !oi.is_file() {
            continue;
        }
        let table = read_json_file(&oi)?;
        let Some(table) = table.as_obj() else { continue };
        for (asset, v) in table.iter() {
            let Some(entry) = v.as_obj() else { continue };
            let kind = match entry.get("type") {
                Some(Value::Str(s)) => s.as_str(),
                _ => continue,
            };
            let remap = match entry.get("remapping") {
                Some(Value::Str(s)) => s.as_str(),
                _ => "",
            };
            if kind == "merge" {
                let target = mods.present(asset, &[".data_champion"]);
                if target.is_empty() {
                    continue; // 目标不在：游戏跳过这条
                }
                if !target.iter().any(|(p, _)| champion_id(p).is_some_and(|c| ours(&c, prefixes))) {
                    continue;
                }
                let src = mods.present(remap, &[".json", ".data_champion"]);
                if target.len() != 1 || src.len() != 1 {
                    return Err(format!("{}：{asset} <- {remap}：目标 {} 个、源 {} 个", oi.display(), target.len(), src.len()));
                }
                merges.entry(norm(&target[0].0)).or_default().push(src[0].0.clone());
                continue;
            }
            if kind != "override" || !asset.contains("/champion/") {
                continue;
            }
            let cid = asset.rsplit('/').next().unwrap_or("");
            if !ours(cid, prefixes) {
                continue;
            }
            match mods.asset_file(remap, ".data_champion") {
                Some(hit) => over.entry(cid.to_string()).or_default().push(hit),
                None => return Err(format!("{}：{asset} 换成 {remap}，找不到这个文件", oi.display())),
            }
        }
    }
    let mut cids: Vec<&String> = files.keys().chain(over.keys()).collect();
    cids.sort();
    cids.dedup();
    let mut out = HashMap::new();
    for cid in cids {
        let mut pick: Vec<(PathBuf, String)> = over.get(cid).or_else(|| files.get(cid)).cloned().unwrap_or_default();
        if pick.len() > 1 && over.contains_key(cid) {
            let top: Vec<(PathBuf, String)> = pick
                .iter()
                .filter(|(p, owner)| pick.iter().all(|(q, other)| q == p || mods.depends_on(owner, other)))
                .cloned()
                .collect();
            if top.len() == 1 {
                pick = top;
            }
        }
        if pick.len() != 1 {
            let list: Vec<String> = pick.iter().map(|(p, _)| p.display().to_string()).collect();
            return Err(format!("{cid}：{} 份定义：{}", pick.len(), list.join(", ")));
        }
        let mut f = pick[0].0.clone();
        let mut hero = read_json_file(&f)?;
        let folded = merges.get(&norm(&f)).cloned().unwrap_or_default();
        if folded.len() > 1 {
            return Err(format!("{cid}：{} 条 merge 指向 {}", folded.len(), f.display()));
        }
        for src in folded {
            hero = merged(&hero, &read_json_file(&src)?);
            f = src;
        }
        out.insert(cid.clone(), Def { file: f, json: hero });
    }
    Ok(out)
}

fn meta_stamp(meta: std::io::Result<std::fs::Metadata>) -> Option<(u64, u128)> {
    let m = meta.ok()?;
    if !m.is_file() {
        return None;
    }
    let mtime = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    Some((m.len(), mtime))
}

fn path_stamp_text(p: &Path) -> String {
    match meta_stamp(std::fs::metadata(p)) {
        Some((size, mtime)) => format!("{size} {mtime}"),
        None => "-".into(),
    }
}

/// 喂给签名的输入：只纳入真会影响 [`installed`] 结果和大地图开关的内容（我们英雄的 `.data_champion`、指向它们的 `override` / `merge`
/// 规则和目标文件、相关包之间的依赖关系，以及加载包是否有重名歧义）。
/// `mods.json` 里的工坊同步记录 / 存档校验签名、无关 mod 的开关或任何 mod 在自己子目录写运行文件都不会改变签名。
pub fn signature_inputs(mods: &Mods, prefixes: &[&str], bigmap: &str, eat: &mut dyn FnMut(&[u8])) {
    eat(if mods.is_loaded(bigmap) { b"bigmap:1" } else { b"bigmap:0" });
    for m in mods.loaded_ambiguous() {
        eat(b"amb:");
        eat(m.as_bytes());
    }
    let mut owners = std::collections::BTreeSet::new();
    for info in mods.loaded_sorted() {
        if let Ok(rd) = std::fs::read_dir(info.dir.join("champion")) {
            let mut champs: Vec<(String, u64, u128)> = Vec::new();
            for e in rd.flatten() {
                let raw = e.file_name();
                let name = raw.to_string_lossy().to_string();
                let lower = name.to_lowercase();
                if !lower.ends_with(".data_champion") || lower.starts_with('.') {
                    continue;
                }
                let cid = name.split('.').next().unwrap_or("");
                if !ours(cid, prefixes) {
                    continue;
                }
                let st = if e.file_type().is_ok_and(|t| t.is_file()) {
                    meta_stamp(e.metadata())
                } else {
                    meta_stamp(std::fs::metadata(e.path()))
                };
                if let Some((size, mtime)) = st {
                    champs.push((name, size, mtime));
                }
            }
            champs.sort();
            if !champs.is_empty() {
                owners.insert(info.id.clone());
                for (name, size, mtime) in champs {
                    eat(b"champ:");
                    eat(info.id.as_bytes());
                    eat(norm(&info.dir).as_bytes());
                    eat(name.as_bytes());
                    eat(format!("{size} {mtime}").as_bytes());
                }
            }
        }
        let oi = info.dir.join("mod.override_info");
        if !oi.is_file() {
            continue;
        }
        let table = match read_json_file(&oi) {
            Ok(v) => v,
            Err(_) => {
                // 加载的 mod 里坏了的 mod.override_info 会让 installed() 报错停下，修好以后签名要变
                eat(b"oi_err:");
                eat(info.id.as_bytes());
                eat(path_stamp_text(&oi).as_bytes());
                continue;
            }
        };
        let Some(table) = table.as_obj() else { continue };
        for (asset, v) in table.iter() {
            let Some(entry) = v.as_obj() else { continue };
            let kind = match entry.get("type") {
                Some(Value::Str(s)) => s.as_str(),
                _ => continue,
            };
            let remap = match entry.get("remapping") {
                Some(Value::Str(s)) => s.as_str(),
                _ => "",
            };
            if kind == "merge" {
                let target = mods.present(asset, &[".data_champion"]);
                if target.is_empty() || !target.iter().any(|(p, _)| champion_id(p).is_some_and(|c| ours(&c, prefixes))) {
                    continue;
                }
                owners.insert(info.id.clone());
                eat(b"merge:");
                eat(info.id.as_bytes());
                eat(asset.as_bytes());
                eat(remap.as_bytes());
                eat(&(target.len() as u64).to_le_bytes());
                for (tp, tid) in &target {
                    owners.insert(tid.clone());
                    eat(tid.as_bytes());
                    eat(norm(tp).as_bytes());
                    eat(path_stamp_text(tp).as_bytes());
                }
                let src = mods.present(remap, &[".json", ".data_champion"]);
                eat(&(src.len() as u64).to_le_bytes());
                for (sp, sid) in &src {
                    owners.insert(sid.clone());
                    eat(sid.as_bytes());
                    eat(norm(sp).as_bytes());
                    eat(path_stamp_text(sp).as_bytes());
                }
                continue;
            }
            if kind != "override" || !asset.contains("/champion/") {
                continue;
            }
            let cid = asset.rsplit('/').next().unwrap_or("");
            if !ours(cid, prefixes) {
                continue;
            }
            owners.insert(info.id.clone());
            eat(b"over:");
            eat(info.id.as_bytes());
            eat(asset.as_bytes());
            eat(remap.as_bytes());
            match mods.asset_file(remap, ".data_champion") {
                Some((hp, hid)) => {
                    owners.insert(hid.clone());
                    eat(hid.as_bytes());
                    eat(norm(&hp).as_bytes());
                    eat(path_stamp_text(&hp).as_bytes());
                }
                None => eat(b"missing"),
            }
        }
    }
    for a in &owners {
        for b in &owners {
            if a != b && mods.depends_on(a, b) {
                eat(b"dep:");
                eat(a.as_bytes());
                eat(b.as_bytes());
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) struct TempDir(pub PathBuf);
    impl TempDir {
        pub(crate) fn new(tag: &str) -> TempDir {
            let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let p = std::env::temp_dir().join(format!("save_sync_{tag}_{}_{n}", std::process::id()));
            std::fs::create_dir_all(&p).unwrap();
            TempDir(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn put(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    pub(crate) fn info(id: &str, deps: &[&str]) -> String {
        let deps: Vec<String> = deps.iter().map(|d| format!("{{\"mod_id\":\"{d}\",\"version\":\">=0\"}}")).collect();
        format!("{{\"mod_id\":\"{id}\",\"version\":\"1.0.0\",\"dependencies\":[{}]}}", deps.join(","))
    }

    /// 一个小游戏目录：league 带两个英雄，addons 换掉其中一个，bigmap 往两个英雄上 merge，另有一个没启用的包
    pub(crate) fn sample_game(root: &Path, bigmap_on: bool) {
        let m = root.join("mods");
        put(&m.join("league/mod.mod_info"), &info("league", &["base"]));
        put(&m.join("league/champion/league_ahri.data_champion"), "\u{feff}{\"id\":\"league_ahri\",\"range\":100,\"passive\":{\"params\":{\"a\":1}},\"stat\":{\"hp\":100},\"view_effects\":[1]}");
        put(&m.join("league/champion/league_garen.data_champion"), "{\"id\":\"league_garen\",\"range\":10}");
        put(&m.join("league_addons/mod.mod_info"), &info("league_addons", &["base", "league"]));
        put(&m.join("league_addons/override/league_garen.data_champion"), "{\"id\":\"league_garen\",\"range\":12,\"passive\":{\"params\":{}}}");
        put(
            &m.join("league_addons/mod.override_info"),
            "{\"asset/league/champion/league_garen\":{\"type\":\"override\",\"remapping\":\"asset/league_addons/override/league_garen\"}}",
        );
        put(&m.join("league_bigmap/mod.mod_info"), &info("league_bigmap", &["base", "league", "league_addons"]));
        put(&m.join("league_bigmap/merge/league_ahri.json"), "{\"range\":130,\"passive\":{\"params\":{\"rift_skill\":130}}}");
        put(&m.join("league_bigmap/merge/league_garen.json"), "{\"range\":16,\"passive\":{\"params\":{\"rift_skill\":130}}}");
        put(&m.join("league_bigmap/merge/ragnarok_x.json"), "{\"range\":1}");
        put(
            &m.join("league_bigmap/mod.override_info"),
            "{\"asset/league/champion/league_ahri\":{\"type\":\"merge\",\"remapping\":\"asset/league_bigmap/merge/league_ahri\"},\
              \"asset/league_addons/override/league_garen\":{\"type\":\"merge\",\"remapping\":\"asset/league_bigmap/merge/league_garen\"},\
              \"asset/ragnarok/champion/ragnarok_x\":{\"type\":\"merge\",\"remapping\":\"asset/league_bigmap/merge/ragnarok_x\"}}",
        );
        put(&m.join("ragnarok/mod.mod_info"), &info("ragnarok", &["base"]));
        put(&m.join("ragnarok/champion/ragnarok_x.data_champion"), "{\"id\":\"ragnarok_x\",\"range\":5}");
        let enabled = if bigmap_on { "\"league_addons\",\"league_bigmap\"" } else { "\"league_addons\"" };
        put(&root.join("config/game/mods.json"), &format!("{{\"enabled_mods\":[{enabled}]}}"));
    }

    #[test]
    fn resolves_overrides_merges_and_loaded_mods() {
        let t = TempDir::new("mods");
        sample_game(&t.0, true);
        let mods = Mods::discover(&t.0, None).unwrap();
        assert!(mods.is_loaded("league") && mods.is_loaded("league_bigmap") && !mods.is_loaded("ragnarok"));
        let defs = installed(&mods, &["league_", "ragnarok_"]).unwrap();
        assert_eq!(defs.len(), 2);
        assert_eq!(
            json::to_py_json(&defs["league_ahri"].json),
            "{\"id\":\"league_ahri\",\"range\":130,\"passive\":{\"params\":{\"a\":1,\"rift_skill\":130}},\"stat\":{\"hp\":100},\"view_effects\":[1]}"
        );
        assert_eq!(json::to_py_json(&defs["league_garen"].json), "{\"id\":\"league_garen\",\"range\":16,\"passive\":{\"params\":{\"rift_skill\":130}}}");

        sample_game(&t.0, false);
        let mods = Mods::discover(&t.0, None).unwrap();
        let defs = installed(&mods, &["league_"]).unwrap();
        assert_eq!(json::to_py_json(&defs["league_ahri"].json), "{\"id\":\"league_ahri\",\"range\":100,\"passive\":{\"params\":{\"a\":1}},\"stat\":{\"hp\":100},\"view_effects\":[1]}");
    }

    #[test]
    fn workshop_copies_lose_to_local_and_count_when_alone() {
        let t = TempDir::new("ws");
        sample_game(&t.0, true);
        let ws = t.0.join("workshop");
        // 创意工坊里也有一份 league（旧的），还有一个只在创意工坊的包（放在物品的子文件夹里）
        put(&ws.join("111/mod.mod_info"), &info("league", &["base"]));
        put(&ws.join("111/champion/league_ahri.data_champion"), "{\"id\":\"league_ahri\",\"range\":1}");
        put(&ws.join("222/pack/mod.mod_info"), &info("tft", &["base"]));
        put(&ws.join("222/pack/champion/tft_a.data_champion"), "{\"id\":\"tft_a\",\"range\":3}");
        put(&t.0.join("config/game/mods.json"), "{\"enabled_mods\":[\"league_addons\",\"league_bigmap\",\"tft\"]}");
        let mods = Mods::discover(&t.0, Some(&ws)).unwrap();
        assert!(!mods.by_id["league"].workshop && mods.by_id["tft"].workshop);
        let defs = installed(&mods, &["league_", "tft_"]).unwrap();
        assert_eq!(defs["league_ahri"].json.get("range").and_then(Value::as_int), Some(130));
        assert_eq!(defs["tft_a"].json.get("range").and_then(Value::as_int), Some(3));

        // 创意工坊里同一个 mod 两份、本地没有：分不清，停下
        put(&ws.join("333/mod.mod_info"), &info("tft", &["base"]));
        let mods = Mods::discover(&t.0, Some(&ws)).unwrap();
        assert!(installed(&mods, &["league_"]).is_err());
    }
}
