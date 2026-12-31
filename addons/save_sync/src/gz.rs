//! 存档正文的 gzip：解压、压缩、CRC32，不用外部库（整个 addons 工作区不引第三方 crate）。
//!
//! 解压是完整的 inflate（存储块、固定和动态哈夫曼）。压缩是 LZ77（哈希链、贪心）加固定哈夫曼码：比 zlib 6 级压得松一些，
//! 存档会大一点，游戏下次存档时自己重新压，大小就回去了。

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GzError(pub String);

impl fmt::Display for GzError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn err<T>(msg: &str) -> Result<T, GzError> {
    Err(GzError(msg.to_string()))
}

// ---------------------------------------------------------------- CRC32（gzip 和存档头用的那种，一次查 8 字节）

const fn crc_tables() -> [[u32; 256]; 8] {
    let mut t = [[0u32; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[0][i] = c;
        i += 1;
    }
    let mut i = 0;
    while i < 256 {
        let mut s = 1;
        while s < 8 {
            let prev = t[s - 1][i];
            t[s][i] = (prev >> 8) ^ t[0][(prev & 0xff) as usize];
            s += 1;
        }
        i += 1;
    }
    t
}

static CRC: [[u32; 256]; 8] = crc_tables();

#[derive(Clone, Copy)]
pub struct Crc32(u32);

impl Default for Crc32 {
    fn default() -> Self {
        Crc32(0xFFFF_FFFF)
    }
}

impl Crc32 {
    pub fn update(&mut self, data: &[u8]) {
        let mut c = self.0;
        let mut chunks = data.chunks_exact(8);
        for ch in &mut chunks {
            let lo = c ^ u32::from_le_bytes([ch[0], ch[1], ch[2], ch[3]]);
            let hi = u32::from_le_bytes([ch[4], ch[5], ch[6], ch[7]]);
            c = CRC[7][(lo & 0xff) as usize]
                ^ CRC[6][((lo >> 8) & 0xff) as usize]
                ^ CRC[5][((lo >> 16) & 0xff) as usize]
                ^ CRC[4][(lo >> 24) as usize]
                ^ CRC[3][(hi & 0xff) as usize]
                ^ CRC[2][((hi >> 8) & 0xff) as usize]
                ^ CRC[1][((hi >> 16) & 0xff) as usize]
                ^ CRC[0][(hi >> 24) as usize];
        }
        for &b in chunks.remainder() {
            c = CRC[0][((c ^ b as u32) & 0xff) as usize] ^ (c >> 8);
        }
        self.0 = c;
    }

    pub fn finish(&self) -> u32 {
        !self.0
    }
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut c = Crc32::default();
    c.update(data);
    c.finish()
}

// ---------------------------------------------------------------- 码表

const LBASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LEXT: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DBASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145,
    8193, 12289, 16385, 24577,
];
const DEXT: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
/// 动态块里码长码的码长按这个顺序给
const CLEN_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

fn fixed_lit_lengths() -> [u8; 288] {
    let mut l = [0u8; 288];
    for (i, v) in l.iter_mut().enumerate() {
        *v = match i {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    l
}

// ---------------------------------------------------------------- 解压

/// 从低位往高位读的位流
struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u64,
    n: u32,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Bits { data, pos: 0, buf: 0, n: 0 }
    }

    #[inline]
    fn refill(&mut self) {
        if self.n <= 56 && self.pos + 8 <= self.data.len() {
            let word = u64::from_le_bytes(self.data[self.pos..self.pos + 8].try_into().unwrap());
            let take = ((64 - self.n) >> 3) as usize;
            if take == 8 {
                self.buf = word;
                self.pos += 8;
                self.n = 64;
            } else {
                let bits = (take as u32) << 3;
                let mask = (1u64 << bits) - 1;
                self.buf |= (word & mask) << self.n;
                self.pos += take;
                self.n += bits;
            }
            return;
        }
        while self.n <= 56 && self.pos < self.data.len() {
            self.buf |= (self.data[self.pos] as u64) << self.n;
            self.pos += 1;
            self.n += 8;
        }
    }

    #[inline]
    fn bits(&mut self, k: u32) -> Result<u32, GzError> {
        if k == 0 {
            return Ok(0);
        }
        if self.n < k {
            self.refill();
            if self.n < k {
                return err("压缩数据提前结束");
            }
        }
        let v = (self.buf & ((1u64 << k) - 1)) as u32;
        self.buf >>= k;
        self.n -= k;
        Ok(v)
    }

    /// 丢掉凑不满一个字节的位（存储块和结尾用）
    fn align(&mut self) {
        let r = self.n % 8;
        self.buf >>= r;
        self.n -= r;
    }

    /// 已经用掉的整字节数（缓冲里还没读的整字节不算）
    fn consumed(&self) -> usize {
        self.pos - (self.n / 8) as usize
    }
}

