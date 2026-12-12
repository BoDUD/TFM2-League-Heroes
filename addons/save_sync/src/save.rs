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

/// 在 data 里找 needle（先找首字节）
fn find(data: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    let first = needle[0];
    let mut i = from;
    while i + needle.len() <= data.len() {
        let p = i + data[i..data.len() - needle.len() + 1].iter().position(|&c| c == first)?;
        if &data[p..p + needle.len()] == needle {
            return Some(p);
        }
        i = p + 1;
    }
    None
}

/// 每个带标记、带长度、长度正好落在右括号上、JSON 读得进、"id" 对得上的英雄副本
pub fn entries(body: &[u8]) -> Vec<Entry> {
    const START: &[u8] = b"{\"id\":\"";
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(p) = find(body, from, START) {
        // 和正则 \{"id":"([a-z][a-z0-9_]*)" 一样认 id
        let id_start = p + START.len();
        let mut q = id_start;
        if q < body.len() && body[q].is_ascii_lowercase() {
            q += 1;
            while q < body.len() && (body[q].is_ascii_lowercase() || body[q].is_ascii_digit() || body[q] == b'_') {
                q += 1;
            }
        }
        if q == id_start || q >= body.len() || body[q] != b'"' {
            from = p + 1;
            continue;
        }
        from = q + 1;
        if p < 16 || body[p - 16..p - 8] != TAG {
            continue;
        }
        let ln = u64::from_le_bytes(body[p - 8..p].try_into().unwrap());
        if !(2..=1 << 26).contains(&ln) || p as u64 + ln > body.len() as u64 {
            continue;
        }
        let end = p + ln as usize;
        if body[end - 1] != b'}' {
            continue;
        }
        let id = &body[id_start..q];
        if json::top_level_id(&body[p..end]).as_deref().map(str::as_bytes) != Some(id) {
            continue;
        }
        out.push(Entry { start: p - 16, end, id: String::from_utf8_lossy(id).into_owned() });
        // 副本里面不会再有带标记的副本（JSON 里不会有原样的 0 字节）
        from = end;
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
}
