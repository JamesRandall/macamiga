//! Floppy discs and their drives. A disc's kept as its sectors where it
//! can be, and as raw tracks where it can't (copy protection, or something
//! other than AmigaDOS wrote it). Tracks are turned into MFM as the head
//! gets to them.

use crate::board::Board;
use crate::state::{State, Sync};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const SECTOR: usize = 512;
/// Bytes of MFM in a track, as this drive turns.
pub const TRACK: usize = 12668;

/// A track that isn't in AmigaDOS's format: its MFM, and how many bits of it there are.
#[derive(Clone, PartialEq, Debug)]
pub struct Raw {
    pub data: Vec<u8>,
    pub bits: u32,
}

#[derive(Clone, Default)]
pub struct Disc {
    pub data: Vec<u8>,
    /// Sectors to a track: 11, or 22 for high density.
    pub sectors: usize,
    pub raw: BTreeMap<u16, Raw>,
    pub protected: bool,
    pub changed: bool,
    pub name: String,
    /// Where it's kept.
    pub file: Option<String>,
}

impl Disc {
    pub fn blank(high: bool) -> Disc {
        let sectors = if high { 22 } else { 11 };
        Disc { data: vec![0; 160 * sectors * SECTOR], sectors, ..Default::default() }
    }
    pub fn from_adf(data: &[u8]) -> Result<Disc, String> {
        if data.starts_with(b"UAE-1ADF") {
            return Disc::extended(data);
        }
        if data.starts_with(b"UAE--ADF") {
            return Disc::old_extended(data);
        }
        if data.starts_with(b"CAPS") {
            return Err("This is an IPF image, which needs a decoder that can’t be included. An ADF of the same disk will work.".into());
        }
        let track = 11 * SECTOR;
        // (Some have an extra cylinder or few.)
        let n = data.len();
        let (sectors, tracks) = if n >= 2 * 160 * track - 2 * track { (22, n / (2 * track)) } else { (11, n.div_ceil(track)) };
        if n < 1024 || tracks > 168 || n % 512 != 0 && n % track != 0 {
            return Err("That isn’t an Amiga disk image.".into());
        }
        let mut d = Disc { data: data.to_vec(), sectors, ..Default::default() };
        d.data.resize(tracks.max(160) * sectors * SECTOR, 0);
        Ok(d)
    }
    fn extended(data: &[u8]) -> Result<Disc, String> {
        let bad = || "This extended ADF is damaged.".to_string();
        let n = u16::from_be_bytes(data.get(10..12).ok_or_else(bad)?.try_into().unwrap()) as usize;
        let mut d = Disc::blank(false);
        let mut at = 12 + n * 12;
        for t in 0..n.min(168) {
            let e = data.get(12 + t * 12..24 + t * 12).ok_or_else(bad)?;
            let word = |i: usize| u32::from_be_bytes(e[i..i + 4].try_into().unwrap());
            let (kind, length, bits) = (e[3], word(4) as usize, word(8));
            let body = data.get(at..at + length).ok_or_else(bad)?;
            at += length;
            if t >= 160 && d.data.len() < (t + 1) * 11 * SECTOR {
                d.data.resize((t + 1) * 11 * SECTOR, 0);
            }
            if kind == 0 {
                let to = t * 11 * SECTOR;
                let n = length.min(11 * SECTOR);
                d.data[to..to + n].copy_from_slice(&body[..n]);
            } else {
                d.raw.insert(t as u16, Raw { data: body.to_vec(), bits: bits.min(length as u32 * 8) });
            }
        }
        d.settle();
        Ok(d)
    }
    fn old_extended(data: &[u8]) -> Result<Disc, String> {
        let bad = || "This extended ADF is damaged.".to_string();
        let mut d = Disc::blank(false);
        let mut at = 8 + 160 * 4;
        for t in 0..160 {
            let e = data.get(8 + t * 4..12 + t * 4).ok_or_else(bad)?;
            let sync = u16::from_be_bytes([e[0], e[1]]);
            let length = u16::from_be_bytes([e[2], e[3]]) as usize;
            let body = data.get(at..at + length).ok_or_else(bad)?;
            at += length;
            if sync == 0 {
                let n = length.min(11 * SECTOR);
                d.data[t * 11 * SECTOR..][..n].copy_from_slice(&body[..n]);
            } else {
                let mut v = sync.to_be_bytes().to_vec();
                v.extend(body);
                let bits = v.len() as u32 * 8;
                d.raw.insert(t as u16, Raw { data: v, bits });
            }
        }
        Ok(d)
    }
    /// Raw tracks that are in AmigaDOS's format after all become sectors.
    fn settle(&mut self) {
        for t in self.raw.keys().copied().collect::<Vec<_>>() {
            let r = &self.raw[&t];
            if let Some(s) = decode(&r.data, r.bits, t, self.sectors) {
                let to = t as usize * self.sectors * SECTOR;
                self.data[to..to + s.len()].copy_from_slice(&s);
                self.raw.remove(&t);
            }
        }
    }
    /// As a file: an ADF, or an extended one if it has to be.
    pub fn to_adf(&self) -> Vec<u8> {
        if self.raw.is_empty() {
            return self.data.clone();
        }
        let track = self.sectors * SECTOR;
        let n = self.data.len() / track;
        let mut out = b"UAE-1ADF".to_vec();
        out.extend((n as u32).to_be_bytes());
        let mut body: Vec<u8> = vec![];
        for t in 0..n {
            match self.raw.get(&(t as u16)) {
                Some(r) => {
                    out.extend(1u32.to_be_bytes());
                    out.extend((r.data.len() as u32).to_be_bytes());
                    out.extend(r.bits.to_be_bytes());
                    body.extend(&r.data);
                }
                None => {
                    out.extend(0u32.to_be_bytes());
                    out.extend((track as u32).to_be_bytes());
                    out.extend((track as u32 * 8).to_be_bytes());
                    body.extend(&self.data[t * track..(t + 1) * track]);
                }
            }
        }
        out.extend(body);
        out
    }
    pub fn high_density(&self) -> bool {
        self.sectors == 22
    }
    /// A track as the head reads it.
    pub fn track(&self, t: u16) -> Raw {
        if let Some(r) = self.raw.get(&t) {
            return r.clone();
        }
        let size = self.sectors * SECTOR;
        let at = t as usize * size;
        match self.data.get(at..at + size) {
            Some(s) => encode(s, t, self.sectors),
            // Beyond the end: nothing but noise.
            None => Raw { data: vec![0xAA; TRACK], bits: TRACK as u32 * 8 },
        }
    }
    /// A track's been written.
    fn put(&mut self, t: u16, r: Raw) {
        self.changed = true;
        let size = self.sectors * SECTOR;
        let at = t as usize * size;
        if self.data.len() < at + size {
            self.data.resize(at + size, 0);
        }
        match decode(&r.data, r.bits, t, self.sectors) {
            Some(s) => {
                self.data[at..at + size].copy_from_slice(&s);
                self.raw.remove(&t);
            }
            None => {
                self.raw.insert(t, r);
            }
        }
    }
    pub fn bytes(&self) -> usize {
        self.data.len() + self.raw.values().map(|r| r.data.len()).sum::<usize>()
    }
}

