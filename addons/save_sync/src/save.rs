//! 存档文件（TFM2 v5）：头、gzip 正文、正文里一张张英雄定义表。和 tools/save/refresh_save_heroes.py 的 split / entries /
//! lists 一样认：
//!
//! - 头：b"TFM2" + 版本字节 5、u32 时间戳、u32 数据库版本、偏移 13 的 u64 = gzip 部分的长度、偏移 21 的 u32 = 它的 CRC32，
//!   再是预览信息和队标，最后是一个 gzip 成员（正文）。
//! - 正文里每张英雄表（每套规则一张）：u64 个数，然后每个英雄是 u64 标记 b"1HCM"（后面 4 个 0）、u64 长度、紧凑 JSON
//!   （以 {"id":"<id>" 开头）。

use crate::gz;
use crate::json;

pub const TAG: [u8; 8] = *b"1HCM\0\0\0\0";
const MAGIC: &[u8; 5] = b"TFM2\x05";

/// gzip 部分从哪开始（头和 CRC32 都对上才算）
pub fn split(b: &[u8]) -> Result<usize, String> {
    if b.len() < 25 || &b[..5] != MAGIC {
        return Err("不是 TFM2 v5 存档".into());
    }
    let glen = u64::from_le_bytes(b[13..21].try_into().unwrap());
    if glen > b.len() as u64 {
        return Err("头里写的 gzip 长度比文件还长".into());
    }
    let off = b.len() - glen as usize;
    if !(25..b.len()).contains(&off) || !b[off..].starts_with(&[0x1f, 0x8b, 0x08]) {
        return Err("gzip 部分不在头里写的位置".into());
    }
    let want = u32::from_le_bytes(b[21..25].try_into().unwrap());
    if gz::crc32(&b[off..]) != want {
        return Err("gzip 部分的 CRC32 和头里的对不上".into());
    }
    Ok(off)
}

/// 正文（整个解出来）
pub fn body(b: &[u8], off: usize) -> Result<Vec<u8>, String> {
    gz::gunzip(&b[off..]).map_err(|e| format!("正文解压失败：{e}"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 标记的开头
    pub start: usize,
    /// JSON 的结尾（下一个字节）
    pub end: usize,
    pub id: String,
}

impl Entry {
    pub fn json<'a>(&self, body: &'a [u8]) -> &'a [u8] {
        &body[self.start + 16..self.end]
    }
}

const START: &[u8] = b"{\"id\":\"";
/// 流式核对时按英雄 id 记住最近一次验过合法的副本字节（127 张表里 95%+ 的副本完全相同，按字节比对相等就不用再走一遍 JSON 语法树），上限 64 MB
const MEMO_CAP: usize = 64 << 20;

/// 在 data[from..] 里找 8 字节标记 `1HCM\0\0\0\0`：
/// 标记后四字节都是 0（合法 JSON 里不会有原样的 0 字节），按 8 字节整块跳过不含 0 字节的区间，整段英雄 JSON 一次跨过去
fn find_tag(data: &[u8], from: usize) -> Option<usize> {
    const LO: u64 = 0x0101_0101_0101_0101;
    const HI: u64 = 0x8080_8080_8080_8080;
    if from + 8 > data.len() {
        return None;
    }
    let last_t = data.len() - 8;
    // 若 TAG 在 t，则 data[t + 4] == 0 必落在第 (t + 4) / 8 个 8 字节块里；各块对应的候选 t 区间互不重叠且首尾相接
    let mut blk = (from + 4) / 8;
    let full_blks = data.len() / 8;
    while blk < full_blks {
        let off = blk * 8;
        let w = u64::from_le_bytes(data[off..off + 8].try_into().unwrap());
        if (w.wrapping_sub(LO) & !w & HI) != 0 {
            let lo = off.saturating_sub(4).max(from);
            let hi = (off + 3).min(last_t);
            for t in lo..=hi {
                if data[t..t + 8] == TAG {
                    return Some(t);
                }
            }
        }
        blk += 1;
    }
    let tail_lo = (full_blks * 8).saturating_sub(4).max(from);
    for t in tail_lo..=last_t {
        if data[t..t + 8] == TAG {
            return Some(t);
        }
    }
    None
}

