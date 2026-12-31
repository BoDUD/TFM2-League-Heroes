//! 把存档里我们英雄的副本换成现在装着的定义（refresh_save_heroes.py 的 is_default / differs / patched / base_list /
//! refreshed 和主循环，一样的规矩）：
//!
//! - 副本和定义有出入（定义里有的值副本没有或不一样，或者副本里有定义没写的非默认值）才换。
//! - 换成定义去掉 view_projectiles / view_effects / view_buffs，"id" 放最前面。
//! - 生涯打过的平衡补丁留着：没打补丁的那张表（stat、growth 和定义一样的英雄最多的那张）是基准，别的表里 stat / growth
//!   的整数值按「副本 / 基准」的比例乘到新值上（基准是 0 时按差值加）。
//! - 别的英雄、正文别的地方一字不动。

use crate::json::{self, Obj, Value};
use crate::mods::Def;
use crate::save::Entry;
use std::collections::{BTreeMap, HashMap};

const VIEW: [&str; 3] = ["view_projectiles", "view_effects", "view_buffs"];
const PATCHED: [&str; 2] = ["stat", "growth"];
/// 游戏写出时取第一个值、我们文件里不写的枚举（2026-11-01 查过，只有这一个）
const ENUM_DEFAULTS: [(&str, &str); 1] = [("attack_effect_type", "Target")];

pub fn ours(cid: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| cid.starts_with(p))
}

pub fn is_default(v: &Value, key: Option<&str>) -> bool {
    if let (Some(k), Value::Str(s)) = (key, v) {
        if ENUM_DEFAULTS.iter().any(|(ek, ev)| *ek == k && *ev == s) {
            return true;
        }
    }
    match v {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::Int(i) => *i == 0,
        Value::Float(f) => *f == 0.0,
        Value::Str(s) => s.is_empty(),
        Value::Arr(a) => a.is_empty(),
        Value::Obj(o) => o.iter().all(|(k, x)| is_default(x, Some(k))),
    }
}

/// 副本（游戏写出的全量 JSON）有没有说出新定义没说的东西
pub fn differs(new: &Value, copy: &Value) -> bool {
    match (new, copy) {
        (Value::Obj(n), Value::Obj(c)) => {
            let cl = c.lookup();
            if n.iter().any(|(k, v)| cl.get(k).is_none_or(|cv| differs(v, cv))) {
                return true;
            }
            let nl = n.lookup();
            c.iter().any(|(k, v)| nl.get(k).is_none() && !is_default(v, Some(k)))
        }
        (Value::Arr(n), Value::Arr(c)) => n.len() != c.len() || n.iter().zip(c).any(|(a, b)| differs(a, b)),
        _ => !new.py_eq(copy),
    }
}

/// Python 的 round()：最近的整数，正好一半时取偶数
fn py_round(x: f64) -> Result<Value, String> {
    if !x.is_finite() {
        return Err("补丁比例算出了无穷大或 NaN".into());
    }
    let r = x.round_ties_even();
    if r.abs() >= 1.0e38 {
        return Err("补丁比例算出的数太大".into());
    }
    Ok(Value::Int(r as i128))
}

fn num(v: &Value) -> Result<Num, String> {
    match v {
        Value::Int(_) | Value::Bool(_) => Ok(Num::I(v.as_int().unwrap())),
        Value::Float(f) => Ok(Num::F(*f)),
        _ => Err(format!("补丁要缩放的值不是数：{}", json::to_py_json(v))),
    }
}

#[derive(Clone, Copy)]
enum Num {
    I(i128),
    F(f64),
}

/// 定义里的这一节，生涯打过补丁的值（副本 != 基准）照同样的比例变
pub fn patched(now: &Obj, first: &Obj, copy: &Obj) -> Result<Obj, String> {
    let mut out = now.clone();
    let zero = Value::Int(0);
    for (k, c) in copy.iter() {
        let c0 = first.get(k).unwrap_or(&zero);
        if c.py_eq(c0) {
            continue;
        }
        let (Some(ci), Some(c0i)) = (c.as_int(), c0.as_int()) else { continue };
        let f = num(now.get(k).unwrap_or(&zero))?;
        let v = if c0i != 0 {
            // round(f * c / c0)：整数相乘是准的，再做真除法（两边都在 2^53 以内时和 Python 的 int / int 一样是正确舍入）
            let q = match f {
                Num::I(fi) => {
                    let p = fi.checked_mul(ci).ok_or("补丁比例相乘溢出")?;
                    p as f64 / c0i as f64
                }
                Num::F(ff) => ff * ci as f64 / c0i as f64,
            };
            py_round(q)?
        } else {
            match f {
                Num::I(fi) => Value::Int(fi + ci - c0i),
                Num::F(ff) => Value::Float(ff + ci as f64 - c0i as f64),
            }
        };
        out.insert(k, v);
    }
    Ok(out)
}