const EVEN: u32 = 0x5555_5555;

/// Bytes into MFM's data bits (the clocks come after), odd bits first.
fn split(out: &mut Vec<u32>, words: &[u32]) {
    out.extend(words.iter().map(|w| w >> 1 & EVEN));
    out.extend(words.iter().map(|w| w & EVEN));
}
fn sum(words: &[u32]) -> u32 {
    words.iter().fold(0, |a, w| a ^ w) & EVEN
}

pub fn encode(sectors: &[u8], track: u16, count: usize) -> Raw {
    let total = TRACK * count / 11;
    let mut out: Vec<u8> = Vec::with_capacity(total);
    for (s, data) in sectors.chunks(SECTOR).enumerate() {
        let info = 0xFF00_0000 | (track as u32) << 16 | (s as u32) << 8 | (count - s) as u32;
        out.extend([if out.last().is_some_and(|b| b & 1 != 0) { 0x2A } else { 0xAA }, 0xAA, 0xAA, 0xAA]);
        out.extend([0x44, 0x89, 0x44, 0x89]);
        let mut head = vec![];
        split(&mut head, &[info]);
        split(&mut head, &[0; 4]);
        let mut body = vec![];
        let words: Vec<u32> = data.chunks(4).map(|c| u32::from_be_bytes(c.try_into().unwrap())).collect();
        split(&mut body, &words);
        let (a, b) = (sum(&head), sum(&body));
        // (Checksums are split as well: but the odd half's empty.)
        let mut last = 1u32;
        let mut put = |out: &mut Vec<u8>, w: u32| {
            // A clock bit goes between two noughts.
            let v = w & EVEN;
            let clocks = !(v << 1 | v >> 1 | last << 31) & 0xAAAA_AAAA;
            let v = v | clocks;
            last = v & 1;
            out.extend(v.to_be_bytes());
        };
        head.iter().for_each(|w| put(&mut out, *w));
        put(&mut out, 0);
        put(&mut out, a);
        put(&mut out, 0);
        put(&mut out, b);
        body.iter().for_each(|w| put(&mut out, *w));
    }
    // (The gap at the end: but never two ones together.)
    let odd = out.last().is_some_and(|b| b & 1 != 0);
    out.push(if odd { 0x2A } else { 0xAA });
    out.resize(total, 0xAA);
    Raw { bits: total as u32 * 8, data: out }
}