const FAST: u32 = 10;

/// 范式哈夫曼表：短码查表，长码按位走（定长数组放栈上，大存档几万个动态块也不用反复分配）
struct Huff {
    /// 下标是倒过来的前 FAST 位；0 = 走慢路，否则 (码长 << 9) | 符号
    fast: [u16; 1 << FAST],
    count: [u16; 16],
    symbol: [u16; 288],
}

impl Huff {
    fn new(lengths: &[u8]) -> Result<Huff, GzError> {
        let mut count = [0u16; 16];
        for &l in lengths {
            count[l as usize] += 1;
        }
        count[0] = 0;
        // 码不能超额（不完整的可以：只有一个距离码的块就是这样）
        let mut left: i32 = 1;
        for &c in &count[1..] {
            left <<= 1;
            left -= c as i32;
            if left < 0 {
                return err("哈夫曼码长超额");
            }
        }
        let mut offs = [0u16; 16];
        for len in 1..15 {
            offs[len + 1] = offs[len] + count[len];
        }
        let mut symbol = [0u16; 288];
        for (s, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbol[offs[l as usize] as usize] = s as u16;
                offs[l as usize] += 1;
            }
        }
        let mut fast = [0u16; 1 << FAST];
        let mut next = [0u32; 16];
        let mut code = 0u32;
        for len in 1..16 {
            code = (code + count[len - 1] as u32) << 1;
            next[len] = code;
        }
        for (s, &l) in lengths.iter().enumerate() {
            let l = l as u32;
            if l == 0 {
                continue;
            }
            let c = next[l as usize];
            next[l as usize] += 1;
            if l <= FAST {
                let rev = c.reverse_bits() >> (32 - l);
                let mut j = rev;
                while j < (1 << FAST) {
                    fast[j as usize] = ((l as u16) << 9) | s as u16;
                    j += 1 << l;
                }
            }
        }
        Ok(Huff { fast, count, symbol })
    }

    #[inline]
    fn decode(&self, b: &mut Bits) -> Result<usize, GzError> {
        if b.n < 15 {
            b.refill();
        }
        let e = self.fast[(b.buf & ((1 << FAST) - 1)) as usize];
        if e != 0 {
            let l = (e >> 9) as u32;
            if l <= b.n {
                b.buf >>= l;
                b.n -= l;
                return Ok((e & 511) as usize);
            }
        }
        // 慢路：一位一位地走范式码
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= b.bits(1)? as i32;
            let count = self.count[len] as i32;
            if code - count < first {
                return Ok(self.symbol[(index + (code - first)) as usize] as usize);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        err("哈夫曼码不存在")
    }
}

const WSIZE: usize = 32 * 1024;

/// 解出的数据：整份留着，或者攒到一定量就交给 sink（只留最后 32K 给回指）
struct Out<'s> {
    buf: Vec<u8>,
    sink: Option<&'s mut dyn FnMut(&[u8])>,
    flushed: u64,
}

impl Out<'_> {
    const FLUSH: usize = 8 << 20;

    #[inline]
    fn maybe_flush(&mut self) {
        if self.buf.len() >= Self::FLUSH + WSIZE {
            if let Some(sink) = self.sink.as_mut() {
                let keep = self.buf.len() - WSIZE;
                sink(&self.buf[..keep]);
                self.buf.drain(..keep);
                self.flushed += keep as u64;
            }
        }
    }

    fn finish(&mut self) {
        if let Some(sink) = self.sink.as_mut() {
            sink(&self.buf);
            self.flushed += self.buf.len() as u64;
            self.buf.clear();
        }
    }
}