enum HeadCheck {
    Candidate { id_start: usize, id_end: usize, json_start: usize, json_end: usize },
    Reject,
    NeedMore,
}

/// 检查 `buf[t..t + 8] == TAG` 后面是不是带长度、`{"id":"<id>"` 开头、右括号结尾的候选副本；`!eof` 且数据还没收齐时返回 `NeedMore`
fn check_head(buf: &[u8], t: usize, eof: bool) -> HeadCheck {
    if t + 16 > buf.len() {
        return if eof { HeadCheck::Reject } else { HeadCheck::NeedMore };
    }
    let ln = u64::from_le_bytes(buf[t + 8..t + 16].try_into().unwrap());
    if !(2..=1 << 26).contains(&ln) {
        return HeadCheck::Reject;
    }
    let p = t + 16;
    let avail = buf.len() - p;
    if avail < START.len() {
        if buf[p..] != START[..avail] {
            return HeadCheck::Reject;
        }
        return if eof { HeadCheck::Reject } else { HeadCheck::NeedMore };
    }
    if &buf[p..p + START.len()] != START {
        return HeadCheck::Reject;
    }
    let id_start = p + START.len();
    if id_start >= buf.len() {
        return if eof { HeadCheck::Reject } else { HeadCheck::NeedMore };
    }
    if !buf[id_start].is_ascii_lowercase() {
        return HeadCheck::Reject;
    }
    let mut q = id_start + 1;
    while q < buf.len() && (buf[q].is_ascii_lowercase() || buf[q].is_ascii_digit() || buf[q] == b'_') {
        q += 1;
    }
    if q == buf.len() {
        if (q - p) as u64 >= ln || eof {
            return HeadCheck::Reject;
        }
        return HeadCheck::NeedMore;
    }
    if buf[q] != b'"' {
        return HeadCheck::Reject;
    }
    let end = p + ln as usize;
    if end <= q + 1 {
        return HeadCheck::Reject;
    }
    if end > buf.len() {
        return if eof { HeadCheck::Reject } else { HeadCheck::NeedMore };
    }
    if buf[end - 1] != b'}' {
        return HeadCheck::Reject;
    }
    HeadCheck::Candidate { id_start, id_end: q, json_start: p, json_end: end }
}

/// 每个带标记、带长度、长度正好落在右括号上、JSON 读得进、"id" 对得上的英雄副本
pub fn entries(body: &[u8]) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut valid: std::collections::HashMap<&[u8], &[u8]> = std::collections::HashMap::new();
    let mut from = 0;
    while let Some(t) = find_tag(body, from) {
        let HeadCheck::Candidate { id_start, id_end, json_start, json_end } = check_head(body, t, true) else {
            // TAG 里的首字节 '1' 不会在后 7 字节重现，下一个 TAG 至少从 t + 8 开始
            from = t + 8;
            continue;
        };
        let id = &body[id_start..id_end];
        let js = &body[json_start..json_end];
        let ok = if valid.get(id).is_some_and(|&prev| prev == js) {
            true
        } else if json::top_level_id(js).as_deref().map(str::as_bytes) == Some(id) {
            valid.insert(id, js);
            true
        } else {
            false
        };
        if !ok {
            from = t + 8;
            continue;
        }
        out.push(Entry { start: t, end: json_end, id: String::from_utf8_lossy(id).into_owned() });
        // 副本里面不会再有带标记的副本（JSON 里不会有原样的 0 字节）
        from = json_end;
    }
    out
}

/// 首尾相接的副本连成一张表，每张表前面的 u64 个数要和读到的一样
pub fn lists(body: &[u8]) -> Result<Vec<Vec<Entry>>, String> {
    let mut runs: Vec<Vec<Entry>> = Vec::new();
    for e in entries(body) {
        match runs.last_mut() {
            Some(run) if run.last().is_some_and(|last| last.end == e.start) => run.push(e),
            _ => runs.push(vec![e]),
        }
    }
    for r in &runs {
        let at = r[0].start;
        if at < 8 {
            return Err(format!("第 {at} 字节的表前面没有个数"));
        }
        let n = u64::from_le_bytes(body[at - 8..at].try_into().unwrap());
        if n != r.len() as u64 {
            return Err(format!("第 {} 字节的表：个数写的 {n}，读到 {} 个", at - 8, r.len()));
        }
    }
    Ok(runs)
}