/// A whole track of good sectors, or nothing.
pub fn decode(data: &[u8], bits: u32, track: u16, count: usize) -> Option<Vec<u8>> {
    let n = bits as usize;
    if n < 1000 || data.len() * 8 < n {
        return None;
    }
    let bit = |i: usize| data[i % n / 8] >> (7 - i % n % 8) & 1;
    let long = |at: usize| (0..32).fold(0u32, |v, i| v << 1 | bit(at + i) as u32);
    let pair = |at: usize, gap: usize| (long(at) & EVEN) << 1 | long(at + gap) & EVEN;
    let mut out = vec![0; count * SECTOR];
    let mut found = 0u32;
    let mut shift = 0u32;
    let mut i = 0;
    while i < n + 32 {
        shift = shift << 1 | bit(i) as u32;
        i += 1;
        if shift != 0x4489_4489 {
            continue;
        }
        let info = pair(i, 32);
        let s = (info >> 8 & 0xFF) as usize;
        if info >> 24 != 0xFF || info >> 16 & 0xFF != track as u32 || s >= count {
            continue;
        }
        let head = (0..10).fold(0, |v, k| v ^ long(i + k * 32)) & EVEN;
        let body = i + 14 * 32;
        let check = (0..256).fold(0, |v, k| v ^ long(body + k * 32)) & EVEN;
        if head != pair(i + 320, 32) || check != pair(i + 384, 32) {
            continue;
        }
        for k in 0..128 {
            let w = pair(body + k * 32, 128 * 32);
            out[s * SECTOR + k * 4..][..4].copy_from_slice(&w.to_be_bytes());
        }
        found |= 1 << s;
    }
    (found == (1u32 << count) - 1).then_some(out)
}

#[derive(Clone, Default)]
pub struct Drive {
    pub disc: Option<Arc<Disc>>,
    pub present: bool,
    /// High density, or 5¼ inch.
    pub high: bool,
    pub cylinder: u8,
    pub motor: bool,
    /// When it'll be up to speed.
    ready_at: u64,
    /// The disk's been changed since the head last moved.
    pub swapped: bool,
    /// Where the head is, in bits.
    position: u32,
    id: u32,
    /// The track under the head, and which that is.
    track: Option<Arc<Raw>>,
    side: bool,
    written: bool,
    /// For drive noises: every step, and whether there was anywhere to go.
    pub steps: u32,
    pub reads: u32,
}