/// 新副本："id" 在最前，去掉 view_*，补丁按比例留着
pub fn refreshed(defn: &Value, first: &Value, copy: &Value) -> Result<Value, String> {
    let d = defn.as_obj().ok_or("英雄定义不是对象")?;
    let mut new = Obj::new();
    if let Some(id) = d.get("id") {
        new.insert("id", id.clone());
    }
    for (k, v) in d.iter() {
        if k != "id" && !VIEW.contains(&k) {
            new.insert(k, v.clone());
        }
    }
    for sec in PATCHED {
        if let (Some(Value::Obj(cs)), Some(Value::Obj(fs))) = (copy.get(sec), first.get(sec)) {
            let now = match new.get(sec) {
                None => Obj::new(),
                Some(Value::Obj(o)) => o.clone(),
                Some(_) => return Err(format!("定义里的 {sec} 不是对象")),
            };
            let p = patched(&now, fs, cs)?;
            new.insert(sec, Value::Obj(p));
        }
    }
    Ok(Value::Obj(new))
}

/// 没打补丁的那张表：stat 和 growth 和定义一样的我们英雄最多的那张（一样多取前面的）。返回 (表, 一样的个数)
pub fn base_list(runs: &[Vec<Entry>], body: &[u8], defs: &HashMap<String, Def>, prefixes: &[&str]) -> Result<(usize, usize), String> {
    let mut best: (usize, i64) = (0, -1);
    for (li, run) in runs.iter().enumerate() {
        let mut n = 0i64;
        for e in run {
            if !ours(&e.id, prefixes) {
                continue;
            }
            let Some(def) = defs.get(&e.id) else { continue };
            let copy = json::parse_bytes(e.json(body))?;
            let mut all = true;
            for sec in PATCHED {
                let Some(Value::Obj(cs)) = copy.get(sec) else {
                    all = false;
                    break;
                };
                let ds = def.json.get(sec);
                let items = match ds {
                    Some(v) if v.truthy() => v.as_obj().ok_or(format!("{} 的 {sec} 不是对象", e.id))?.clone(),
                    _ => Obj::new(),
                };
                let zero = Value::Int(0);
                if !items.iter().all(|(k, v)| cs.get(k).unwrap_or(&zero).py_eq(v)) {
                    all = false;
                    break;
                }
            }
            if all {
                n += 1;
            }
        }
        if n > best.1 {
            best = (li, n);
        }
    }
    Ok((best.0, best.1.max(0) as usize))
}

/// 换了什么
#[derive(Debug, Default)]
pub struct Applied {
    /// 换了几份副本
    pub replaced: usize,
    /// 英雄 -> 哪几张表的副本换了
    pub report: BTreeMap<String, Vec<usize>>,
    /// 存档里有、现在没装的我们英雄（不动）
    pub missing: Vec<String>,
    /// 没打补丁的那张表，和它里面 stat / growth 跟定义一样的我们英雄个数
    pub base: usize,
    pub base_matched: usize,
}