fn inflate_into(b: &mut Bits, out: &mut Out) -> Result<(), GzError> {
    let fixed_lit = Huff::new(&fixed_lit_lengths())?;
    let fixed_dist = Huff::new(&[5u8; 30])?;
    loop {
        let last = b.bits(1)?;
        match b.bits(2)? {
            0 => {
                b.align();
                let len = b.bits(16)?;
                let nlen = b.bits(16)?;
                if len != !nlen & 0xffff {
                    return err("存储块长度校验不对");
                }
                let mut len = len as usize;
                while len > 0 && b.n >= 8 {
                    out.buf.push((b.buf & 0xff) as u8);
                    b.buf >>= 8;
                    b.n -= 8;
                    len -= 1;
                }
                if b.pos + len > b.data.len() {
                    return err("存储块超出数据");
                }
                out.buf.extend_from_slice(&b.data[b.pos..b.pos + len]);
                b.pos += len;
                out.maybe_flush();
            }
            1 => codes(b, out, &fixed_lit, &fixed_dist)?,
            2 => {
                let (lit, dist) = dynamic_tables(b)?;
                codes(b, out, &lit, &dist)?;
            }
            _ => return err("块类型 3 不存在"),
        }
        if last == 1 {
            return Ok(());
        }
    }
}

fn dynamic_tables(b: &mut Bits) -> Result<(Huff, Huff), GzError> {
    let nlen = b.bits(5)? as usize + 257;
    let ndist = b.bits(5)? as usize + 1;
    let ncode = b.bits(4)? as usize + 4;
    if nlen > 286 || ndist > 30 {
        return err("动态块的码数超出范围");
    }
    let mut clen = [0u8; 19];
    for &i in &CLEN_ORDER[..ncode] {
        clen[i] = b.bits(3)? as u8;
    }
    let ch = Huff::new(&clen)?;
    let mut lengths = vec![0u8; nlen + ndist];
    let mut i = 0;
    while i < nlen + ndist {
        let sym = ch.decode(b)?;
        if sym < 16 {
            lengths[i] = sym as u8;
            i += 1;
            continue;
        }
        let (val, rep) = match sym {
            16 => {
                if i == 0 {
                    return err("重复码前面没有码长");
                }
                (lengths[i - 1], 3 + b.bits(2)? as usize)
            }
            17 => (0, 3 + b.bits(3)? as usize),
            _ => (0, 11 + b.bits(7)? as usize),
        };
        if i + rep > nlen + ndist {
            return err("码长重复超出范围");
        }
        lengths[i..i + rep].fill(val);
        i += rep;
    }
    if lengths[256] == 0 {
        return err("没有块结束码");
    }
    Ok((Huff::new(&lengths[..nlen])?, Huff::new(&lengths[nlen..])?))
}

fn codes(b: &mut Bits, out: &mut Out, lit: &Huff, dist: &Huff) -> Result<(), GzError> {
    loop {
        let sym = lit.decode(b)?;
        if sym < 256 {
            out.buf.push(sym as u8);
            continue;
        }
        if sym == 256 {
            out.maybe_flush();
            return Ok(());
        }
        let li = sym - 257;
        if li >= 29 {
            return err("长度码超出范围");
        }
        let len = LBASE[li] as usize + b.bits(LEXT[li] as u32)? as usize;
        let di = dist.decode(b)?;
        if di >= 30 {
            return err("距离码超出范围");
        }
        let d = DBASE[di] as usize + b.bits(DEXT[di] as u32)? as usize;
        if d > out.buf.len() {
            return err("回指超出已解出的数据");
        }
        let start = out.buf.len() - d;
        if len <= d {
            out.buf.extend_from_within(start..start + len);
        } else if d == 1 {
            let v = out.buf[start];
            out.buf.resize(out.buf.len() + len, v);
        } else {
            for k in 0..len {
                let v = out.buf[start + k];
                out.buf.push(v);
            }
        }
        if out.buf.len() >= Out::FLUSH + WSIZE {
            out.maybe_flush();
        }
    }
}

