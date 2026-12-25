//! AmigaDOS's file systems, the old one and the fast one, on floppies and
//! in partitions: enough to list them, take files out and put files in.

use std::time::{SystemTime, UNIX_EPOCH};

/// Somewhere with sectors of 512 bytes.
pub trait Device {
    fn read(&self, n: u64, out: &mut [u8]);
    fn write(&mut self, n: u64, data: &[u8]);
}
impl Device for Vec<u8> {
    fn read(&self, n: u64, out: &mut [u8]) {
        let at = n as usize * 512;
        match self.get(at..at + 512) {
            Some(b) => out.copy_from_slice(b),
            None => out.fill(0),
        }
    }
    fn write(&mut self, n: u64, data: &[u8]) {
        let at = n as usize * 512;
        if let Some(b) = self.get_mut(at..at + 512) {
            b.copy_from_slice(data);
        }
    }
}
impl Device for crate::hd::HardDisc {
    fn read(&self, n: u64, out: &mut [u8]) {
        crate::hd::HardDisc::read(self, n, out)
    }
    fn write(&mut self, n: u64, data: &[u8]) {
        crate::hd::HardDisc::write(self, n, data)
    }
}

type Res<T> = Result<T, String>;

/// Where a file system is on its disc.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    /// `DOS\0` and so on.
    pub kind: u32,
    pub first: u64,
    /// In blocks of its own size.
    pub blocks: u32,
    pub reserved: u32,
    /// Sectors to a block.
    pub sectors: u32,
    pub boot: bool,
}
pub const OFS: u32 = 0x444F_5300;
pub const FFS: u32 = 0x444F_5301;

impl Place {
    pub fn floppy(blocks: u32, kind: u32) -> Place {
        Place { name: "DF0".into(), kind, first: 0, blocks, reserved: 2, sectors: 1, boot: true }
    }
    fn root(&self) -> u32 {
        (self.blocks - 1 + self.reserved) / 2
    }
    pub fn known(&self) -> bool {
        self.kind >> 8 == OFS >> 8 && self.kind & 0xFF < 6
    }
    pub fn kind_name(&self) -> String {
        match self.kind & 0xFF {
            _ if self.kind >> 8 != OFS >> 8 => {
                let b = self.kind.to_be_bytes();
                format!("{}{}{}\\{}", b[0] as char, b[1] as char, b[2] as char, b[3])
            }
            0 => "OFS".into(),
            1 => "FFS".into(),
            2 => "OFS international".into(),
            3 => "FFS international".into(),
            4 => "OFS with directory cache".into(),
            5 => "FFS with directory cache".into(),
            6 => "OFS with long names".into(),
            7 => "FFS with long names".into(),
            n => format!("DOS\\{n}"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// From the root, with slashes.
    pub path: String,
    pub directory: bool,
    pub length: u32,
    /// Seconds since 1970, in the Amiga's own time.
    pub date: i64,
    pub protection: u32,
    pub comment: String,
    pub block: u32,
}
impl Entry {
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap()
    }
    /// `----rwed`: a letter for what's allowed.
    pub fn flags(&self) -> String {
        "hsparwed".chars().enumerate().map(|(i, c)| {
            let set = self.protection >> (7 - i) & 1 != 0;
            // (The last four are upside down.)
            if set == (i < 4) { c } else { '-' }
        }).collect()
    }
}

/// Seconds between 1970 and 1978, which is when the Amiga's clock starts.
const EPOCH: i64 = 2922 * 86400;
/// Text on the Amiga is Latin-1.
pub fn latin(b: &[u8]) -> String {
    b.iter().map(|b| *b as char).collect()
}
pub fn to_latin(s: &str) -> Vec<u8> {
    s.chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'_' }).collect()
}