/// 换副本：新正文按顺序一段段交给 sink（不在内存里拼整份；存档正文能有好几百 MB）
pub fn apply(
    body: &[u8],
    runs: &[Vec<Entry>],
    defs: &HashMap<String, Def>,
    prefixes: &[&str],
    sink: &mut dyn FnMut(&[u8]) -> Result<(), String>,
) -> Result<Applied, String> {
    let (base, base_matched) = base_list(runs, body, defs, prefixes)?;
    // 基准表里我们英雄的 stat / growth（refreshed 只看这两节；同一英雄出现两次时后面的算，和 Python 的 dict 一样）
    let mut first: HashMap<&str, Value> = HashMap::new();
    for e in &runs[base] {
        if ours(&e.id, prefixes) {
            let copy = json::parse_bytes(e.json(body))?;
            let mut keep = Obj::new();
            for sec in PATCHED {
                if let Some(v) = copy.get(sec) {
                    keep.insert(sec, v.clone());
                }
            }
            first.insert(&e.id, Value::Obj(keep));
        }
    }
    let mut out = Applied { base, base_matched, ..Applied::default() };
    let mut missing = std::collections::BTreeSet::new();
    let mut prev = 0usize;
    for (li, run) in runs.iter().enumerate() {
        for e in run {
            if !ours(&e.id, prefixes) {
                continue;
            }
            let Some(def) = defs.get(&e.id) else {
                missing.insert(e.id.clone());
                continue;
            };
            let copy = json::parse_bytes(e.json(body))?;
            let new = refreshed(&def.json, first.get(e.id.as_str()).unwrap_or(&copy), &copy)?;
            if !differs(&new, &copy) {
                continue;
            }
            let js = json::to_py_json(&new).into_bytes();
            // 新副本自己要认得回来（entries() 的规矩：{"id":"<id>" 开头、右括号结尾、读得进、id 对得上），不然表就断了
            let head = format!("{{\"id\":\"{}\"", e.id);
            if !js.starts_with(head.as_bytes())
                || !(2..=1 << 26).contains(&js.len())
                || json::top_level_id(&js).as_deref() != Some(e.id.as_str())
            {
                return Err(format!("{} 的新副本认不回来（定义里没有 id？）", e.id));
            }
            sink(&body[prev..e.start])?;
            sink(&crate::save::TAG)?;
            sink(&(js.len() as u64).to_le_bytes())?;
            sink(&js)?;
            prev = e.end;
            out.replaced += 1;
            out.report.entry(e.id.clone()).or_default().push(li);
        }
    }
    sink(&body[prev..])?;
    out.missing = missing.into_iter().collect();
    Ok(out)
}

/// 整份新正文（测试和命令行用；游戏里用 apply 边换边压）
pub fn plan(body: &[u8], runs: &[Vec<Entry>], defs: &HashMap<String, Def>, prefixes: &[&str]) -> Result<(Vec<u8>, Applied), String> {
    let mut new = Vec::with_capacity(body.len());
    let applied = apply(body, runs, defs, prefixes, &mut |chunk| {
        new.extend_from_slice(chunk);
        Ok(())
    })?;
    Ok((new, applied))
}

// ---------------------------------------------------------------- 大地图标记

/// 大地图 mod（league_bigmap）在每个带附加包被动的地方往 params 里加的标记，值是百分比（130 = 1.3 倍）
pub const MARKER: &str = "rift_skill";

/// 定义里的标记：按文档顺序第一个 "rift_skill" 键的值（Python 的写法写出来）
pub fn marker_of_value(v: &Value) -> Option<String> {
    match v {
        Value::Obj(o) => {
            for (k, x) in o.iter() {
                if k == MARKER {
                    return Some(json::to_py_json(x));
                }
                if let Some(m) = marker_of_value(x) {
                    return Some(m);
                }
            }
            None
        }
        Value::Arr(a) => a.iter().find_map(marker_of_value),
        _ => None,
    }
}

