//! What Amiga files come wrapped in: ZIP, gzip (as ADZ), LHA and DMS.

use std::io::Read;

type Res<T> = Result<T, String>;

pub struct File {
    pub name: String,
    pub data: Vec<u8>,
}

fn le(b: &[u8], at: usize, n: usize) -> Option<usize> {
    b.get(at..at + n).map(|b| b.iter().rev().fold(0, |v, b| v << 8 | *b as usize))
}
fn be(b: &[u8], at: usize, n: usize) -> usize {
    b.get(at..at + n).map_or(0, |b| b.iter().fold(0, |v, b| v << 8 | *b as usize))
}
const MOST: u64 = 1 << 30;

pub fn is_archive(b: &[u8]) -> bool {
    b.starts_with(b"PK\x03\x04") || is_lha(b)
}
/// CRC-16, as ARC has it.
fn crc16(b: &[u8]) -> usize {
    b.iter().fold(0u16, |c, b| {
        let mut c = c ^ *b as u16;
        for _ in 0..8 {
            c = if c & 1 != 0 { c >> 1 ^ 0xA001 } else { c >> 1 };
        }
        c
    }) as usize
}
fn is_lha(b: &[u8]) -> bool {
    b.len() > 22 && b[2] == b'-' && b[3] == b'l' && matches!(b[4], b'h' | b'z') && b[6] == b'-'
}
/// Everything in a ZIP or LHA.
pub fn files(b: &[u8]) -> Res<Vec<File>> {
    if is_lha(b) { lha(b) } else { zip(b) }
}

pub fn gunzip(b: &[u8]) -> Res<Vec<u8>> {
    let mut out = vec![];
    flate2::read::MultiGzDecoder::new(b).take(MOST).read_to_end(&mut out).map_err(|_| "It’s compressed, but damaged.")?;
    Ok(out)
}

fn zip(b: &[u8]) -> Res<Vec<File>> {
    let bad = || "The ZIP’s damaged.".to_string();
    let end = (0..=b.len().saturating_sub(22)).rev().take(70_000).find(|i| b[*i..].starts_with(b"PK\x05\x06")).ok_or_else(bad)?;
    let n = le(b, end + 10, 2).ok_or_else(bad)?;
    let mut at = le(b, end + 16, 4).ok_or_else(bad)?;
    let mut out = vec![];
    for _ in 0..n {
        if b.get(at..at + 4) != Some(b"PK\x01\x02") {
            return Err(bad());
        }
        let f = |o, n| le(b, at + o, n).ok_or_else(bad);
        let (method, packed, size, name, extra, comment, local) = (f(10, 2)?, f(20, 4)?, f(24, 4)?, f(28, 2)?, f(30, 2)?, f(32, 2)?, f(42, 4)?);
        let raw = b.get(at + 46..at + 46 + name).ok_or_else(bad)?;
        let name_text = String::from_utf8(raw.to_vec()).unwrap_or_else(|_| crate::fs::latin(raw));
        at += 46 + name + extra + comment;
        if name_text.ends_with('/') || name_text.starts_with("__MACOSX") {
            continue;
        }
        let from = local + 30 + le(b, local + 26, 2).ok_or_else(bad)? + le(b, local + 28, 2).ok_or_else(bad)?;
        let d = b.get(from..from + packed).ok_or_else(bad)?;
        let data = match method {
            0 => d.to_vec(),
            8 => {
                let mut v = vec![];
                flate2::read::DeflateDecoder::new(d).take((size as u64).min(MOST)).read_to_end(&mut v).map_err(|_| bad())?;
                v
            }
            _ => return Err("The ZIP’s compressed in a way that isn’t supported.".into()),
        };
        out.push(File { name: name_text, data });
    }
    Ok(out)
}

// MARK: Bits, and Huffman codes