impl Drive {
    fn number(&self) -> u16 {
        self.cylinder as u16 * 2 + self.side as u16
    }
    /// Puts back what's been written.
    pub fn flush(&mut self) {
        if std::mem::take(&mut self.written) {
            let n = self.number();
            if let (Some(d), Some(t)) = (&mut self.disc, &self.track) {
                Arc::make_mut(d).put(n, (**t).clone());
            }
        }
    }
    fn load(&mut self) {
        if self.track.is_none() {
            self.track = self.disc.as_ref().map(|d| Arc::new(d.track(self.number())));
        }
    }
    fn leave(&mut self) {
        self.flush();
        self.track = None;
    }
    pub fn insert(&mut self, d: Option<Arc<Disc>>) {
        self.leave();
        self.swapped = true;
        self.disc = d;
    }
}
impl Sync for Drive {
    fn sync(&mut self, s: &mut State) {
        self.present.sync(s);
        self.high.sync(s);
        self.cylinder.sync(s);
        self.motor.sync(s);
        self.ready_at.sync(s);
        self.swapped.sync(s);
        self.position.sync(s);
        self.id.sync(s);
        self.side.sync(s);
        self.written.sync(s);
        self.steps.sync(s);
        self.reads.sync(s);
        if self.written {
            // What's been written isn't on the disc yet.
            let mut t = self.track.as_ref().map(|t| (**t).clone()).unwrap_or(Raw { data: vec![], bits: 0 });
            s.vec(&mut t.data, 1 << 20);
            t.bits.sync(s);
            if s.loading() {
                self.track = Some(Arc::new(t));
            }
        } else if s.loading() {
            self.track = None;
        }
    }
}

#[derive(Clone, Default)]
pub struct Floppies {
    pub drives: [Drive; 4],
    /// Port B as it last was: which are selected, and the rest.
    control: u8,
    pub fast: bool,
}
crate::sync_fields!(Floppies { drives, control });

impl Floppies {
    pub fn reset(&mut self) {
        self.control = 0xFF;
        for d in self.drives.iter_mut() {
            d.leave();
            d.motor = false;
        }
    }
    #[inline]
    pub fn any_turning(&self) -> bool {
        self.drives.iter().any(|d| d.motor)
    }
    fn selected(&self) -> Option<usize> {
        (0..4).find(|i| self.control >> (3 + i) & 1 == 0 && self.drives[*i].present)
    }
    /// The next eight bits from the selected drive, and whether the disc's come round.
    pub(crate) fn read_byte(&mut self) -> (Option<u8>, bool) {
        let which = self.selected();
        let mut out = (None, false);
        for (i, d) in self.drives.iter_mut().enumerate() {
            if !d.motor || d.disc.is_none() {
                continue;
            }
            let chosen = which == Some(i);
            if chosen {
                d.load();
            }
            let length = d.track.as_ref().map_or(TRACK as u32 * 8, |t| t.bits.max(8));
            let p = d.position;
            if chosen {
                let t = d.track.as_ref().unwrap();
                let v = if p & 7 == 0 && p + 8 <= length {
                    t.data[p as usize / 8]
                } else {
                    (0..8).fold(0, |v, k| {
                        let q = (p + k) % length;
                        v << 1 | t.data[q as usize / 8] >> (7 - q % 8) & 1
                    })
                };
                out.0 = Some(v);
                d.reads = d.reads.wrapping_add(1);
            }
            d.position = p + 8;
            if d.position >= length {
                d.position -= length;
                out.1 |= chosen;
            }
        }
        out
    }
    /// Lets the disc go round without looking at it.
    pub(crate) fn turn(&mut self, bytes: u32) {
        if let Some(i) = self.selected() {
            let d = &mut self.drives[i];
            let length = d.track.as_ref().map_or(TRACK as u32 * 8, |t| t.bits.max(8));
            d.position = (d.position + bytes * 8) % length;
        }
    }
    pub(crate) fn write_byte(&mut self, v: u8) {
        let Some(i) = self.selected() else { return };
        let d = &mut self.drives[i];
        if !d.motor || d.disc.as_ref().is_none_or(|x| x.protected) {
            return self.turn(1);
        }
        d.load();
        let t = Arc::make_mut(d.track.as_mut().unwrap());
        // (Written tracks are all the one length, near enough.)
        if t.bits & 7 != 0 {
            t.bits &= !7;
        }
        let at = (d.position / 8) as usize % (t.bits as usize / 8);
        t.data[at] = v;
        d.position = ((at as u32 + 1) * 8) % t.bits;
        d.written = true;
    }
}