/// gzip 成员头的长度
fn header_len(data: &[u8]) -> Result<usize, GzError> {
    if data.len() < 18 || data[0] != 0x1f || data[1] != 0x8b || data[2] != 8 {
        return err("不是 gzip");
    }
    let flg = data[3];
    let mut p = 10;
    if flg & 4 != 0 {
        if p + 2 > data.len() {
            return err("gzip 头被截断");
        }
        p += 2 + u16::from_le_bytes([data[p], data[p + 1]]) as usize;
    }
    for bit in [8u8, 16] {
        if flg & bit != 0 {
            while p < data.len() && data[p] != 0 {
                p += 1;
            }
            p += 1;
        }
    }
    if flg & 2 != 0 {
        p += 2;
    }
    if p > data.len() {
        return err("gzip 头被截断");
    }
    Ok(p)
}

/// 一个完整的 gzip 成员解成整份数据；后面不许有别的字节，CRC32 和长度都要对上
pub fn gunzip(data: &[u8]) -> Result<Vec<u8>, GzError> {
    let start = header_len(data)?;
    let isize_hint = u32::from_le_bytes(data[data.len() - 4..].try_into().unwrap()) as usize;
    let mut out = Out { buf: Vec::with_capacity(isize_hint.max(1 << 16)), sink: None, flushed: 0 };
    let mut b = Bits::new(&data[start..]);
    inflate_into(&mut b, &mut out)?;
    let body = out.buf;
    trailer(data, start, &b, crc32(&body), body.len() as u64)?;
    Ok(body)
}

/// 只核对：一边解一边把数据交给 `sink`（内存只留 8M 左右），返回解出的长度和 CRC32；尾部同样要对上
pub fn gunzip_stream(data: &[u8], sink: &mut dyn FnMut(&[u8])) -> Result<(u64, u32), GzError> {
    let start = header_len(data)?;
    let mut crc = Crc32::default();
    let mut total = 0u64;
    let mut both = |chunk: &[u8]| {
        crc.update(chunk);
        total += chunk.len() as u64;
        sink(chunk);
    };
    let mut out = Out { buf: Vec::with_capacity(Out::FLUSH + 2 * WSIZE), sink: Some(&mut both), flushed: 0 };
    let mut b = Bits::new(&data[start..]);
    inflate_into(&mut b, &mut out)?;
    out.finish();
    drop(out);
    let crc = crc.finish();
    trailer(data, start, &b, crc, total)?;
    Ok((total, crc))
}

fn trailer(data: &[u8], start: usize, b: &Bits, crc: u32, len: u64) -> Result<(), GzError> {
    let mut b2 = Bits { data: b.data, pos: b.pos, buf: b.buf, n: b.n };
    b2.align();
    let end = start + b2.consumed();
    if end + 8 != data.len() {
        return err("gzip 尾部的位置不对（后面多了数据或者被截断）");
    }
    let want_crc = u32::from_le_bytes(data[end..end + 4].try_into().unwrap());
    let want_len = u32::from_le_bytes(data[end + 4..end + 8].try_into().unwrap());
    if want_crc != crc {
        return err("解出的数据 CRC32 不对");
    }
    if want_len != len as u32 {
        return err("解出的数据长度不对");
    }
    Ok(())
}

// ---------------------------------------------------------------- 压缩

struct BitW {
    out: Vec<u8>,
    buf: u64,
    n: u32,
}

impl BitW {
    #[inline]
    fn put(&mut self, v: u32, k: u32) {
        self.buf |= (v as u64) << self.n;
        self.n += k;
        if self.n >= 32 {
            self.out.extend_from_slice(&(self.buf as u32).to_le_bytes());
            self.buf >>= 32;
            self.n -= 32;
        }
    }

    /// 补齐到整字节（只在最后用）
    fn flush(&mut self) {
        while self.n > 0 {
            self.out.push(self.buf as u8);
            self.buf >>= 8;
            self.n = self.n.saturating_sub(8);
        }
        self.buf = 0;
    }
}