struct Bits<'a> {
    b: &'a [u8],
    at: usize,
}
impl Bits<'_> {
    /// The next so many, without taking them. (There are noughts after the end.)
    fn peek(&self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let i = self.at / 8;
        let v = (0..4).fold(0u64, |v, k| v << 8 | self.b.get(i + k).copied().unwrap_or(0) as u64) << 32;
        (v << (self.at % 8) >> (64 - n)) as u32
    }
    fn take(&mut self, n: u32) -> u32 {
        let v = self.peek(n);
        self.at += n as usize;
        v
    }
    fn over(&self) -> bool {
        self.at > self.b.len() * 8 + 64
    }
}

/// Codes of given lengths, in order: to be looked up sixteen bits at a time.
struct Codes {
    /// The length, and what it means.
    look: Vec<(u8, u16)>,
}
impl Codes {
    fn one(v: u16) -> Codes {
        Codes { look: vec![(0, v); 65536] }
    }
    fn new(lengths: &[u8]) -> Res<Codes> {
        let mut look = vec![];
        for n in 1..=16u8 {
            for (i, l) in lengths.iter().enumerate() {
                if *l == n {
                    look.resize(look.len() + (1usize << (16 - n)), (n, i as u16));
                }
            }
        }
        if look.len() > 65536 {
            return Err("It’s damaged: the codes don’t make sense.".into());
        }
        look.resize(65536, (16, 0));
        Ok(Codes { look })
    }
    fn next(&self, b: &mut Bits) -> u16 {
        let (n, v) = self.look[b.peek(16) as usize];
        b.at += n as usize;
        v
    }
}

// MARK: LHA

/// The `-lh4-` to `-lh7-` methods.
fn lzh(b: &[u8], size: usize, window: u32) -> Res<Vec<u8>> {
    let (np, pbits) = if window > 14 { (window as usize + 1, 5) } else { (14, 4) };
    let mut b = Bits { b, at: 0 };
    let mut out: Vec<u8> = Vec::with_capacity(size);
    let mut left = 0;
    let (mut c, mut p) = (Codes::one(0), Codes::one(0));
    fn lengths(b: &mut Bits, n: usize, bits: u32, special: usize) -> Res<Codes> {
        let count = b.take(bits) as usize;
        if count == 0 {
            return Ok(Codes::one(b.take(bits) as u16));
        }
        let mut l = vec![0u8; n.max(count) + 4];
        let mut i = 0;
        while i < count {
            let mut k = b.take(3);
            if k == 7 {
                while b.take(1) != 0 && k < 17 {
                    k += 1;
                }
            }
            l[i] = k as u8;
            i += 1;
            if i == special {
                i += b.take(2) as usize;
            }
        }
        l.truncate(n.max(count));
        Codes::new(&l)
    }
    while out.len() < size {
        if b.over() {
            return Err("It’s damaged: it stops short.".into());
        }
        if left == 0 {
            left = b.take(16);
            if left == 0 {
                left = 65536;
            }
            let t = lengths(&mut b, 19, 5, 3)?;
            let count = b.take(9) as usize;
            c = if count == 0 {
                Codes::one(b.take(9) as u16)
            } else {
                let mut l = vec![0u8; 510.max(count)];
                let mut i = 0;
                while i < count {
                    match t.next(&mut b) {
                        0 => i += 1,
                        1 => i += b.take(4) as usize + 3,
                        2 => i += b.take(9) as usize + 20,
                        n => {
                            l[i] = n as u8 - 2;
                            i += 1;
                        }
                    }
                }
                Codes::new(&l)?
            };
            p = lengths(&mut b, np, pbits, 99)?;
        }
        left -= 1;
        let v = c.next(&mut b) as usize;
        if v < 256 {
            out.push(v as u8);
            continue;
        }
        let n = v - 256 + 3;
        let d = match p.next(&mut b) as u32 {
            0 => 0,
            k => (1 << (k - 1)) + b.take(k - 1) as usize,
        } + 1;
        for _ in 0..n {
            // (Before the beginning, it's spaces.)
            let v = if d <= out.len() { out[out.len() - d] } else { b' ' };
            out.push(v);
        }
    }
    out.truncate(size);
    Ok(out)
}

