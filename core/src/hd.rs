//! Hard discs: images that change in memory, and get written to their files
//! when it suits. What a file held when it was opened is remembered, so the
//! machine can be taken back in time and its discs with it.

use std::collections::HashMap;
use std::fs::File;
use std::sync::{Arc, Mutex};

pub type Block = Arc<[u8]>;

#[cfg(unix)]
fn read_at(f: &File, out: &mut [u8], at: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(f, out, at)
}
#[cfg(unix)]
fn write_at(f: &File, b: &[u8], at: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(f, b, at)
}
// (In a browser, which hasn't got those.)
#[cfg(not(unix))]
fn read_at(mut f: &File, out: &mut [u8], at: u64) -> std::io::Result<()> {
    use std::io::{Read, Seek, SeekFrom};
    f.seek(SeekFrom::Start(at))?;
    f.read_exact(out)
}
#[cfg(not(unix))]
fn write_at(mut f: &File, b: &[u8], at: u64) -> std::io::Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    f.seek(SeekFrom::Start(at))?;
    f.write_all(b)
}

enum Source {
    Memory(Vec<u8>),
    File(File),
}

/// The file, and what's been done to it since.
struct Shared {
    source: Source,
    /// What was there to begin with, of blocks that have been written.
    originals: HashMap<u64, Block>,
    /// What's there now.
    written: HashMap<u64, Block>,
}

#[derive(Clone)]
pub struct HardDisc {
    pub name: String,
    pub path: Option<String>,
    pub read_only: bool,
    blocks: u64,
    /// Blocks before the image's own: a made-up partition table, for images that are only a partition.
    front: Arc<Vec<u8>>,
    pub changes: Arc<HashMap<u64, Block>>,
    shared: Arc<Mutex<Shared>>,
    pub reads: u64,
    pub writes: u64,
}

impl HardDisc {
    pub fn open(path: &str) -> Result<HardDisc, String> {
        let options = std::fs::OpenOptions::new().read(true).write(true).open(path);
        let (file, read_only) = match options {
            Ok(f) => (f, false),
            Err(_) => (File::open(path).map_err(|e| format!("“{path}” can’t be opened: {e}."))?, true),
        };
        let length = file.metadata().map_err(|e| e.to_string())?.len();
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        let mut d = HardDisc::with(Source::File(file), length, name)?;
        d.path = Some(path.into());
        d.read_only = read_only;
        Ok(d)
    }
    pub fn from_bytes(data: Vec<u8>, name: &str) -> Result<HardDisc, String> {
        let n = data.len() as u64;
        HardDisc::with(Source::Memory(data), n, name.into())
    }
    fn with(source: Source, length: u64, name: String) -> Result<HardDisc, String> {
        if length < 64 * 1024 {
            return Err("That’s too small to be a hard disc image.".into());
        }
        let mut d = HardDisc {
            name, path: None, read_only: false, blocks: length / 512, front: Arc::new(vec![]), changes: Arc::default(), shared: Arc::new(Mutex::new(Shared { source, originals: HashMap::new(), written: HashMap::new() })), reads: 0, writes: 0,
        };
        // Is there a partition table?
        let mut b = [0; 512];
        for i in 0..16 {
            d.read(i, &mut b);
            if b.starts_with(b"RDSK") {
                return Ok(d);
            }
        }
        d.read(0, &mut b);
        if b.starts_with(b"DOS") || b.starts_with(b"PFS") || b.starts_with(b"SFS") || b.starts_with(b"PDS") {
            let kind = u32::from_be_bytes(b[..4].try_into().unwrap());
            // Just a partition: 32 sectors to a track and one head is what everyone makes them with.
            let front = crate::rdb::table(d.blocks, kind);
            d.blocks = d.blocks / 32 * 32 + front.len() as u64 / 512;
            d.front = Arc::new(front);
        }
        Ok(d)
    }

