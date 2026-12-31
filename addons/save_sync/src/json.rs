//! JSON，按 Python json 模块的规矩读写：存档刷新原来是 tools/save/refresh_save_heroes.py（Python）做的，这里照它的行为做，
//! 同一份存档、同一套 mod，刷出来的英雄 JSON 和它的一个字节都不差（save_sync_cli 拿真存档对过）。
//!
//! - 对象保留键的顺序；重复的键：位置是第一次出现的，值是最后一次的（Python 的 dict）。
//! - 整数和小数分开（Python 的 int / float）；比较相等时 1 == 1.0 == true（Python 里 bool 也是 int）。
//! - 写出：紧凑（"," ":"）、非 ASCII 全转成 \uXXXX（json.dumps(..., separators=(",", ":"), ensure_ascii=True)），
//!   小数按 Python 的 repr（1.0、1e-05、1e+16）。

use std::collections::HashMap;
use std::fmt::Write as _;

#[derive(Clone, Debug)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i128),
    Float(f64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Obj),
}

/// 保留顺序的对象
#[derive(Clone, Debug, Default)]
pub struct Obj {
    items: Vec<(String, Value)>,
}

impl Obj {
    pub fn new() -> Obj {
        Obj { items: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.items.iter().map(|(k, v)| (k.as_str(), v))
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.items.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// 有这个键就原地换值（位置不变），没有就加在最后
    pub fn insert(&mut self, key: &str, value: Value) {
        if let Some(slot) = self.items.iter_mut().find(|(k, _)| k == key) {
            slot.1 = value;
        } else {
            self.items.push((key.to_string(), value));
        }
    }

    /// 键多的对象查起来用哈希表
    pub fn lookup(&self) -> Lookup<'_> {
        if self.items.len() > 12 {
            Lookup::Map(self.items.iter().map(|(k, v)| (k.as_str(), v)).collect())
        } else {
            Lookup::Scan(self)
        }
    }
}

pub enum Lookup<'a> {
    Scan(&'a Obj),
    Map(HashMap<&'a str, &'a Value>),
}

impl<'a> Lookup<'a> {
    pub fn get(&self, key: &str) -> Option<&'a Value> {
        match self {
            Lookup::Scan(o) => o.items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            Lookup::Map(m) => m.get(key).copied(),
        }
    }
}

impl Value {
    pub fn as_obj(&self) -> Option<&Obj> {
        match self {
            Value::Obj(o) => Some(o),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_obj().and_then(|o| o.get(key))
    }

    /// Python 的 isinstance(v, int)：bool 也算
    pub fn as_int(&self) -> Option<i128> {
        match *self {
            Value::Int(i) => Some(i),
            Value::Bool(b) => Some(b as i128),
            _ => None,
        }
    }

    /// Python 的真假
    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::Float(f) => *f != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::Arr(a) => !a.is_empty(),
            Value::Obj(o) => !o.is_empty(),
        }
    }

    /// Python 的 ==
    pub fn py_eq(&self, other: &Value) -> bool {
        use Value::*;
        match (self, other) {
            (Null, Null) => true,
            (Str(a), Str(b)) => a == b,
            (Arr(a), Arr(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.py_eq(y)),
            (Obj(a), Obj(b)) => {
                if a.len() != b.len() {
                    return false;
                }
                let bl = b.lookup();
                a.iter().all(|(k, v)| bl.get(k).is_some_and(|w| v.py_eq(w)))
            }
            (Float(x), Float(y)) => x == y,
            (Float(x), _) => other.as_int().is_some_and(|i| int_eq_float(i, *x)),
            (_, Float(y)) => self.as_int().is_some_and(|i| int_eq_float(i, *y)),
            _ => match (self.as_int(), other.as_int()) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            },
        }
    }
}

/// Python 比较 int 和 float 是按真值比的（不会把大整数先变成小数）
fn int_eq_float(i: i128, f: f64) -> bool {
    if !f.is_finite() || f.fract() != 0.0 || f.abs() >= 1.0e38 {
        return false;
    }
    f as i128 == i
}

// ---------------------------------------------------------------- 读

const MAX_DEPTH: u32 = 400;

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    depth: u32,
}

/// 读一整段 JSON（前后可以有空白）；开头的 UTF-8 BOM 去掉（Python 读 mod 文件用的 utf-8-sig）
pub fn parse_bytes(b: &[u8]) -> Result<Value, String> {
    let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b);
    let text = std::str::from_utf8(b).map_err(|e| format!("不是 UTF-8：{e}"))?;
    parse(text)
}