impl Board {
    pub(crate) fn fast_floppies(&self) -> bool {
        self.floppies.fast
    }

    /// Port B of CIA B: everything the drives are told.
    pub(crate) fn drives_control(&mut self, v: u8) {
        let f = &mut self.floppies;
        let was = std::mem::replace(&mut f.control, v);
        let now = self.now;
        for i in 0..4 {
            let d = &mut f.drives[i];
            let bit = 8 << i;
            if !d.present || v & bit != 0 {
                continue;
            }
            // The motor's wire is looked at as the drive's selected.
            if was & bit != 0 {
                let on = v & 0x80 == 0;
                if on && !d.motor {
                    d.motor = true;
                    // (Half a second, for a real one.)
                    d.ready_at = now + if f.fast { 0 } else { 1_100_000 };
                } else if !on && d.motor {
                    d.motor = false;
                    d.leave();
                    // Its identity comes out a bit at a time, from here.
                    d.id = 0;
                } else if !on {
                    d.id += 1;
                }
            }
            let side = v & 4 == 0;
            if side != d.side {
                d.leave();
                d.side = side;
            }
            if was & 1 == 0 && v & 1 != 0 && was & bit == 0 {
                d.steps = d.steps.wrapping_add(1);
                d.leave();
                if v & 2 != 0 {
                    d.cylinder = d.cylinder.saturating_sub(1);
                } else if d.cylinder < 83 {
                    d.cylinder += 1;
                }
                if d.disc.is_some() {
                    d.swapped = false;
                }
            }
        }
    }

    /// The drives' part of CIA A's port A: all of it means something when it's low.
    pub(crate) fn drives_status(&self) -> u8 {
        let f = &self.floppies;
        let mut v = 0x3F;
        for i in 0..4 {
            let d = &f.drives[i];
            if f.control >> (3 + i) & 1 != 0 || !d.present {
                continue;
            }
            if d.swapped || d.disc.is_none() {
                v &= !4;
            }
            if d.disc.as_ref().is_some_and(|x| x.protected) {
                v &= !8;
            }
            if d.cylinder == 0 {
                v &= !0x10;
            }
            let ready = if d.motor {
                self.now >= d.ready_at && d.disc.is_some()
            } else {
                // An external drive says what it is: this one's a 3½ inch.
                (i > 0 || d.high) && !(d.high && d.disc.as_ref().is_some_and(|x| x.high_density()) && d.id & 1 == 0)
            };
            if ready {
                v &= !0x20;
            }
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        for count in [11, 22] {
            let data: Vec<u8> = (0..count * SECTOR).map(|i| (i * 7 + i / 251) as u8).collect();
            let r = encode(&data, 77, count);
            assert_eq!(decode(&r.data, r.bits, 77, count), Some(data));
            assert_eq!(decode(&r.data, r.bits, 76, count), None);
            // No more than three noughts together, and never two ones.
            let bits: Vec<u8> = r.data.iter().flat_map(|b| (0..8).rev().map(move |i| b >> i & 1)).collect();
            assert!(bits.windows(2).all(|w| w != [1, 1]));
            assert!(bits.windows(5).all(|w| w != [0; 5]));
        }
    }
}