/// 存档副本（紧凑 JSON 文本）里的标记：第一个 "rift_skill": 后面的数
pub fn marker_of_text(js: &[u8]) -> Option<String> {
    const KEY: &[u8] = b"\"rift_skill\":";
    // KEY[5] == b'_'，比逐字节滑窗比对 13 字节快得多
    let mut i = 5;
    let at = loop {
        if i + (KEY.len() - 5) > js.len() {
            return None;
        }
        let rel = js[i..js.len() - (KEY.len() - 5) + 1].iter().position(|&c| c == b'_')?;
        let p = i + rel - 5;
        if &js[p..p + KEY.len()] == KEY {
            break p + KEY.len();
        }
        i = i + rel + 1;
    };
    let rest = &js[at..];
    let len = rest.iter().position(|c| !(c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'e' | b'E'))).unwrap_or(rest.len());
    let v = std::str::from_utf8(&rest[..len]).ok().and_then(|s| json::parse(s).ok());
    Some(match v {
        Some(v) => json::to_py_json(&v),
        None => "?".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save;
    use std::path::PathBuf;

    fn p(s: &str) -> Value {
        json::parse(s).unwrap()
    }

    #[test]
    fn defaults_and_differs_like_the_python_tool() {
        assert!(is_default(&p("0.0"), None) && is_default(&p("false"), None) && is_default(&p("{\"a\":{\"b\":[]}}"), None));
        assert!(is_default(&p("\"Target\""), Some("attack_effect_type")) && !is_default(&p("\"Target\""), Some("x")));
        assert!(!is_default(&p("[0]"), None));
        // 新定义没写、副本是默认值：不算不同
        assert!(!differs(&p("{\"a\":1}"), &p("{\"a\":1.0,\"b\":0,\"c\":{\"d\":\"\"},\"attack_effect_type\":\"Target\"}")));
        assert!(differs(&p("{\"a\":1}"), &p("{\"a\":1,\"b\":2}")));
        assert!(differs(&p("{\"a\":1,\"b\":0}"), &p("{\"a\":1}")));
        assert!(differs(&p("[1,2]"), &p("[1]")));
        assert!(!differs(&p("[{\"x\":true}]"), &p("[{\"x\":1,\"y\":null}]")));
    }

    #[test]
    fn patches_scale_like_python() {
        // Viego 的例子：hp 980 -> 900，打过补丁的 843 变 774
        let now = p("{\"hp\":900,\"ad\":50,\"ar\":1.5}");
        let first = p("{\"hp\":980,\"ad\":0,\"mr\":30}");
        let copy = p("{\"hp\":843,\"ad\":4,\"mr\":30,\"ar\":2}");
        let out = patched(now.as_obj().unwrap(), first.as_obj().unwrap(), copy.as_obj().unwrap()).unwrap();
        assert_eq!(json::to_py_json(&Value::Obj(out)), "{\"hp\":774,\"ad\":54,\"ar\":3.5}");
        // 正好一半取偶数：5 * 3 / 2 = 7.5 -> 8；7 * 3 / 2 = 10.5 -> 10
        let o = patched(p("{\"a\":5,\"b\":7}").as_obj().unwrap(), p("{\"a\":2,\"b\":2}").as_obj().unwrap(), p("{\"a\":3,\"b\":3}").as_obj().unwrap()).unwrap();
        assert_eq!(json::to_py_json(&Value::Obj(o)), "{\"a\":8,\"b\":10}");
        assert!(patched(p("{\"a\":\"x\"}").as_obj().unwrap(), p("{\"a\":2}").as_obj().unwrap(), p("{\"a\":3}").as_obj().unwrap()).is_err());
    }

    #[test]
    fn plan_keeps_patches_and_order() {
        let body = save::tests::body_of(&[
            &[("league_a", ",\"stat\":{\"hp\":100},\"growth\":{},\"x\":1"), ("base_b", "")],
            &[("league_a", ",\"stat\":{\"hp\":90},\"growth\":{},\"x\":1"), ("base_b", "")],
        ]);
        let runs = save::lists(&body).unwrap();
        let mut defs = HashMap::new();
        defs.insert(
            "league_a".to_string(),
            Def { file: PathBuf::new(), json: p("{\"x\":2,\"id\":\"league_a\",\"stat\":{\"hp\":100},\"view_buffs\":[1]}") },
        );
        let (new, applied) = plan(&body, &runs, &defs, &["league_"]).unwrap();
        assert_eq!((applied.base, applied.replaced), (0, 2));
        let runs2 = save::lists(&new).unwrap();
        assert_eq!(runs2[0][0].json(&new), b"{\"id\":\"league_a\",\"x\":2,\"stat\":{\"hp\":100},\"growth\":{}}");
        assert_eq!(runs2[1][0].json(&new), b"{\"id\":\"league_a\",\"x\":2,\"stat\":{\"hp\":90},\"growth\":{}}");
        assert_eq!(runs2[1][1].json(&new), runs[1][1].json(&body));

        // 定义里没有 id：新副本认不回来，整个停下
        defs.insert("league_a".to_string(), Def { file: PathBuf::new(), json: p("{\"x\":3}") });
        assert!(plan(&body, &runs, &defs, &["league_"]).is_err());
    }

    #[test]
    fn markers() {
        assert_eq!(marker_of_value(&p("{\"a\":[{\"passive\":{\"params\":{\"rift_skill\":130}}}]}")).as_deref(), Some("130"));
        assert_eq!(marker_of_value(&p("{\"a\":1}")), None);
        assert_eq!(marker_of_text(b"{\"id\":\"x\",\"params\":{\"rift_skill\":130,\"b\":1}}").as_deref(), Some("130"));
        assert_eq!(marker_of_text(b"{\"id\":\"x\",\"d\":\"\\\"rift_skill\\\":1\"}"), None);
    }
}