fn lha(b: &[u8]) -> Res<Vec<File>> {
    let mut out = vec![];
    let mut at = 0;
    while at + 22 < b.len() && b[at] != 0 && is_lha(&b[at..]) {
        let h = &b[at..];
        let method = &h[2..7];
        let level = h[20];
        let (mut packed, size) = (le(h, 7, 4).unwrap(), le(h, 11, 4).unwrap());
        let mut name = String::new();
        let mut dir = String::new();
        let from;
        let crc = if level < 2 { 22 + h[21] as usize } else { 21 };
        let extensions = |mut i: usize, width: usize, name: &mut String, dir: &mut String| -> usize {
            // Each says how long the next is, at its end.
            loop {
                let Some(n) = le(h, i - width, width).filter(|n| *n > width && i + n <= h.len()) else { return i };
                let e = &h[i..i + n - width];
                match e[0] {
                    1 => *name = crate::fs::latin(&e[1..]),
                    2 => *dir = e[1..].iter().map(|c| if *c == 0xFF { '/' } else { *c as char }).collect(),
                    _ => {}
                }
                i += n;
            }
        };
        match level {
            0 | 1 => {
                let n = h[21] as usize;
                let raw = h.get(22..22 + n).ok_or("The archive’s damaged.")?;
                // (After a nought there's the Amiga's comment.)
                name = crate::fs::latin(raw.split(|c| *c == 0).next().unwrap());
                let end = h[0] as usize + 2;
                from = if level == 1 {
                    let i = extensions(end, 2, &mut name, &mut dir);
                    packed = packed.saturating_sub(i - end);
                    i
                } else {
                    end
                };
            }
            2 => {
                extensions(26, 2, &mut name, &mut dir);
                from = le(h, 0, 2).unwrap();
            }
            _ => return Err("The archive’s newer than is supported.".into()),
        }
        let d = h.get(from..from + packed).ok_or("The archive’s damaged: it stops short.")?;
        let name = dir + &name.replace('\\', "/");
        if method != b"-lhd-" && (size as u64) < MOST {
            let data = match method {
                b"-lh0-" | b"-lz4-" => d.to_vec(),
                b"-lh4-" => lzh(d, size, 12)?,
                b"-lh5-" => lzh(d, size, 13)?,
                b"-lh6-" => lzh(d, size, 15)?,
                b"-lh7-" => lzh(d, size, 16)?,
                b"-lh1-" => lh1(d, size)?,
                _ => return Err(format!("“{name}” is packed with {}, which isn’t supported.", String::from_utf8_lossy(method))),
            };
            if le(h, crc, 2) != Some(crc16(&data)) {
                return Err(format!("The archive’s damaged: “{name}” doesn’t add up."));
            }
            out.push(File { name, data });
        }
        at += from + packed;
    }
    Ok(out)
}

// MARK: LZHUF: codes that change as they go, for -lh1- and DMS's deep