/// 固定哈夫曼码：(倒过来的码, 码长)
fn fixed_codes() -> ([(u16, u8); 288], [(u16, u8); 30]) {
    let lens = fixed_lit_lengths();
    let mut lit = [(0u16, 0u8); 288];
    let mut count = [0u32; 16];
    for &l in lens.iter() {
        count[l as usize] += 1;
    }
    count[0] = 0;
    let mut next = [0u32; 16];
    let mut code = 0u32;
    for len in 1..16 {
        code = (code + count[len - 1]) << 1;
        next[len] = code;
    }
    for (s, &l) in lens.iter().enumerate() {
        let c = next[l as usize];
        next[l as usize] += 1;
        lit[s] = ((c.reverse_bits() >> (32 - l as u32)) as u16, l);
    }
    let mut dist = [(0u16, 5u8); 30];
    for (d, v) in dist.iter_mut().enumerate() {
        *v = (((d as u32).reverse_bits() >> 27) as u16, 5);
    }
    (lit, dist)
}

fn len_code(len: usize) -> usize {
    // 3..=258 -> 0..=28
    if len == 258 {
        return 28;
    }
    let mut i = 27;
    while LBASE[i] as usize > len {
        i -= 1;
    }
    i
}

fn dist_code(d: usize) -> usize {
    let d = (d - 1) as u32;
    if d < 4 {
        d as usize
    } else {
        let k = 31 - d.leading_zeros();
        (k as usize) * 2 + ((d >> (k - 1)) & 1) as usize
    }
}

const HBITS: u32 = 16;
const MAX_CHAIN: u32 = 48;
const NICE: usize = 128;
const BLOCK_SYMBOLS: usize = 1 << 18;
const MAX_MATCH: usize = 258;
const CHUNK: usize = 1 << 20;
const NONE: u32 = u32::MAX;

#[inline]
fn hash3(data: &[u8], i: usize) -> usize {
    let v = data[i] as u32 | (data[i + 1] as u32) << 8 | (data[i + 2] as u32) << 16;
    (v.wrapping_mul(2_654_435_761) >> (32 - HBITS)) as usize
}

/// 把位置 i 插进哈希链，返回同一个哈希上一次的位置
#[inline]
fn insert(head: &mut [u32], prev: &mut [u32], data: &[u8], i: usize) -> u32 {
    let h = hash3(data, i);
    let c = head[h];
    prev[i & (WSIZE - 1)] = c;
    head[h] = i as u32;
    c
}

#[inline]
fn match_len(data: &[u8], a: usize, b: usize, max: usize) -> usize {
    let mut n = 0;
    while n + 8 <= max {
        let x = u64::from_le_bytes(data[a + n..a + n + 8].try_into().unwrap());
        let y = u64::from_le_bytes(data[b + n..b + n + 8].try_into().unwrap());
        let z = x ^ y;
        if z != 0 {
            return n + (z.trailing_zeros() / 8) as usize;
        }
        n += 8;
    }
    while n < max && data[a + n] == data[b + n] {
        n += 1;
    }
    n
}

/// 压完的结果：输出、输入的长度和 CRC32、gzip 部分（输出）的长度和 CRC32
pub struct GzDone<W> {
    pub out: W,
    pub in_len: u64,
    pub in_crc: u32,
    pub gz_len: u64,
    pub gz_crc: u32,
}

/// 一边喂一边压的 gzip 成员（mtime 0、OS 255，和 Python 的 gzip.compress(..., mtime=0) 一样的头）：LZ77（哈希链、贪心）加
/// 固定哈夫曼码，窗口之外的数据不留，喂多大内存都不涨
pub struct GzWriter<W: std::io::Write> {
    out: W,
    bits: BitW,
    lit: [(u16, u8); 288],
    dist: [(u16, u8); 30],
    /// 还在窗口里的输入（前面至少留 32K 给回指）
    win: Vec<u8>,
    /// 下一个要编码的位置（win 里的下标）
    pos: usize,
    head: Vec<u32>,
    prev: Vec<u32>,
    symbols: usize,
    in_crc: Crc32,
    in_len: u64,
    out_crc: Crc32,
    out_len: u64,
}