pub fn parse(text: &str) -> Result<Value, String> {
    let mut p = Parser { s: text.as_bytes(), i: 0, depth: 0 };
    p.ws();
    let v = p.value(true)?;
    p.ws();
    if p.i != p.s.len() {
        return Err(p.err("后面多了东西"));
    }
    Ok(v)
}

/// 存档里一份英雄副本的检查（refresh_save_heroes.py 的 entries()：json.loads 读得进、是对象、"id" 是字串）：
/// 整段要是合法的 UTF-8 和 JSON，返回顶层 "id" 的值（重复时取最后一个，和 dict 一样）。不建树，只走一遍。
pub fn top_level_id(b: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(b).ok()?;
    let mut p = Parser { s: text.as_bytes(), i: 0, depth: 0 };
    p.ws();
    let id = p.top_object_id().ok()?;
    p.ws();
    if p.i != p.s.len() {
        return None;
    }
    id
}

impl<'a> Parser<'a> {
    fn err(&self, what: &str) -> String {
        format!("JSON 第 {} 字节：{what}", self.i)
    }

    #[inline]
    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    #[inline]
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn lit(&mut self, word: &[u8]) -> bool {
        if self.s[self.i..].starts_with(word) {
            self.i += word.len();
            true
        } else {
            false
        }
    }