struct Adaptive {
    freq: Vec<u32>,
    parent: Vec<usize>,
    son: Vec<usize>,
    chars: usize,
    /// How often before it's all halved.
    most: u32,
}
impl Adaptive {
    fn new(chars: usize) -> Adaptive {
        let t = chars * 2 - 1;
        let mut a = Adaptive { freq: vec![0; t + 1], parent: vec![0; t + chars], son: vec![0; t], chars, most: 0x8000 };
        for i in 0..chars {
            a.freq[i] = 1;
            a.son[i] = i + t;
            a.parent[i + t] = i;
        }
        let (mut i, mut j) = (0, chars);
        while j < t {
            a.freq[j] = a.freq[i] + a.freq[i + 1];
            a.son[j] = i;
            a.parent[i] = j;
            a.parent[i + 1] = j;
            i += 2;
            j += 1;
        }
        a.freq[t] = 0xFFFF;
        a.parent[t - 1] = 0;
        a
    }
    fn halve(&mut self) {
        let t = self.chars * 2 - 1;
        let mut j = 0;
        for i in 0..t {
            if self.son[i] >= t {
                self.freq[j] = self.freq[i].div_ceil(2);
                self.son[j] = self.son[i];
                j += 1;
            }
        }
        let (mut i, mut j) = (0, self.chars);
        while j < t {
            let f = self.freq[i] + self.freq[i + 1];
            let mut k = j;
            while k > 0 && f < self.freq[k - 1] {
                k -= 1;
            }
            self.freq.copy_within(k..j, k + 1);
            self.freq[k] = f;
            self.son.copy_within(k..j, k + 1);
            self.son[k] = i;
            i += 2;
            j += 1;
        }
        for i in 0..t {
            let k = self.son[i];
            self.parent[k] = i;
            if k < t {
                self.parent[k + 1] = i;
            }
        }
    }
    fn next(&mut self, b: &mut Bits) -> usize {
        let t = self.chars * 2 - 1;
        let root = t - 1;
        let mut c = self.son[root];
        while c < t {
            c = self.son[c + b.take(1) as usize];
        }
        let v = c - t;
        if self.freq[root] == self.most {
            self.halve();
        }
        let mut c = self.parent[v + t];
        loop {
            self.freq[c] += 1;
            let k = self.freq[c];
            let mut l = c + 1;
            if k > self.freq[l] {
                while k > self.freq[l + 1] {
                    l += 1;
                }
                self.freq[c] = self.freq[l];
                self.freq[l] = k;
                let i = self.son[c];
                self.parent[i] = l;
                if i < t {
                    self.parent[i + 1] = l;
                }
                let j = self.son[l];
                self.son[l] = i;
                self.parent[j] = c;
                if j < t {
                    self.parent[j + 1] = c;
                }
                self.son[c] = j;
                c = l;
            }
            c = self.parent[c];
            if c == 0 {
                return v;
            }
        }
    }
}
/// The top six bits of a distance: how long the code for each starting byte is, and what it means.
fn upper(i: u32) -> (u32, u32) {
    // Lengths 3 to 8, with so many codes of each.
    let (mut from, mut code) = (0, 0);
    for (n, count) in [(3, 1), (4, 3), (5, 8), (6, 12), (7, 24), (8, 16)] {
        let each = 1 << (8 - n);
        if i < from + count * each {
            return (n, code + (i - from) / each);
        }
        from += count * each;
        code += count;
    }
    unreachable!()
}
fn distance(b: &mut Bits) -> usize {
    let (n, c) = upper(b.peek(8));
    b.at += n as usize;
    (c << 6 | b.take(6)) as usize
}
fn lh1(b: &[u8], size: usize) -> Res<Vec<u8>> {
    let mut b = Bits { b, at: 0 };
    let mut a = Adaptive::new(314);
    let mut out: Vec<u8> = Vec::with_capacity(size);
    while out.len() < size {
        if b.over() {
            return Err("It’s damaged: it stops short.".into());
        }
        let c = a.next(&mut b);
        if c < 256 {
            out.push(c as u8);
        } else {
            let d = distance(&mut b) + 1;
            for _ in 0..c - 253 {
                let v = if d <= out.len() { out[out.len() - d] } else { b' ' };
                out.push(v);
            }
        }
    }
    out.truncate(size);
    Ok(out)
}

// MARK: DMS

struct Dms {
    text: Vec<u8>,
    quick: usize,
    medium: usize,
    deep: usize,
    tree: Adaptive,
    heavy: usize,
    last: usize,
    c: Codes,
    p: Codes,
}
impl Dms {
    fn new() -> Dms {
        Dms { text: vec![0; 0x4000], quick: 251, medium: 0x3FBE, deep: 0x3FC4, tree: Self::tree(), heavy: 0, last: 0, c: Codes::one(0), p: Codes::one(0) }
    }
    fn tree() -> Adaptive {
        Adaptive::new(314)
    }
    /// After each track, unless it says to keep going.
    fn reset(&mut self) {
        *self = Dms::new();
    }