impl<W: std::io::Write> GzWriter<W> {
    pub fn new(out: W) -> Self {
        let (lit, dist) = fixed_codes();
        let mut bits = BitW { out: Vec::with_capacity(CHUNK + 4096), buf: 0, n: 0 };
        bits.out.extend_from_slice(&[0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff]);
        // 每个数据块都不是最后一块，最后补一个空的最后块
        bits.put(0, 1);
        bits.put(1, 2);
        GzWriter {
            out,
            bits,
            lit,
            dist,
            win: Vec::with_capacity(3 * CHUNK),
            pos: 0,
            head: vec![NONE; 1 << HBITS],
            prev: vec![NONE; WSIZE],
            symbols: 0,
            in_crc: Crc32::default(),
            in_len: 0,
            out_crc: Crc32::default(),
            out_len: 0,
        }
    }

    pub fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
        self.in_crc.update(data);
        self.in_len += data.len() as u64;
        for piece in data.chunks(CHUNK) {
            self.win.extend_from_slice(piece);
            self.compress(false);
            self.drain(false)?;
            self.slide();
        }
        Ok(())
    }

    pub fn finish(mut self) -> std::io::Result<GzDone<W>> {
        self.compress(true);
        let (c, l) = self.lit[256];
        self.bits.put(c as u32, l as u32);
        // 空的最后块
        self.bits.put(1, 1);
        self.bits.put(1, 2);
        self.bits.put(c as u32, l as u32);
        self.bits.flush();
        let crc = self.in_crc.finish();
        self.bits.out.extend_from_slice(&crc.to_le_bytes());
        self.bits.out.extend_from_slice(&(self.in_len as u32).to_le_bytes());
        self.drain(true)?;
        self.out.flush()?;
        Ok(GzDone { out: self.out, in_len: self.in_len, in_crc: crc, gz_len: self.out_len, gz_crc: self.out_crc.finish() })
    }

    fn drain(&mut self, all: bool) -> std::io::Result<()> {
        if all || self.bits.out.len() >= CHUNK {
            self.out_crc.update(&self.bits.out);
            self.out_len += self.bits.out.len() as u64;
            self.out.write_all(&self.bits.out)?;
            self.bits.out.clear();
        }
        Ok(())
    }

    /// 窗口太长时丢掉前面的（按 32K 的整数倍丢，哈希链按位置取模的下标不变）
    fn slide(&mut self) {
        if self.pos < 2 * WSIZE + CHUNK {
            return;
        }
        let shift = (self.pos - WSIZE) / WSIZE * WSIZE;
        self.win.drain(..shift);
        self.pos -= shift;
        let s = shift as u32;
        for h in self.head.iter_mut().chain(self.prev.iter_mut()) {
            *h = if *h == NONE || *h < s { NONE } else { *h - s };
        }
    }

    /// 能编码的都编码：不是最后时留 MAX_MATCH 多一点不编，好让匹配不被截断
    fn compress(&mut self, last: bool) {
        let GzWriter { bits, lit, dist, win, pos, head, prev, symbols, .. } = self;
        let data: &[u8] = win;
        let n = data.len();
        let limit = if last { n } else { n.saturating_sub(MAX_MATCH + 3) };
        let mut i = *pos;
        while i < limit {
            if *symbols >= BLOCK_SYMBOLS {
                let (c, l) = lit[256];
                bits.put(c as u32, l as u32);
                bits.put(0, 1);
                bits.put(1, 2);
                *symbols = 0;
            }
            let mut best_len = 0usize;
            let mut best_dist = 0usize;
            if i + 3 <= n {
                let mut cand = insert(head, prev, data, i);
                let max = (n - i).min(MAX_MATCH);
                let mut chain = MAX_CHAIN;
                while cand != NONE && chain > 0 {
                    let c = cand as usize;
                    if c >= i || i - c >= WSIZE {
                        break;
                    }
                    let probe = best_len.min(max - 1);
                    if data[c + probe] == data[i + probe] {
                        let l = match_len(data, c, i, max);
                        if l > best_len {
                            best_len = l;
                            best_dist = i - c;
                            if l >= NICE || l == max {
                                break;
                            }
                        }
                    }
                    // 链是按位置取模存的：绕回来的旧值不能再往前走
                    let next = prev[c & (WSIZE - 1)];
                    if next != NONE && next as usize >= c {
                        break;
                    }
                    cand = next;
                    chain -= 1;
                }
            }
            if best_len >= 3 {
                let lc = len_code(best_len);
                let (c, l) = lit[257 + lc];
                bits.put(c as u32, l as u32);
                if LEXT[lc] > 0 {
                    bits.put((best_len - LBASE[lc] as usize) as u32, LEXT[lc] as u32);
                }
                let dc = dist_code(best_dist);
                let (c, l) = dist[dc];
                bits.put(c as u32, l as u32);
                if DEXT[dc] > 0 {
                    bits.put((best_dist - DBASE[dc] as usize) as u32, DEXT[dc] as u32);
                }
                for j in i + 1..i + best_len {
                    if j + 3 <= n {
                        insert(head, prev, data, j);
                    }
                }
                i += best_len;
            } else {
                let (c, l) = lit[data[i] as usize];
                bits.put(c as u32, l as u32);
                i += 1;
            }
            *symbols += 1;
        }
        *pos = i;
    }
}