struct StreamScanner<T> {
    buf: Vec<u8>,
    base: u64,
    cur: usize,
    last_end: Option<u64>,
    /// 每张表：(第一条的全局偏移, 表头写的 u64 个数, 实际读到的个数)
    runs: Vec<(u64, Option<u64>, u64)>,
    memo: std::collections::HashMap<String, (Vec<u8>, T)>,
    memo_bytes: usize,
}

impl<T: Clone> StreamScanner<T> {
    fn new() -> Self {
        StreamScanner {
            buf: Vec::with_capacity((8 << 20) + (256 << 10)),
            base: 0,
            cur: 0,
            last_end: None,
            runs: Vec::new(),
            memo: std::collections::HashMap::new(),
            memo_bytes: 0,
        }
    }

    fn step(&mut self, eof: bool, inspect: &mut dyn FnMut(&str, &[u8]) -> T, visit: &mut dyn FnMut(usize, &str, T)) {
        let mut paused = false;
        while let Some(t) = find_tag(&self.buf, self.cur) {
            match check_head(&self.buf, t, eof) {
                HeadCheck::NeedMore => {
                    self.cur = t;
                    paused = true;
                    break;
                }
                HeadCheck::Reject => {
                    self.cur = t + 8;
                }
                HeadCheck::Candidate { id_start, id_end, json_start, json_end } => {
                    // id 已经过 [a-z][a-z0-9_]* 校验
                    let id_str = unsafe { std::str::from_utf8_unchecked(&self.buf[id_start..id_end]) };
                    let js = &self.buf[json_start..json_end];
                    let hit = self.memo.get(id_str).and_then(|(prev, v)| (prev.as_slice() == js).then(|| v.clone()));
                    let val = if let Some(v) = hit {
                        Some((id_str.to_string(), v))
                    } else if json::top_level_id(js).as_deref() == Some(id_str) {
                        let id_owned = id_str.to_string();
                        let v = inspect(&id_owned, js);
                        if let Some((prev_js, prev_v)) = self.memo.get_mut(&id_owned) {
                            self.memo_bytes = self.memo_bytes.saturating_sub(prev_js.len());
                            if self.memo_bytes + js.len() <= MEMO_CAP {
                                prev_js.clear();
                                prev_js.extend_from_slice(js);
                                *prev_v = v.clone();
                                self.memo_bytes += js.len();
                            } else {
                                self.memo.remove(&id_owned);
                            }
                        } else if self.memo_bytes + js.len() <= MEMO_CAP {
                            self.memo_bytes += js.len();
                            self.memo.insert(id_owned.clone(), (js.to_vec(), v.clone()));
                        }
                        Some((id_owned, v))
                    } else {
                        None
                    };
                    let Some((id_owned, val)) = val else {
                        self.cur = t + 8;
                        continue;
                    };
                    let start = self.base + t as u64;
                    let end = self.base + json_end as u64;
                    if self.last_end == Some(start) {
                        self.runs.last_mut().unwrap().2 += 1;
                    } else {
                        let want = if start >= 8 && t >= 8 {
                            Some(u64::from_le_bytes(self.buf[t - 8..t].try_into().unwrap()))
                        } else {
                            None
                        };
                        self.runs.push((start, want, 1));
                    }
                    self.last_end = Some(end);
                    let run_idx = self.runs.len() - 1;
                    visit(run_idx, &id_owned, val);
                    self.cur = json_end;
                }
            }
        }
        if !eof {
            if !paused {
                self.cur = self.cur.max(self.buf.len().saturating_sub(7));
            }
            // 至少多留前 8 字节，表开头那条副本前面的 u64 个数不会丢
            let keep_from = self.cur.saturating_sub(8);
            if keep_from > 0 {
                self.buf.drain(..keep_from);
                self.base += keep_from as u64;
                self.cur -= keep_from;
            }
        }
    }