    /// build = false 时只检查不建树（返回 Null 占位）
    fn value(&mut self, build: bool) -> Result<Value, String> {
        match self.peek() {
            None => Err(self.err("提前结束")),
            Some(b'{') => self.object(build),
            Some(b'[') => self.array(build),
            Some(b'"') => {
                let s = self.string(build)?;
                Ok(if build { Value::Str(s) } else { Value::Null })
            }
            Some(b't') if self.lit(b"true") => Ok(Value::Bool(true)),
            Some(b'f') if self.lit(b"false") => Ok(Value::Bool(false)),
            Some(b'n') if self.lit(b"null") => Ok(Value::Null),
            // Python 的 json 默认也认这三个
            Some(b'N') if self.lit(b"NaN") => Ok(Value::Float(f64::NAN)),
            Some(b'I') if self.lit(b"Infinity") => Ok(Value::Float(f64::INFINITY)),
            Some(b'-') if self.s[self.i..].starts_with(b"-Infinity") => {
                self.i += 9;
                Ok(Value::Float(f64::NEG_INFINITY))
            }
            Some(c) if c == b'-' || c.is_ascii_digit() => self.number(build),
            Some(_) => Err(self.err("认不出的值")),
        }
    }

    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.err("嵌套太深"));
        }
        Ok(())
    }

    fn object(&mut self, build: bool) -> Result<Value, String> {
        self.enter()?;
        self.i += 1;
        let mut obj = Obj::new();
        let mut index: Option<HashMap<String, usize>> = None;
        self.ws();
        if self.peek() == Some(b'}') {
            self.i += 1;
            self.depth -= 1;
            return Ok(Value::Obj(obj));
        }
        loop {
            if self.peek() != Some(b'"') {
                return Err(self.err("对象的键要是字串"));
            }
            let key = self.string(build)?;
            self.ws();
            if self.peek() != Some(b':') {
                return Err(self.err("键后面要有冒号"));
            }
            self.i += 1;
            self.ws();
            let v = self.value(build)?;
            if build {
                // 重复的键：位置不动，换成后来的值
                if obj.items.len() >= 12 && index.is_none() {
                    index = Some(obj.items.iter().enumerate().map(|(n, (k, _))| (k.clone(), n)).collect());
                }
                let at = match &index {
                    Some(ix) => ix.get(&key).copied(),
                    None => obj.items.iter().position(|(k, _)| *k == key),
                };
                match at {
                    Some(n) => obj.items[n].1 = v,
                    None => {
                        if let Some(ix) = index.as_mut() {
                            ix.insert(key.clone(), obj.items.len());
                        }
                        obj.items.push((key, v));
                    }
                }
            }
            self.ws();
            match self.peek() {
                Some(b',') => {
                    self.i += 1;
                    self.ws();
                }
                Some(b'}') => {
                    self.i += 1;
                    break;
                }
                _ => return Err(self.err("对象里要逗号或右括号")),
            }
        }
        self.depth -= 1;
        Ok(if build { Value::Obj(obj) } else { Value::Null })
    }

    /// 顶层对象：只建 "id" 的值，别的只检查
    fn top_object_id(&mut self) -> Result<Option<String>, String> {
        if self.peek() != Some(b'{') {
            return Ok(None);
        }
        self.enter()?;
        self.i += 1;
        let mut id = None;
        self.ws();
        if self.peek() == Some(b'}') {
            self.i += 1;
            return Ok(None);
        }
        loop {
            if self.peek() != Some(b'"') {
                return Err(self.err("对象的键要是字串"));
            }
            let is_id = if self.s[self.i..].starts_with(b"\"id\"") {
                self.i += 4;
                true
            } else {
                // 不含转义的普通键直接走 build=false（零分配），有反斜杠时才解出来比（兼容 \u0069\u0064）
                let mut k = self.i + 1;
                let mut esc = false;
                while k < self.s.len() {
                    let c = self.s[k];
                    if c == b'"' {
                        break;
                    }
                    if c == b'\\' {
                        esc = true;
                        break;
                    }
                    k += 1;
                }
                if esc {
                    self.string(true)? == "id"
                } else {
                    self.string(false)?;
                    false
                }
            };
            self.ws();
            if self.peek() != Some(b':') {
                return Err(self.err("键后面要有冒号"));
            }
            self.i += 1;
            self.ws();
            if is_id {
                id = match self.value(true)? {
                    Value::Str(s) => Some(s),
                    _ => None,
                };
            } else {
                self.value(false)?;
            }
            self.ws();
            match self.peek() {
                Some(b',') => {
                    self.i += 1;
                    self.ws();
                }
                Some(b'}') => {
                    self.i += 1;
                    break;
                }
                _ => return Err(self.err("对象里要逗号或右括号")),
            }
        }
        self.depth -= 1;
        Ok(id)
    }

    fn array(&mut self, build: bool) -> Result<Value, String> {
        self.enter()?;
        self.i += 1;
        let mut out = Vec::new();
        self.ws();
        if self.peek() == Some(b']') {
            self.i += 1;
            self.depth -= 1;
            return Ok(if build { Value::Arr(out) } else { Value::Null });
        }
        loop {
            let v = self.value(build)?;
            if build {
                out.push(v);
            }
            self.ws();
            match self.peek() {
                Some(b',') => {
                    self.i += 1;
                    self.ws();
                }
                Some(b']') => {
                    self.i += 1;
                    break;
                }
                _ => return Err(self.err("数组里要逗号或右括号")),
            }
        }
        self.depth -= 1;
        Ok(if build { Value::Arr(out) } else { Value::Null })
    }

    fn hex4(&mut self) -> Result<u32, String> {
        if self.i + 4 > self.s.len() {
            return Err(self.err("\\u 后面不够四位"));
        }
        let mut v = 0u32;
        for k in 0..4 {
            let c = self.s[self.i + k];
            let d = (c as char).to_digit(16).ok_or_else(|| self.err("\\u 后面不是十六进制"))?;
            v = v * 16 + d;
        }
        self.i += 4;
        Ok(v)
    }

    /// 字串（开头在引号上）。控制字符不许直接出现（Python 的 strict）；单独的代理项 Rust 字串放不下，算读不了
    fn string(&mut self, build: bool) -> Result<String, String> {
        self.i += 1;
        let start = self.i;
        // 没有转义的快路
        while self.i < self.s.len() {
            let c = self.s[self.i];
            if c == b'"' {
                let out = if build {
                    // 整段文字已经是合法 UTF-8，引号和反斜杠都是单字节，切出来也合法
                    unsafe { std::str::from_utf8_unchecked(&self.s[start..self.i]) }.to_string()
                } else {
                    String::new()
                };
                self.i += 1;
                return Ok(out);
            }
            if c == b'\\' || c < 0x20 {
                break;
            }
            self.i += 1;
        }
        let mut out = if build { String::from(unsafe { std::str::from_utf8_unchecked(&self.s[start..self.i]) }) } else { String::new() };
        loop {
            let Some(c) = self.peek() else { return Err(self.err("字串没有结束")) };
            match c {
                b'"' => {
                    self.i += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.i += 1;
                    let Some(e) = self.peek() else { return Err(self.err("字串没有结束")) };
                    self.i += 1;
                    let ch = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let hi = self.hex4()?;
                            let cp = if (0xD800..0xDC00).contains(&hi) {
                                if self.s[self.i..].starts_with(b"\\u") {
                                    self.i += 2;
                                    let lo = self.hex4()?;
                                    if !(0xDC00..0xE000).contains(&lo) {
                                        return Err(self.err("单独的代理项"));
                                    }
                                    0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                                } else {
                                    return Err(self.err("单独的代理项"));
                                }
                            } else if (0xDC00..0xE000).contains(&hi) {
                                return Err(self.err("单独的代理项"));
                            } else {
                                hi
                            };
                            char::from_u32(cp).ok_or_else(|| self.err("码点不对"))?
                        }
                        _ => return Err(self.err("认不出的转义")),
                    };
                    if build {
                        out.push(ch);
                    }
                }
                c if c < 0x20 => return Err(self.err("字串里有控制字符")),
                _ => {
                    // 一整段普通字符
                    let run = self.i;
                    while self.i < self.s.len() && self.s[self.i] != b'"' && self.s[self.i] != b'\\' && self.s[self.i] >= 0x20 {
                        self.i += 1;
                    }
                    if build {
                        out.push_str(unsafe { std::str::from_utf8_unchecked(&self.s[run..self.i]) });
                    }
                }
            }
        }
    }

    /// Python 的数：-?(0|[1-9]\d*)(\.\d+)?([eE][-+]?\d+)?；有小数点或指数的是 float，别的是 int
    fn number(&mut self, build: bool) -> Result<Value, String> {
        let start = self.i;
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        match self.peek() {
            Some(b'0') => self.i += 1,
            Some(c) if c.is_ascii_digit() => {
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.i += 1;
                }
            }
            _ => return Err(self.err("数不对")),
        }
        let mut float = false;
        if self.peek() == Some(b'.') && self.s.get(self.i + 1).is_some_and(|c| c.is_ascii_digit()) {
            float = true;
            self.i += 1;
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.i += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            let save = self.i;
            self.i += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if self.peek().is_some_and(|c| c.is_ascii_digit()) {
                float = true;
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.i += 1;
                }
            } else {
                // 和 Python 的正则一样：指数不完整就不算进这个数（后面的 e 会在外层报错）
                self.i = save;
            }
        }
        if !build {
            // 只校验语法时不用真转 f64 / i128（38 位以内的整数必不溢出 i128，超过 38 位仍走 parse 报错）
            if !float && self.i - start > 38 {
                let lex = unsafe { std::str::from_utf8_unchecked(&self.s[start..self.i]) };
                let _: i128 = lex.parse().map_err(|_| self.err("整数太大"))?;
            }
            return Ok(Value::Null);
        }
        let lex = unsafe { std::str::from_utf8_unchecked(&self.s[start..self.i]) };
        if float {
            let f: f64 = lex.parse().map_err(|_| self.err("小数读不了"))?;
            Ok(Value::Float(f))
        } else {
            let n: i128 = lex.parse().map_err(|_| self.err("整数太大"))?;
            Ok(Value::Int(n))
        }
    }
}