    fn rle(b: &[u8], size: usize) -> Res<Vec<u8>> {
        let mut out = Vec::with_capacity(size);
        let mut i = 0;
        let mut next = || {
            i += 1;
            b.get(i - 1).copied().ok_or("The DMS is damaged.")
        };
        while out.len() < size {
            let a = next()?;
            if a != 0x90 {
                out.push(a);
                continue;
            }
            let n = next()?;
            if n == 0 {
                out.push(a);
                continue;
            }
            let v = next()?;
            let n = if n == 0xFF { (next()? as usize) << 8 | next()? as usize } else { n as usize };
            if out.len() + n > size {
                return Err("The DMS is damaged.".into());
            }
            out.resize(out.len() + n, v);
        }
        Ok(out)
    }
    fn quick(&mut self, b: &[u8], size: usize) -> Vec<u8> {
        let mut b = Bits { b, at: 0 };
        let mut out = Vec::with_capacity(size + 8);
        while out.len() < size {
            if b.take(1) != 0 {
                let v = b.take(8) as u8;
                self.text[self.quick & 0xFF] = v;
                self.quick += 1;
                out.push(v);
            } else {
                let n = b.take(2) as usize + 2;
                let mut i = self.quick.wrapping_sub(b.take(8) as usize + 1);
                for _ in 0..n {
                    let v = self.text[i & 0xFF];
                    i = i.wrapping_add(1);
                    self.text[self.quick & 0xFF] = v;
                    self.quick += 1;
                    out.push(v);
                }
            }
        }
        self.quick = (self.quick + 5) & 0xFF;
        out.truncate(size);
        out
    }
    fn medium(&mut self, b: &[u8], size: usize) -> Vec<u8> {
        const MASK: usize = 0x3FFF;
        let mut b = Bits { b, at: 0 };
        let mut out = Vec::with_capacity(size + 64);
        while out.len() < size {
            if b.take(1) != 0 {
                let v = b.take(8) as u8;
                self.text[self.medium & MASK] = v;
                self.medium += 1;
                out.push(v);
                continue;
            }
            let c = b.take(8);
            let (n, code) = upper(c);
            let length = code as usize + 3;
            let c = (c << n | b.take(n)) & 0xFF;
            let (n, code) = upper(c);
            let c = (code << 8) | (c << n | b.take(n)) & 0xFF;
            let mut i = self.medium.wrapping_sub(c as usize + 1);
            for _ in 0..length {
                let v = self.text[i & MASK];
                i = i.wrapping_add(1);
                self.text[self.medium & MASK] = v;
                self.medium += 1;
                out.push(v);
            }
        }
        self.medium = (self.medium + 66) & MASK;
        out.truncate(size);
        out
    }
    fn deep(&mut self, b: &[u8], size: usize) -> Vec<u8> {
        const MASK: usize = 0x3FFF;
        let mut b = Bits { b, at: 0 };
        let mut out = Vec::with_capacity(size + 64);
        while out.len() < size && !b.over() {
            let c = self.tree.next(&mut b);
            if c < 256 {
                self.text[self.deep & MASK] = c as u8;
                self.deep += 1;
                out.push(c as u8);
            } else {
                // (Eight bits below, rather than LZHUF's six.)
                let k = b.take(8);
                let (n, code) = upper(k);
                let d = ((code << 8) | (k << n | b.take(n)) & 0xFF) as usize;
                let mut i = self.deep.wrapping_sub(d + 1);
                for _ in 0..c - 253 {
                    let v = self.text[i & MASK];
                    i = i.wrapping_add(1);
                    self.text[self.deep & MASK] = v;
                    self.deep += 1;
                    out.push(v);
                }
            }
        }
        self.deep = (self.deep + 60) & MASK;
        out.resize(size, 0);
        out
    }
    fn heavy(&mut self, b: &[u8], size: usize, flags: u8, two: bool) -> Res<Vec<u8>> {
        let (np, mask) = if two { (15, 0x1FFF) } else { (14, 0xFFF) };
        let mut b = Bits { b, at: 0 };
        if flags & 2 != 0 {
            let n = b.take(9) as usize;
            self.c = if n > 0 {
                let mut l = vec![0u8; 510.max(n)];
                for l in &mut l[..n] {
                    *l = b.take(5) as u8;
                }
                Codes::new(&l)?
            } else {
                Codes::one(b.take(9) as u16)
            };
            let n = b.take(5) as usize;
            self.p = if n > 0 {
                let mut l = vec![0u8; 20.max(n)];
                for l in &mut l[..n] {
                    *l = b.take(4) as u8;
                }
                Codes::new(&l)?
            } else {
                Codes::one(b.take(5) as u16)
            };
        }
        let mut out = Vec::with_capacity(size + 256);
        while out.len() < size {
            if b.over() {
                return Err("The DMS is damaged: it stops short.".into());
            }
            let c = self.c.next(&mut b) as usize;
            if c < 256 {
                self.text[self.heavy & mask] = c as u8;
                self.heavy += 1;
                out.push(c as u8);
                continue;
            }
            let k = self.p.next(&mut b) as usize;
            // (One of them means the same as last time.)
            if k != np - 1 {
                self.last = if k > 0 { b.take(k as u32 - 1) as usize | 1 << (k - 1) } else { 0 };
            }
            let mut i = self.heavy.wrapping_sub(self.last + 1);
            for _ in 0..c - 253 {
                let v = self.text[i & mask];
                i = i.wrapping_add(1);
                self.text[self.heavy & mask] = v;
                self.heavy += 1;
                out.push(v);
            }
        }
        out.truncate(size);
        Ok(out)
    }
}