    fn finish(mut self, inspect: &mut dyn FnMut(&str, &[u8]) -> T, visit: &mut dyn FnMut(usize, &str, T)) -> Result<usize, String> {
        self.step(true, inspect, visit);
        for &(at, want, got) in &self.runs {
            let Some(n) = want else {
                return Err(format!("第 {at} 字节的表前面没有个数"));
            };
            if n != got {
                return Err(format!("第 {} 字节的表：个数写的 {n}，读到 {got} 个", at - 8));
            }
        }
        Ok(self.runs.len())
    }
}

/// 一边流式解压 gzip 正文一边认出所有英雄表（不在内存里拼整份几 GB 的正文）：
/// 校验规矩和 [`body`] + [`lists`] 完全一样；每份不同内容的英雄副本调一次 `inspect(id, json)`，每认出一条副本调一次 `visit(第几张表, id, 结果)`，返回总表数。
pub fn scan_lists<T: Clone>(
    file: &[u8],
    off: usize,
    mut inspect: impl FnMut(&str, &[u8]) -> T,
    mut visit: impl FnMut(usize, &str, T),
) -> Result<usize, String> {
    let mut scanner = StreamScanner::new();
    gz::gunzip_stream(&file[off..], &mut |chunk| {
        scanner.buf.extend_from_slice(chunk);
        scanner.step(false, &mut inspect, &mut visit);
    })
    .map_err(|e| format!("正文解压失败：{e}"))?;
    scanner.finish(&mut inspect, &mut visit)
}

/// 换掉一些副本（按标记开头的位置排好的 (开头, 结尾, 新 JSON)）后的正文
pub fn spliced(body: &[u8], repl: &[(usize, usize, Vec<u8>)]) -> Vec<u8> {
    let grow: usize = repl.iter().map(|(_, _, js)| js.len() + 16).sum();
    let mut out = Vec::with_capacity(body.len() + grow);
    let mut prev = 0;
    for (s, e, js) in repl {
        out.extend_from_slice(&body[prev..*s]);
        out.extend_from_slice(&TAG);
        out.extend_from_slice(&(js.len() as u64).to_le_bytes());
        out.extend_from_slice(js);
        prev = *e;
    }
    out.extend_from_slice(&body[prev..]);
    out
}

/// 新存档：原来的头（只改 gzip 长度和 CRC32）+ 新正文压成的 gzip
pub fn assemble(head: &[u8], new_body: &[u8]) -> Vec<u8> {
    let gz = gz::gzip(new_body);
    let mut out = Vec::with_capacity(head.len() + gz.len());
    out.extend_from_slice(&head[..13]);
    out.extend_from_slice(&(gz.len() as u64).to_le_bytes());
    out.extend_from_slice(&gz::crc32(&gz).to_le_bytes());
    out.extend_from_slice(&head[25..]);
    out.extend_from_slice(&gz);
    out
}