// ---------------------------------------------------------------- 写

/// json.dumps(v, separators=(",", ":"), ensure_ascii=True)
pub fn to_py_json(v: &Value) -> String {
    let mut out = String::with_capacity(1 << 16);
    write_value(&mut out, v);
    out
}

fn write_value(out: &mut String, v: &Value) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Int(i) => {
            let _ = write!(out, "{i}");
        }
        Value::Float(f) => out.push_str(&py_float_repr(*f)),
        Value::Str(s) => write_str(out, s),
        Value::Arr(a) => {
            out.push('[');
            for (n, x) in a.iter().enumerate() {
                if n > 0 {
                    out.push(',');
                }
                write_value(out, x);
            }
            out.push(']');
        }
        Value::Obj(o) => {
            out.push('{');
            for (n, (k, x)) in o.items.iter().enumerate() {
                if n > 0 {
                    out.push(',');
                }
                write_str(out, k);
                out.push(':');
                write_value(out, x);
            }
            out.push('}');
        }
    }
}

fn write_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            ' '..='~' => out.push(ch),
            _ => {
                let mut buf = [0u16; 2];
                for unit in ch.encode_utf16(&mut buf) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
        }
    }
    out.push('"');
}

/// Python 的 float.__repr__（json.dumps 写小数用它）：最短能读回原值的数字，指数 < -4 或 >= 16 时写成 1e-05 / 1e+16，
/// 整数值的小数写成 100.0
pub fn py_float_repr(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    // Rust 的 {:e} 不给精度时就是最短能读回的数字（和 Python 的 repr 一样的数字串）
    let sci = format!("{x:e}");
    let (neg, sci) = match sci.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, sci.as_str()),
    };
    let (mant, exp) = sci.split_once('e').unwrap_or((sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let n = digits.len() as i32;
    let decpt = exp + 1;
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    if decpt <= -4 || decpt > 16 {
        out.push_str(&digits[..1]);
        if n > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        let e = decpt - 1;
        let _ = write!(out, "e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs());
    } else if decpt <= 0 {
        out.push_str("0.");
        for _ in 0..-decpt {
            out.push('0');
        }
        out.push_str(&digits);
    } else if decpt >= n {
        out.push_str(&digits);
        for _ in 0..decpt - n {
            out.push('0');
        }
        out.push_str(".0");
    } else {
        out.push_str(&digits[..decpt as usize]);
        out.push('.');
        out.push_str(&digits[decpt as usize..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_repr_like_python() {
        let cases: &[(f64, &str)] = &[
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (1.0, "1.0"),
            (100.0, "100.0"),
            (1.5, "1.5"),
            (0.1, "0.1"),
            (0.001, "0.001"),
            (0.0001, "0.0001"),
            (0.00001, "1e-05"),
            (1.5e-7, "1.5e-07"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e+16"),
            (1.2345678901234568e17, "1.2345678901234568e+17"),
            (1e100, "1e+100"),
            (1.3, "1.3"),
            (2.0 / 3.0, "0.6666666666666666"),
            (123456.789, "123456.789"),
            (-2.5e-5, "-2.5e-05"),
        ];
        for (x, want) in cases {
            assert_eq!(py_float_repr(*x), *want, "{x:e}");
        }
    }

    #[test]
    fn round_trip_and_escapes() {
        let text = r#"{"id":"league_ahri","a":[1,2.5,-0,1e2,true,null,"x\"y\\z\n\u00e9\ud83d\ude00\/"],"b":{"c":{}},"d":[]}"#;
        let v = parse(text).unwrap();
        assert_eq!(
            to_py_json(&v),
            r#"{"id":"league_ahri","a":[1,2.5,0,100.0,true,null,"x\"y\\z\n\u00e9\ud83d\ude00/"],"b":{"c":{}},"d":[]}"#
        );
        assert_eq!(top_level_id(text.as_bytes()).as_deref(), Some("league_ahri"));
        // 控制字符和 DEL 也转成 \uXXXX（小写十六进制），和 Python 一样
        assert_eq!(to_py_json(&Value::Str("\u{7f}\u{1}\u{8}".into())), "\"\\u007f\\u0001\\b\"");
    }

    #[test]
    fn duplicate_keys_keep_first_position_last_value() {
        let v = parse(r#"{"a":1,"b":2,"a":3}"#).unwrap();
        assert_eq!(to_py_json(&v), r#"{"a":3,"b":2}"#);
        let many: String = (0..30).map(|i| format!("\"k{i}\":{i},")).collect();
        let v = parse(&format!("{{{many}\"k3\":99}}")).unwrap();
        assert_eq!(v.get("k3").and_then(Value::as_int), Some(99));
        assert_eq!(v.as_obj().unwrap().len(), 30);
    }

    #[test]
    fn rejects_like_python() {
        for bad in ["{\"a\":01}", "{\"a\":1,}", "[1 2]", "{\"a\" 1}", "\"\t\"", "{\"a\":1} x", "\"\\ud800\"", "1e", "-"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(top_level_id(b"[1]").is_none());
        assert!(top_level_id(br#"{"id":5}"#).is_none());
        assert_eq!(top_level_id(br#"{"id":"a","id":"b"}"#).as_deref(), Some("b"));
        assert!(top_level_id(br#"{"id":"a"} {}"#).is_none());
    }

    #[test]
    fn python_equality() {
        let p = |s: &str| parse(s).unwrap();
        assert!(p("1").py_eq(&p("1.0")));
        assert!(p("true").py_eq(&p("1")));
        assert!(p("false").py_eq(&p("0.0")));
        assert!(!p("\"1\"").py_eq(&p("1")));
        assert!(p(r#"{"a":1,"b":[1,2]}"#).py_eq(&p(r#"{"b":[1.0,2],"a":true}"#)));
        assert!(!p(r#"{"a":1}"#).py_eq(&p(r#"{"a":1,"b":0}"#)));
        assert!(!p("NaN").py_eq(&p("NaN")));
        assert!(p("9007199254740993").py_eq(&p("9007199254740993")));
        assert!(!p("9007199254740993").py_eq(&p("9007199254740992.0")));
    }
}