    pub fn blocks(&self) -> u64 {
        self.blocks
    }
    /// Cylinders, heads and sectors, as IDE has it.
    pub fn geometry(&self) -> (u32, u32, u32) {
        let (h, s) = if self.front.is_empty() { (16u32, 63u32) } else { (1, 32) };
        let (h, s) = if self.blocks / (h as u64 * s as u64) > 65535 || h == 1 { (16, 63) } else { (h, s) };
        ((self.blocks / (h as u64 * s as u64)).min(16383) as u32, h, s)
    }
    pub fn read(&self, n: u64, out: &mut [u8]) {
        if let Some(b) = self.changes.get(&n) {
            out.copy_from_slice(b);
            return;
        }
        self.original(n, out);
    }
    fn original(&self, n: u64, out: &mut [u8]) {
        let front = self.front.len() as u64 / 512;
        if n < front {
            out.copy_from_slice(&self.front[n as usize * 512..][..512]);
            return;
        }
        let n = n - front;
        let s = self.shared.lock().unwrap();
        if let Some(b) = s.originals.get(&n) {
            out.copy_from_slice(b);
            return;
        }
        s.fetch(n, out);
    }
    pub fn write(&mut self, n: u64, data: &[u8]) {
        if n < self.blocks && !self.read_only {
            Arc::make_mut(&mut self.changes).insert(n, data.into());
            self.writes += 1;
        }
    }
    /// Whether there's anything the file hasn't got.
    pub fn unsaved(&self) -> bool {
        let s = self.shared.lock().unwrap();
        let front = self.front.len() as u64 / 512;
        self.changes.iter().any(|(n, b)| *n >= front && s.written.get(&(n - front)).is_none_or(|w| !Arc::ptr_eq(w, b) && w != b)) || s.written.len() > self.changes.len()
    }
    /// Makes the file what the disc is now.
    pub fn save(&self) -> Result<usize, String> {
        let mut s = self.shared.lock().unwrap();
        let front = self.front.len() as u64 / 512;
        let mut todo: Vec<(u64, Block)> = vec![];
        for (n, b) in self.changes.iter() {
            let Some(n) = n.checked_sub(front) else { continue };
            if s.written.get(&n).is_none_or(|w| w != b) {
                todo.push((n, b.clone()));
            }
        }
        // And whatever's been undone by going back in time.
        for n in s.written.keys() {
            if !self.changes.contains_key(&(n + front)) && s.written[n] != s.originals[n] {
                todo.push((*n, s.originals[n].clone()));
            }
        }
        todo.sort_by_key(|t| t.0);
        for (n, b) in &todo {
            if !s.originals.contains_key(n) {
                let mut was = [0; 512];
                s.fetch(*n, &mut was);
                s.originals.insert(*n, was.as_slice().into());
            }
            if let Source::File(f) = &s.source {
                write_at(f, b, n * 512).map_err(|e| format!("“{}” couldn’t be written to: {e}.", self.name))?;
            }
            s.written.insert(*n, b.clone());
        }
        if let (Source::File(f), false) = (&s.source, todo.is_empty()) {
            let _ = f.sync_data();
        }
        Ok(todo.len())
    }
    /// The whole image as it is.
    pub fn image(&self) -> Vec<u8> {
        let front = self.front.len() as u64 / 512;
        let mut out = vec![0; ((self.blocks - front) * 512) as usize];
        for (i, b) in out.chunks_mut(512).enumerate() {
            self.read(i as u64 + front, b);
        }
        out
    }

    /// What IDENTIFY says.
    pub(crate) fn identify(&self, unit: usize) -> Vec<u8> {
        let (c, h, s) = self.geometry();
        let mut w = [0u16; 256];
        w[0] = 0x40;
        (w[1], w[3], w[6]) = (c as u16, h as u16, s as u16);
        w[47] = 0x8010;
        w[49] = 0x200;
        w[53] = 1;
        (w[54], w[55], w[56]) = (w[1], w[3], w[6]);
        let chs = c * h * s;
        (w[57], w[58]) = (chs as u16, (chs >> 16) as u16);
        let n = self.blocks.min(0x0FFF_FFFF) as u32;
        (w[60], w[61]) = (n as u16, (n >> 16) as u16);
        w[80] = 0x1E;
        let mut text = |at: usize, n: usize, t: &str| {
            let mut b: Vec<u8> = t.bytes().map(|c| if c.is_ascii_graphic() { c } else { b' ' }).collect();
            b.resize(n * 2, b' ');
            for i in 0..n {
                w[at + i] = (b[i * 2] as u16) << 8 | b[i * 2 + 1] as u16;
            }
        };
        text(10, 10, &format!("{}", unit + 1));
        text(23, 4, "1.0");
        text(27, 20, "MacAmiga hard disc");
        // (Low byte first, on the cable.)
        w.iter().flat_map(|w| w.to_le_bytes()).collect()
    }
}
impl Shared {
    fn fetch(&self, n: u64, out: &mut [u8]) {
        out.fill(0);
        match &self.source {
            Source::Memory(m) => {
                let at = n as usize * 512;
                if let Some(b) = m.get(at..at + 512) {
                    out.copy_from_slice(b);
                }
            }
            Source::File(f) => {
                let _ = read_at(f, out, n * 512);
            }
        }
    }
}