/// 整份压成一个 gzip 成员
pub fn gzip(data: &[u8]) -> Vec<u8> {
    let mut w = GzWriter::new(Vec::with_capacity(data.len() / 3 + 64));
    w.write(data).expect("写进内存不会失败");
    w.finish().expect("写进内存不会失败").out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(n: usize, seed: u64) -> Vec<u8> {
        // 像存档正文一样：JSON 片段重复很多次、夹着随机字节
        let mut s = seed;
        let mut out = Vec::with_capacity(n);
        let words: [&[u8]; 6] =
            [b"{\"id\":\"league_ahri\",", b"\"range\":130000,", b"\"speed\":0,", b"\"type\":\"Circle\"", b"1HCM\0\0\0\0", b"}]"];
        while out.len() < n {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            if s % 5 == 0 {
                out.push((s >> 24) as u8);
            } else {
                out.extend_from_slice(words[(s % 6) as usize]);
            }
        }
        out.truncate(n);
        out
    }

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn crc32_matches_the_known_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
        let data = sample(100_003, 7);
        let mut c = Crc32::default();
        for part in data.chunks(777) {
            c.update(part);
        }
        assert_eq!(c.finish(), crc32(&data));
    }

    #[test]
    fn round_trip() {
        for (n, seed) in [(0usize, 1u64), (1, 2), (2, 3), (300, 4), (70_000, 5), (1_500_000, 6)] {
            let data = sample(n, seed);
            let gz = gzip(&data);
            assert_eq!(gunzip(&gz).unwrap(), data, "n={n}");
            let mut seen = Vec::new();
            let (len, crc) = gunzip_stream(&gz, &mut |c| seen.extend_from_slice(c)).unwrap();
            assert_eq!((len, crc), (data.len() as u64, crc32(&data)));
            assert_eq!(seen, data);
        }
    }

    /// 一点点喂、喂很多（窗口要滑好几次），结果都要解得回来，长度和 CRC32 都报对
    #[test]
    fn streaming_in_odd_pieces() {
        let data = sample(5_300_000, 11);
        for step in [1usize, 7, 4093, 1 << 20, 3 << 20] {
            let mut w = GzWriter::new(Vec::new());
            let mut fed = 0;
            let mut k = 0usize;
            while fed < data.len() {
                // 前一小段用很小的块，后面放大，不然一字节一字节喂太慢
                let size = if fed < 200_000 { step } else { step.max(65_537 + k % 3) };
                let end = (fed + size).min(data.len());
                w.write(&data[fed..end]).unwrap();
                fed = end;
                k += 1;
            }
            let done = w.finish().unwrap();
            assert_eq!((done.in_len, done.in_crc), (data.len() as u64, crc32(&data)));
            assert_eq!((done.gz_len, done.gz_crc), (done.out.len() as u64, crc32(&done.out)));
            assert_eq!(gunzip(&done.out).unwrap(), data, "step={step}");
        }
    }

    #[test]
    fn long_runs_and_far_matches() {
        let mut data = vec![0u8; 100_000];
        data.extend(std::iter::repeat_n(b'x', 70_000));
        let pat = sample(40_000, 9);
        data.extend_from_slice(&pat);
        data.extend_from_slice(&pat);
        let gz = gzip(&data);
        assert!(gz.len() < data.len() / 4);
        assert_eq!(gunzip(&gz).unwrap(), data);
    }

    /// Python 的 gzip.compress(..., compresslevel=6, mtime=0) 压的（zlib 的动态哈夫曼块）
    #[test]
    fn reads_zlib_output() {
        let mut text = b"{\"id\":\"league_ahri\",\"range\":130000,\"skills\":[".to_vec();
        for i in 0..60 {
            if i > 0 {
                text.push(b',');
            }
            text.extend_from_slice(format!("{{\"id\":\"s{i}\",\"cd\":{},\"type\":\"Circle\"}}", i * 37 % 1000).as_bytes());
        }
        text.extend_from_slice(b"]}");
        let gz = unhex(concat!(
            "1f8b08000000000000ff7dd5bb4a03511485e17739f51467dfce655a1f43444232c4c14124d14242deddc25969e4acfeaf3e366bdfd27a4a73",
            "da96c3f97b793dbc5dd634a5cbe1e3bca4592ce79ca7747d5fb7ed9ae6e7db5f7ccd694ac7539af394be7e3e9734a7a7f572dc96749f90c89e",
            "581d37ba37d5c78ded8d888c2347e46d1c05a216e3a8ec91aa8ea38a28fa386a887a19471d4a668412dc561938c43d137281b93b4117a87b23",
            "ea02f610c22e708f20ee02f8e8045e205f94c80be84b21f402fb9a89bdc2be3ab157d8d7cace1df64d88bdc2be05b157d8b746ec15f65d89bd",
            "c2be1762afb0ef9dd82bec8dd0eb839ec81be44588bc415e9cc81be4a5b1a981bc2a9137c86b107983bc76226f903723f206792b44de20ef99",
            "d01be8dd89bdc3de1bb177d887107b877d04b177d847673b0ffba2c4de615f0ab177d8d74cec1df6d588bdc3be5662efb06f42ec03f62d887d",
            "c0be35621fb0ef4aec03f6bd10fb807defecc9c2de087d3ce8897c405e32910fc88b13f980bcb4fff22ff75fb48923b104090000",
        ));
        assert_eq!(text.len(), 2308);
        assert_eq!(gunzip(&gz).unwrap(), text);
    }

    #[test]
    fn stored_and_trailing_garbage() {
        // 存储块：BFINAL=1 BTYPE=00，LEN=5
        let text = b"abcde";
        let mut gz = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff, 0x01, 5, 0, 0xfa, 0xff];
        gz.extend_from_slice(text);
        gz.extend_from_slice(&crc32(text).to_le_bytes());
        gz.extend_from_slice(&5u32.to_le_bytes());
        assert_eq!(gunzip(&gz).unwrap(), text);
        let mut bad = gz.clone();
        bad.push(0);
        assert!(gunzip(&bad).is_err());
        let mut bad = gz.clone();
        let k = bad.len() - 6;
        bad[k] ^= 1;
        assert!(gunzip(&bad).is_err());
    }

    #[test]
    fn codes_tables() {
        assert_eq!(len_code(3), 0);
        assert_eq!(len_code(10), 7);
        assert_eq!(len_code(11), 8);
        assert_eq!(len_code(257), 27);
        assert_eq!(len_code(258), 28);
        for d in 1..=32768usize {
            let c = dist_code(d);
            assert!(DBASE[c] as usize <= d && d < DBASE[c] as usize + (1 << DEXT[c]), "d={d}");
        }
    }
}