/// 新存档直接写进 file：原来的头（gzip 长度和 CRC32 先空着）+ fill 一段段喂进来的正文边喂边压，压完回头填上长度和 CRC32。
/// 返回正文的长度和 CRC32（读回核对用）
pub fn write_streaming(
    file: &mut std::fs::File,
    head: &[u8],
    fill: &mut dyn FnMut(&mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<(), String>,
) -> Result<(u64, u32), String> {
    use std::io::{Seek, SeekFrom, Write};
    let io = |e: std::io::Error| format!("写不了：{e}");
    let mut w = std::io::BufWriter::with_capacity(1 << 20, &mut *file);
    w.write_all(head).map_err(io)?;
    let mut gzw = gz::GzWriter::new(w);
    fill(&mut |chunk| gzw.write(chunk).map_err(io))?;
    let done = gzw.finish().map_err(io)?;
    let (gz_len, gz_crc, in_len, in_crc) = (done.gz_len, done.gz_crc, done.in_len, done.in_crc);
    drop(done);
    file.seek(SeekFrom::Start(13)).map_err(io)?;
    file.write_all(&gz_len.to_le_bytes()).map_err(io)?;
    file.write_all(&gz_crc.to_le_bytes()).map_err(io)?;
    file.sync_all().map_err(io)?;
    Ok((in_len, in_crc))
}

/// 读回核对（流式写的）：头除了长度和 CRC32 一字不差，gzip 部分的 CRC32 对，正文解出来的长度和 CRC32 是写进去的
pub fn verify_streaming(written: &[u8], head: &[u8], body_len: u64, body_crc: u32) -> Result<(), String> {
    let off = split(written)?;
    if written[..13] != head[..13] || written[25..off] != head[25..] {
        return Err("写出的存档头和原来的不一样".into());
    }
    let (len, crc) = gz::gunzip_stream(&written[off..], &mut |_| {}).map_err(|e| format!("写出的存档解压失败：{e}"))?;
    if (len, crc) != (body_len, body_crc) {
        return Err("写出的存档解出来和要写的正文不一样".into());
    }
    Ok(())
}

/// 读回核对：头除了长度和 CRC32 一字不差，正文解出来和 new_body 一模一样（边解边比，不再多占一份正文的内存）
pub fn verify(written: &[u8], head: &[u8], new_body: &[u8]) -> Result<(), String> {
    let off = split(written)?;
    if written[..13] != head[..13] || written[25..off] != head[25..] {
        return Err("写出的存档头和原来的不一样".into());
    }
    let mut at = 0usize;
    let mut same = true;
    let (len, _) = gz::gunzip_stream(&written[off..], &mut |chunk| {
        if same {
            same = at + chunk.len() <= new_body.len() && new_body[at..at + chunk.len()] == *chunk;
        }
        at += chunk.len();
    })
    .map_err(|e| format!("写出的存档解压失败：{e}"))?;
    if !same || len != new_body.len() as u64 {
        return Err("写出的存档解出来和要写的正文不一样".into());
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn entry(id: &str, extra: &str) -> Vec<u8> {
        let js = format!("{{\"id\":\"{id}\"{extra}}}");
        let mut out = TAG.to_vec();
        out.extend_from_slice(&(js.len() as u64).to_le_bytes());
        out.extend_from_slice(js.as_bytes());
        out
    }

    pub(crate) fn body_of(lists: &[&[(&str, &str)]]) -> Vec<u8> {
        let mut body = b"PREFIX{\"id\":\"nope\"}".to_vec();
        for l in lists {
            body.extend_from_slice(&(l.len() as u64).to_le_bytes());
            for (id, extra) in l.iter() {
                body.extend_from_slice(&entry(id, extra));
            }
            body.extend_from_slice(b"\x01\x02between");
        }
        body
    }

    pub(crate) fn save_of(body: &[u8]) -> Vec<u8> {
        let mut head = b"TFM2\x05".to_vec();
        head.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        head.extend_from_slice(&[0; 12]);
        head.extend_from_slice(b"preview and logos");
        assemble(&head, body)
    }

    #[test]
    fn finds_lists_and_rewrites() {
        let body = body_of(&[
            &[("league_ahri", ",\"stat\":{\"hp\":1}"), ("base_x", "")],
            &[("league_ahri", ",\"stat\":{\"hp\":2}"), ("base_x", ""), ("tft_y", ",\"a\":{\"id\":\"inner\"}")],
        ]);
        let runs = lists(&body).unwrap();
        assert_eq!(runs.iter().map(|r| r.len()).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(runs[1][2].id, "tft_y");
        let file = save_of(&body);
        let off = split(&file).unwrap();
        assert_eq!(super::body(&file, off).unwrap(), body);

        let e = &runs[1][0];
        let new = spliced(&body, &[(e.start, e.end, b"{\"id\":\"league_ahri\",\"stat\":{\"hp\":20}}".to_vec())]);
        let runs2 = lists(&new).unwrap();
        assert_eq!(runs2[1][0].json(&new), b"{\"id\":\"league_ahri\",\"stat\":{\"hp\":20}}");
        assert_eq!(runs2[0][0].json(&new), runs[0][0].json(&body));
        let out = assemble(&file[..off], &new);
        verify(&out, &file[..off], &new).unwrap();
        assert!(verify(&out, &file[..off], &body).is_err());
    }

    #[test]
    fn bad_counts_and_headers() {
        let mut body = body_of(&[&[("league_a", ""), ("league_b", "")]]);
        let at = body.windows(8).position(|w| w == TAG).unwrap() - 8;
        body[at] = 3;
        assert!(lists(&body).is_err());
        let file = save_of(&body_of(&[&[("league_a", "")]]));
        let mut bad = file.clone();
        bad[21] ^= 1;
        assert!(split(&bad).is_err());
        let mut bad = file.clone();
        bad[4] = 4;
        assert!(split(&bad).is_err());
    }

    #[test]
    fn broken_json_is_not_an_entry() {
        let mut body = 1u64.to_le_bytes().to_vec();
        let js = b"{\"id\":\"league_a\",\"x\":[1,}";
        body.extend_from_slice(&TAG);
        body.extend_from_slice(&(js.len() as u64).to_le_bytes());
        body.extend_from_slice(js);
        assert!(entries(&body).is_empty());
    }

    #[test]
    fn stream_scan_matches_lists_and_memoizes_duplicates() {
        // 前面塞几个假 TAG（长度非法、id 非法、声明长度跨进真表但 JSON 坏了），后面三张表（含重复副本与属性改过的副本）
        let real = body_of(&[
            &[("league_ahri", ",\"stat\":{\"hp\":100},\"rift_skill\":130"), ("base_x", "")],
            &[("league_ahri", ",\"stat\":{\"hp\":100},\"rift_skill\":130"), ("base_x", "")],
            &[("league_ahri", ",\"stat\":{\"hp\":90},\"rift_skill\":130"), ("base_x", ""), ("tft_y", "")],
        ]);
        let mut body = Vec::new();
        body.extend_from_slice(&TAG);
        body.extend_from_slice(&0u64.to_le_bytes());
        body.extend_from_slice(&TAG);
        body.extend_from_slice(&80u64.to_le_bytes());
        body.extend_from_slice(b"{\"id\":\"league_fake\",\"broken\":[1,");
        body.extend_from_slice(&real);
        body.push(b'}');

        let want_runs = lists(&body).unwrap();
        let mut want_items = Vec::new();
        for (li, r) in want_runs.iter().enumerate() {
            for e in r {
                want_items.push((li, e.id.clone(), e.json(&body).len()));
            }
        }

        // 整份 gzip 的 scan_lists：完全相同的 (id, JSON) 只调一次 inspect
        let file = save_of(&body);
        let off = split(&file).unwrap();
        let mut inspected = 0usize;
        let mut got_items = Vec::new();
        let n_lists = scan_lists(
            &file,
            off,
            |_, js| {
                inspected += 1;
                js.len()
            },
            |li, id, len| got_items.push((li, id.to_string(), len)),
        )
        .unwrap();
        assert_eq!(n_lists, want_runs.len());
        assert_eq!(got_items, want_items);
        // 7 条副本里只有 4 份不同内容（ahri@100、base_x、ahri@90、tft_y）
        assert_eq!(inspected, 4);

        // 任意碎块切分（1 字节、7 字节、8 字节、15 字节、16 字节、25 字节……正好切在表头计数、TAG、长度和 id 中间）结果一字不差
        for step in [1usize, 2, 3, 7, 8, 13, 15, 16, 24, 25, 64] {
            let mut sc = StreamScanner::new();
            let mut got = Vec::new();
            let mut ins = |_: &str, js: &[u8]| js.len();
            let mut vis = |li: usize, id: &str, len: usize| got.push((li, id.to_string(), len));
            for ch in body.chunks(step) {
                sc.buf.extend_from_slice(ch);
                sc.step(false, &mut ins, &mut vis);
            }
            let n = sc.finish(&mut ins, &mut vis).unwrap();
            assert_eq!((n, &got), (want_runs.len(), &want_items), "chunk step {step}");
        }

        // 表头个数写错时流式扫描报一模一样的错
        let mut bad_body = body_of(&[&[("league_a", ""), ("league_b", "")]]);
        let at = bad_body.windows(8).position(|w| w == TAG).unwrap() - 8;
        bad_body[at] = 5;
        let bad_file = save_of(&bad_body);
        let bad_off = split(&bad_file).unwrap();
        assert_eq!(lists(&bad_body).unwrap_err(), scan_lists(&bad_file, bad_off, |_, _| (), |_, _, _| {}).unwrap_err());
    }
}