pub struct Volume<'a> {
    dev: &'a mut dyn Device,
    p: Place,
    /// Longs to a block.
    longs: usize,
    bitmap: Option<Bitmap>,
}
struct Bitmap {
    blocks: Vec<u32>,
    free: Vec<bool>,
    changed: bool,
    next: usize,
}
struct Block(Vec<u8>);
impl Block {
    fn get(&self, i: usize) -> u32 {
        u32::from_be_bytes(self.0[i * 4..i * 4 + 4].try_into().unwrap())
    }
    fn set(&mut self, i: usize, v: u32) {
        self.0[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    fn sum(&self) -> u32 {
        self.0.chunks(4).fold(0u32, |s, c| s.wrapping_add(u32::from_be_bytes(c.try_into().unwrap())))
    }
    fn seal(&mut self, at: usize) {
        self.set(at, 0);
        let s = self.sum();
        self.set(at, s.wrapping_neg());
    }
    fn text(&self, at: usize, max: usize) -> String {
        let n = (self.0[at * 4] as usize).min(max);
        latin(&self.0[at * 4 + 1..at * 4 + 1 + n])
    }
    fn set_text(&mut self, at: usize, max: usize, s: &str) {
        let b = to_latin(s);
        let n = b.len().min(max);
        self.0[at * 4..at * 4 + max + 1].fill(0);
        self.0[at * 4] = n as u8;
        self.0[at * 4 + 1..at * 4 + 1 + n].copy_from_slice(&b[..n]);
    }
    fn set_date(&mut self, at: usize, t: i64) {
        let t = (t - EPOCH).max(0);
        self.set(at, (t / 86400) as u32);
        self.set(at + 1, (t % 86400 / 60) as u32);
        self.set(at + 2, (t % 60 * 50) as u32);
    }
    fn date(&self, at: usize) -> i64 {
        EPOCH + self.get(at) as i64 * 86400 + self.get(at + 1) as i64 * 60 + self.get(at + 2) as i64 / 50
    }
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl<'a> Volume<'a> {
    pub fn open(dev: &'a mut dyn Device, p: &Place) -> Res<Volume<'a>> {
        if !p.known() {
            return Err(format!("It’s a {} volume, which can’t be looked into.", p.kind_name()));
        }
        let v = Volume { dev, p: p.clone(), longs: p.sectors as usize * 128, bitmap: None };
        let r = v.read(p.root())?;
        if r.get(0) != 2 || r.get(v.longs - 1) != 1 || r.sum() != 0 {
            return Err("There’s no AmigaDOS disc there, or it’s damaged.".into());
        }
        Ok(v)
    }

    /// Makes an empty volume.
    pub fn format(dev: &'a mut dyn Device, p: &Place, name: &str) -> Res<Volume<'a>> {
        let mut v = Volume { dev, p: p.clone(), longs: p.sectors as usize * 128, bitmap: None };
        let zero = Block(vec![0; v.longs * 4]);
        for b in 0..p.reserved {
            v.write(b, &zero)?;
        }
        let mut boot = Block(vec![0; v.longs * 4]);
        boot.set(0, p.kind);
        v.write(0, &boot)?;
        let l = v.longs;
        let per = (l - 1) * 32;
        let pages = (p.blocks - p.reserved).div_ceil(per as u32) as usize;
        let root = p.root();
        let extensions = pages.saturating_sub(25).div_ceil(l - 1);
        let first = root + 1;
        let used = pages + extensions;
        if used as u32 + first >= p.blocks {
            return Err("It’s too small.".into());
        }
        let mut r = Block(vec![0; l * 4]);
        r.set(0, 2);
        r.set(3, l as u32 - 56);
        r.set(l - 50, u32::MAX);
        for i in 0..pages.min(25) {
            r.set(l - 49 + i, first + i as u32);
        }
        if extensions > 0 {
            r.set(l - 24, first + pages as u32);
            for e in 0..extensions {
                let mut b = Block(vec![0; l * 4]);
                for i in 0..l - 1 {
                    let k = 25 + e * (l - 1) + i;
                    if k < pages {
                        b.set(i, first + k as u32);
                    }
                }
                if e + 1 < extensions {
                    b.set(l - 1, first + (pages + e + 1) as u32);
                }
                v.write(first + (pages + e) as u32, &b)?;
            }
        }
        let t = now();
        for at in [l - 23, l - 10, l - 7] {
            r.set_date(at, t);
        }
        r.set_text(l - 20, 30, name);
        r.set(l - 1, 1);
        if p.kind & 7 > 3 {
            return Err("New discs can’t have a directory cache.".into());
        }
        r.seal(5);
        v.write(root, &r)?;
        let mut free = vec![true; (p.blocks - p.reserved) as usize];
        for b in root..first + used as u32 {
            free[(b - p.reserved) as usize] = false;
        }
        v.bitmap = Some(Bitmap { blocks: (first..first + pages as u32).collect(), free, changed: true, next: 0 });
        v.flush()?;
        Ok(v)
    }

    fn read(&self, n: u32) -> Res<Block> {
        if n >= self.p.blocks {
            return Err("The disc’s damaged: it points beyond its end.".into());
        }
        let mut b = vec![0; self.longs * 4];
        for (i, s) in b.chunks_mut(512).enumerate() {
            self.dev.read(self.p.first + n as u64 * self.p.sectors as u64 + i as u64, s);
        }
        Ok(Block(b))
    }
    fn write(&mut self, n: u32, b: &Block) -> Res<()> {
        if n >= self.p.blocks {
            return Err("The disc’s damaged: it points beyond its end.".into());
        }
        for (i, s) in b.0.chunks(512).enumerate() {
            self.dev.write(self.p.first + n as u64 * self.p.sectors as u64 + i as u64, s);
        }
        Ok(())
    }
    fn fast(&self) -> bool {
        self.p.kind & 1 != 0
    }
    fn hash(&self, name: &str) -> usize {
        let b = to_latin(name);
        let up = |c: u8| if c.is_ascii_lowercase() || self.p.kind & 7 > 1 && (0xE0..0xFF).contains(&c) && c != 0xF7 { c - 32 } else { c };
        b.iter().fold(b.len(), |h, c| (h * 13 + up(*c) as usize) & 0x7FF) % (self.longs - 56)
    }
    fn same(a: &str, b: &str) -> bool {
        a.to_lowercase() == b.to_lowercase()
    }

    pub fn name(&self) -> Res<String> {
        Ok(self.read(self.p.root())?.text(self.longs - 20, 30))
    }
    /// Bytes free and in all.
    pub fn space(&mut self) -> Res<(u64, u64)> {
        self.load_bitmap()?;
        let b = self.bitmap.as_ref().unwrap();
        let each = if self.fast() { self.longs * 4 } else { self.longs * 4 - 24 } as u64;
        Ok((b.free.iter().filter(|f| **f).count() as u64 * each, b.free.len() as u64 * each))
    }

    fn entry(&self, n: u32, b: &Block, within: &str) -> Entry {
        let l = self.longs;
        let name = b.text(l - 20, 30);
        let kind = b.get(l - 1) as i32;
        Entry {
            path: if within.is_empty() { name } else { format!("{within}/{name}") }, directory: kind > 0 && kind != 3, length: if kind < 0 { b.get(l - 47) } else { 0 }, date: b.date(l - 23), protection: b.get(l - 48), comment: b.text(l - 46, 79), block: n,
        }
    }
    /// What's in a directory, in order of name.
    pub fn list(&self, path: &str) -> Res<Vec<Entry>> {
        let at = self.find(path)?;
        self.list_block(at, path.trim_matches('/'))
    }
    fn list_block(&self, at: u32, path: &str) -> Res<Vec<Entry>> {
        let d = self.read(at)?;
        if (d.get(self.longs - 1) as i32) < 0 {
            return Err(format!("“{path}” isn’t a drawer."));
        }
        let mut out = vec![];
        for i in 0..self.longs - 56 {
            let mut n = d.get(6 + i);
            let mut left = 10_000;
            while n != 0 && left > 0 {
                let b = self.read(n)?;
                if b.get(0) != 2 || b.sum() != 0 {
                    break;
                }
                let mut e = self.entry(n, &b, path);
                if b.get(self.longs - 1) as i32 == -4 {
                    // A link: it's as long as what it's to.
                    if let Ok(t) = self.read(b.get(self.longs - 11)) {
                        e.length = t.get(self.longs - 47);
                    }
                }
                out.push(e);
                n = b.get(self.longs - 4);
                left -= 1;
            }
        }
        out.sort_by_key(|e| e.path.to_lowercase());
        Ok(out)
    }
    /// Everything, with what's in each drawer after it.
    pub fn tree(&self) -> Res<Vec<Entry>> {
        fn go(v: &Volume, at: u32, path: &str, deep: u32, out: &mut Vec<Entry>) -> Res<()> {
            for e in v.list_block(at, path)? {
                let (d, p, b) = (e.directory, e.path.clone(), e.block);
                out.push(e);
                if d && deep < 40 && out.len() < 200_000 {
                    let _ = go(v, b, &p, deep + 1, out);
                }
            }
            Ok(())
        }
        let mut out = vec![];
        go(self, self.p.root(), "", 0, &mut out)?;
        Ok(out)
    }
    fn child(&self, dir: &Block, name: &str) -> Res<Option<u32>> {
        let mut n = dir.get(6 + self.hash(name));
        let mut left = 10_000;
        while n != 0 && left > 0 {
            let b = self.read(n)?;
            if Self::same(&b.text(self.longs - 20, 30), name) {
                return Ok(Some(n));
            }
            n = b.get(self.longs - 4);
            left -= 1;
        }
        Ok(None)
    }
    fn find(&self, path: &str) -> Res<u32> {
        let mut at = self.p.root();
        for part in path.split('/').filter(|p| !p.is_empty()) {
            let d = self.read(at)?;
            at = self.child(&d, part)?.ok_or(format!("There’s no “{path}” on the disc."))?;
        }
        Ok(at)
    }
    pub fn read_file(&self, path: &str) -> Res<Vec<u8>> {
        let mut h = self.read(self.find(path)?)?;
        let l = self.longs;
        if h.get(l - 1) as i32 == -4 {
            h = self.read(h.get(l - 11))?;
        }
        if h.get(l - 1) as i32 != -3 {
            return Err(format!("“{path}” isn’t a file."));
        }
        let length = h.get(l - 47) as usize;
        let mut out = Vec::with_capacity(length.min(1 << 28));
        let mut left = self.p.blocks;
        while out.len() < length {
            for i in 0..l - 56 {
                let n = h.get(l - 51 - i);
                if n == 0 || out.len() >= length {
                    break;
                }
                let b = self.read(n)?;
                let d = if self.fast() { &b.0[..] } else { &b.0[24..24 + (b.get(3) as usize).min(l * 4 - 24)] };
                out.extend(d);
            }
            let next = h.get(l - 2);
            left = left.saturating_sub(1);
            if next == 0 || left == 0 {
                break;
            }
            h = self.read(next)?;
        }
        if out.len() < length {
            return Err(format!("“{path}” is damaged."));
        }
        out.truncate(length);
        Ok(out)
    }

    // MARK: Changing it

    fn load_bitmap(&mut self) -> Res<()> {
        if self.bitmap.is_some() {
            return Ok(());
        }
        let l = self.longs;
        let r = self.read(self.p.root())?;
        let n = (self.p.blocks - self.p.reserved) as usize;
        let pages = n.div_ceil((l - 1) * 32);
        let mut blocks: Vec<u32> = (0..25.min(pages)).map(|i| r.get(l - 49 + i)).collect();
        let mut next = r.get(l - 24);
        while blocks.len() < pages && next != 0 {
            let e = self.read(next)?;
            for i in 0..l - 1 {
                if blocks.len() < pages {
                    blocks.push(e.get(i));
                }
            }
            next = e.get(l - 1);
        }
        if blocks.len() < pages || blocks.contains(&0) {
            return Err("The disc hasn’t got a map of what’s free. It needs validating.".into());
        }
        let mut free = Vec::with_capacity(n);
        for b in &blocks {
            let m = self.read(*b)?;
            for i in 0..(l - 1) * 32 {
                if free.len() < n {
                    free.push(m.get(1 + i / 32) >> (i % 32) & 1 != 0);
                }
            }
        }
        self.bitmap = Some(Bitmap { blocks, free, changed: false, next: (self.p.root() - self.p.reserved) as usize });
        Ok(())
    }
    fn flush(&mut self) -> Res<()> {
        let Some(b) = self.bitmap.take() else { return Ok(()) };
        if b.changed {
            let l = self.longs;
            for (k, n) in b.blocks.iter().enumerate() {
                let mut m = Block(vec![0; l * 4]);
                for i in 0..(l - 1) * 32 {
                    if b.free.get(k * (l - 1) * 32 + i).copied().unwrap_or(false) {
                        m.set(1 + i / 32, m.get(1 + i / 32) | 1 << (i % 32));
                    }
                }
                m.seal(0);
                self.write(*n, &m)?;
            }
        }
        self.bitmap = Some(Bitmap { changed: false, ..b });
        Ok(())
    }
    fn allocate(&mut self) -> Res<u32> {
        let r = self.p.reserved;
        let b = self.bitmap.as_mut().unwrap();
        let n = b.free.len();
        for k in 0..n {
            let i = (b.next + k) % n;
            if b.free[i] {
                b.free[i] = false;
                b.next = i;
                b.changed = true;
                return Ok(i as u32 + r);
            }
        }
        Err("The disc’s full.".into())
    }
    fn release(&mut self, n: u32) {
        let r = self.p.reserved;
        let b = self.bitmap.as_mut().unwrap();
        if let Some(f) = n.checked_sub(r).and_then(|i| b.free.get_mut(i as usize)) {
            *f = true;
            b.changed = true;
        }
    }
    fn writable(&mut self) -> Res<()> {
        if self.p.kind & 7 > 3 {
            return Err("Discs with a directory cache can be read, but not changed.".into());
        }
        self.load_bitmap()
    }
    /// Puts a header in its directory.
    fn link(&mut self, dir: u32, name: &str, n: u32) -> Res<()> {
        let mut d = self.read(dir)?;
        let h = 6 + self.hash(name);
        let first = d.get(h);
        let l = self.longs;
        let mut b = self.read(n)?;
        b.set(l - 4, first);
        b.set(l - 3, dir);
        b.seal(5);
        self.write(n, &b)?;
        d.set(h, n);
        d.set_date(l - 23, now());
        d.seal(5);
        self.write(dir, &d)
    }
    fn unlink(&mut self, n: u32) -> Res<()> {
        let l = self.longs;
        let b = self.read(n)?;
        let (dir, name, next) = (b.get(l - 3), b.text(l - 20, 30), b.get(l - 4));
        let mut at = dir;
        let mut slot = 6 + self.hash(&name);
        loop {
            let mut d = self.read(at)?;
            let to = d.get(slot);
            if to == n {
                d.set(slot, next);
                d.seal(5);
                return self.write(at, &d);
            }
            if to == 0 {
                return Err("The disc’s damaged: a file isn’t where it should be.".into());
            }
            (at, slot) = (to, l - 4);
        }
    }
    fn proper(name: &str) -> Res<()> {
        if name.is_empty() || name.contains(['/', ':']) {
            return Err(format!("“{name}” isn’t a name AmigaDOS allows."));
        }
        Ok(())
    }
    fn short(name: &str) -> String {
        name.chars().take(30).collect()
    }
    /// Makes a drawer, and any it's inside. It's not an error if it's there already.
    pub fn make_directory(&mut self, path: &str) -> Res<u32> {
        self.writable()?;
        let mut at = self.p.root();
        let l = self.longs;
        for part in path.split('/').filter(|p| !p.is_empty()) {
            let part = Self::short(part);
            Self::proper(&part)?;
            let d = self.read(at)?;
            if let Some(n) = self.child(&d, &part)? {
                if (self.read(n)?.get(l - 1) as i32) < 0 {
                    return Err(format!("“{part}” is a file, not a drawer."));
                }
                at = n;
                continue;
            }
            let n = self.allocate()?;
            let mut b = Block(vec![0; l * 4]);
            b.set(0, 2);
            b.set(1, n);
            b.set_date(l - 23, now());
            b.set_text(l - 20, 30, &part);
            b.set(l - 1, 2);
            self.write(n, &b)?;
            self.link(at, &part, n)?;
            at = n;
        }
        self.flush()?;
        Ok(at)
    }
    /// Writes a file, over any that's there.
    pub fn write_file(&mut self, path: &str, data: &[u8], date: Option<i64>, protection: u32) -> Res<()> {
        self.writable()?;
        let path = path.trim_matches('/');
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        let name = Self::short(name);
        Self::proper(&name)?;
        let dir = self.make_directory(dir)?;
        let d = self.read(dir)?;
        if let Some(n) = self.child(&d, &name)? {
            if self.read(n)?.get(self.longs - 1) as i32 > 0 {
                return Err(format!("“{name}” is a drawer."));
            }
            self.delete_block(n)?;
        }
        let l = self.longs;
        let each = if self.fast() { l * 4 } else { l * 4 - 24 };
        let count = data.len().div_ceil(each);
        let free = self.bitmap.as_ref().unwrap().free.iter().filter(|f| **f).count();
        if free < count + 1 + count.saturating_sub(1) / (l - 56) {
            return Err(format!("There isn’t room for “{name}” on the disc."));
        }
        let header = self.allocate()?;
        let mut lists = vec![header];
        for _ in 1..count.div_ceil(l - 56) {
            let n = self.allocate()?;
            lists.push(n);
        }
        let mut blocks = vec![];
        for _ in 0..count {
            blocks.push(self.allocate()?);
        }
        for (i, d) in data.chunks(each).enumerate() {
            let mut b = Block(vec![0; l * 4]);
            if self.fast() {
                b.0[..d.len()].copy_from_slice(d);
            } else {
                b.0[24..24 + d.len()].copy_from_slice(d);
                for (k, v) in [(0, 8), (1, header), (2, i as u32 + 1), (3, d.len() as u32), (4, blocks.get(i + 1).copied().unwrap_or(0))] {
                    b.set(k, v);
                }
                b.seal(5);
            }
            self.write(blocks[i], &b)?;
        }
        for (k, n) in lists.iter().enumerate() {
            let mut b = Block(vec![0; l * 4]);
            let these = blocks.chunks(l - 56).nth(k).unwrap_or(&[]);
            b.set(0, if k == 0 { 2 } else { 16 });
            b.set(1, *n);
            b.set(2, these.len() as u32);
            for (i, d) in these.iter().enumerate() {
                b.set(l - 51 - i, *d);
            }
            if k == 0 {
                b.set(4, blocks.first().copied().unwrap_or(0));
                b.set(l - 48, protection);
                b.set(l - 47, data.len() as u32);
                b.set_date(l - 23, date.unwrap_or_else(now));
                b.set_text(l - 20, 30, &name);
            } else {
                b.set(l - 3, header);
            }
            b.set(l - 2, lists.get(k + 1).copied().unwrap_or(0));
            b.set(l - 1, -3i32 as u32);
            b.seal(5);
            self.write(*n, &b)?;
        }
        self.link(dir, &name, header)?;
        self.flush()
    }
    fn delete_block(&mut self, n: u32) -> Res<()> {
        let l = self.longs;
        let b = self.read(n)?;
        if b.get(l - 1) as i32 > 0 && b.get(l - 1) != 3 {
            for e in self.list_block(n, "")? {
                self.delete_block(e.block)?;
            }
        }
        self.unlink(n)?;
        if b.get(l - 1) as i32 == -3 {
            let (mut h, mut at) = (b, n);
            let mut left = self.p.blocks;
            loop {
                for i in 0..l - 56 {
                    let d = h.get(l - 51 - i);
                    if d == 0 {
                        break;
                    }
                    self.release(d);
                }
                self.release(at);
                at = h.get(l - 2);
                left -= 1;
                if at == 0 || left == 0 {
                    break;
                }
                h = self.read(at)?;
            }
        } else {
            self.release(n);
        }
        Ok(())
    }
    /// Deletes a file, or a drawer and all that's in it.
    pub fn delete(&mut self, path: &str) -> Res<()> {
        self.writable()?;
        let n = self.find(path)?;
        if n == self.p.root() {
            return Err("That’s the whole disc.".into());
        }
        self.delete_block(n)?;
        self.flush()
    }
    pub fn rename(&mut self, path: &str, to: &str) -> Res<()> {
        self.writable()?;
        let to = Self::short(to);
        Self::proper(&to)?;
        let l = self.longs;
        let n = self.find(path)?;
        if n == self.p.root() {
            return self.rename_disc(&to);
        }
        let mut b = self.read(n)?;
        let dir = b.get(l - 3);
        if self.child(&self.read(dir)?, &to)?.is_some_and(|m| m != n) {
            return Err(format!("There’s a “{to}” there already."));
        }
        self.unlink(n)?;
        b.set_text(l - 20, 30, &to);
        b.seal(5);
        self.write(n, &b)?;
        self.link(dir, &to, n)
    }
    pub fn rename_disc(&mut self, to: &str) -> Res<()> {
        let mut r = self.read(self.p.root())?;
        r.set_text(self.longs - 20, 30, to);
        r.seal(5);
        self.write(self.p.root(), &r)
    }
}

/// What a boot block has to add up to.
pub fn seal_boot(b: &mut [u8]) {
    b[4..8].fill(0);
    let mut s = 0u32;
    for c in b[..1024].chunks(4) {
        let (v, carry) = s.overflowing_add(u32::from_be_bytes(c.try_into().unwrap()));
        s = v + carry as u32;
    }
    b[4..8].copy_from_slice(&(!s).to_be_bytes());
}
/// Makes a floppy that starts AmigaDOS.
pub fn install(d: &mut [u8]) {
    // It finds dos.library in the ROM, and gives its address back to be started.
    #[rustfmt::skip]
    const CODE: [u16; 13] = [
        0x43FA, 0x0018,         // lea name(pc),a1
        0x4EAE, 0xFFA0,         // jsr FindResident(a6)
        0x4A80, 0x670A,         // tst.l d0; beq.s no
        0x2040, 0x2068, 0x0016, // move.l d0,a0; move.l rt_Init(a0),a0
        0x7000, 0x4E75,         // moveq #0,d0; rts
        0x70FF, 0x4E75,         // no: moveq #-1,d0; rts
    ];
    d[8..12].copy_from_slice(&880u32.to_be_bytes());
    for (i, w) in CODE.iter().enumerate() {
        d[12 + i * 2..14 + i * 2].copy_from_slice(&w.to_be_bytes());
    }
    d[38..50].copy_from_slice(b"dos.library\0");
    seal_boot(d);
}

/// The file systems on a floppy image, or in a hard disc's partitions.
pub fn places(dev: &dyn Device, blocks: u64) -> Vec<Place> {
    let mut b = [0; 512];
    let long = |b: &[u8], i: usize| u32::from_be_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
    for i in 0..16.min(blocks) {
        dev.read(i, &mut b);
        if !b.starts_with(b"RDSK") {
            continue;
        }
        let mut out = vec![];
        let mut next = long(&b, 7);
        while next != u32::MAX && (next as u64) < blocks && out.len() < 64 {
            dev.read(next as u64, &mut b);
            if !b.starts_with(b"PART") {
                break;
            }
            let e = |i: usize| long(&b, 32 + i);
            let n = (b[36] as usize).min(30);
            let track = e(3) as u64 * e(5) as u64;
            let sectors = (e(1) / 128).max(1) * e(4).max(1);
            let cylinders = (e(10) + 1).saturating_sub(e(9)) as u64;
            out.push(Place {
                name: latin(&b[37..37 + n]), kind: if e(0) >= 16 { e(16) } else { OFS }, first: e(9) as u64 * track, blocks: (cylinders * track / sectors as u64).min(u32::MAX as u64) as u32, reserved: e(6).max(1), sectors, boot: long(&b, 5) & 1 != 0,
            });
            next = long(&b, 4);
        }
        return out;
    }
    dev.read(0, &mut b);
    let mut kind = long(&b, 0);
    if b[..3] != *b"DOS" {
        // (A boot block of the game's own needn't say, though there may be files.)
        kind = OFS;
        dev.read(blocks / 2, &mut b);
        if long(&b, 0) != 2 || long(&b, 127) != 1 {
            return vec![];
        }
    }
    vec![Place { blocks: blocks as u32, ..Place::floppy(blocks as u32, kind) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn files() {
        for (blocks, kind, sectors) in [(1760u32, OFS, 1), (1760, FFS, 1), (3520, FFS + 2, 1), (400_000, FFS, 1), (60_000, FFS, 2)] {
            let mut d = vec![0u8; blocks as usize * 512 * sectors as usize];
            let p = Place { sectors, ..Place::floppy(blocks, kind) };
            let mut v = Volume::format(&mut d, &p, "Test").unwrap();
            let before = v.space().unwrap();
            let big: Vec<u8> = (0..200_000u32).map(|i| (i * 7 + i / 300) as u8).collect();
            v.write_file("S/Startup-Sequence", b"Hello\n", None, 0).unwrap();
            v.write_file("a/b/Big", &big, Some(1_000_000_000), 0).unwrap();
            for i in 0..100 {
                v.write_file(&format!("many/file{i}"), &[i as u8; 10], None, 0).unwrap();
            }
            v.write_file("a/b/BIG", &big[1..], Some(1_000_000_000), 0).unwrap();
            assert_eq!(v.tree().unwrap().len(), 106);
            v.rename("a/b/big", "Other").unwrap();
            let mut v = Volume::open(&mut d, &p).unwrap();
            assert_eq!(v.name().unwrap(), "Test");
            assert_eq!(v.read_file("A/B/other").unwrap(), &big[1..]);
            assert_eq!(v.read_file("s/startup-sequence").unwrap(), b"Hello\n");
            assert_eq!(v.read_file("many/file77").unwrap(), [77; 10]);
            let e = &v.list("a/b").unwrap()[0];
            assert_eq!((e.name(), e.length, e.date, e.flags().as_str()), ("Other", 199_999, 1_000_000_000, "----rwed"));
            for n in ["a", "s", "many"] {
                v.delete(n).unwrap();
            }
            assert_eq!(v.space().unwrap(), before);
            assert!(v.tree().unwrap().is_empty());
        }
    }
}