pub fn is_dms(b: &[u8]) -> bool {
    b.starts_with(b"DMS!")
}
/// The disc in a DMS, as an ADF.
pub fn dms(b: &[u8]) -> Res<Vec<u8>> {
    let info = be(b, 10, 2);
    if info & 2 != 0 {
        return Err("The DMS is locked with a password.".into());
    }
    let mut out = vec![0u8; 901_120];
    let mut at = 56;
    let mut d = Dms::new();
    let mut any = false;
    while at + 20 <= b.len() && &b[at..at + 2] == b"TR" {
        let h = &b[at..at + 20];
        let (n, packed, middle, size, flags, mode) = (be(h, 2, 2), be(h, 6, 2), be(h, 8, 2), be(h, 10, 2), h[12], h[13]);
        let data = b.get(at + 20..at + 20 + packed).ok_or("The DMS is damaged: it stops short.")?;
        at += 20 + packed;
        // (The sum of what's inside is wrong in some that are otherwise fine: this one's what tells.)
        if crc16(data) != be(h, 16, 2) {
            return Err(format!("The DMS is damaged: track {n} doesn’t add up."));
        }
        // (Banners, and the text that comes with some, aren't tracks.)
        if n >= 80 || n < 80 && size <= 2048 {
            continue;
        }
        let t = match mode {
            0 => data.to_vec(),
            1 => Dms::rle(data, size)?,
            2 => Dms::rle(&d.quick(data, middle), size)?,
            3 => Dms::rle(&d.medium(data, middle), size)?,
            4 => Dms::rle(&d.deep(data, middle), size)?,
            5 | 6 => {
                let v = d.heavy(data, middle, flags, mode == 6)?;
                if flags & 4 != 0 { Dms::rle(&v, size)? } else { v }
            }
            _ => return Err("The DMS is packed in a way that isn’t known.".into()),
        };
        if flags & 1 == 0 {
            d.reset();
        }
        // A cylinder at a time, or for high density twice that.
        let from = n * size.max(11264);
        if from + t.len() > out.len() {
            out.resize(1_802_240, 0);
        }
        if from + t.len() <= out.len() {
            out[from..from + t.len()].copy_from_slice(&t);
        }
        any = true;
    }
    if any { Ok(out) } else { Err("There’s no disc in that DMS.".into()) }
}
