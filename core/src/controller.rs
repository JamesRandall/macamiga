//! The hard disc controller that goes in a slot, for machines without a
//! port for one. Its ROM (controller.s) has a device that passes every
//! request here, and boots from any partition that can be.

use crate::board::Board;
use crate::fs;
use crate::hd::HardDisc;
use crate::hunk;
use std::sync::{Arc, OnceLock};

#[derive(Default)]
pub struct Controller {
    pub discs: Vec<HardDisc>,
    /// The address being written, a word at a time.
    pub(crate) high: u32,
    pub(crate) reply: bool,
    /// Where the pieces of a file system are to go.
    pub(crate) pieces: Vec<u32>,
    pub activity: u32,
}
impl crate::state::Sync for Controller {
    fn sync(&mut self, s: &mut crate::state::State) {
        self.high.sync(s);
        self.reply.sync(s);
        s.list(&mut self.pieces, 1000);
        self.activity.sync(s);
    }
}

/// The ROM, assembled.
pub fn rom() -> Arc<Vec<u8>> {
    static ROM: OnceLock<Arc<Vec<u8>>> = OnceLock::new();
    ROM.get_or_init(|| {
        let p = crate::asm::assemble(include_str!("controller.s"), Some(0), &crate::expr::Nothing).expect("the controller's ROM");
        Arc::new(p.sections[0].data.clone())
    }).clone()
}

/// Everything about a partition that AmigaDOS wants to know.
struct Partition {
    unit: u32,
    name: Vec<u8>,
    environment: Vec<u32>,
    boot: bool,
    kind: u32,
    /// The first FSHD on its disc.
    systems: u32,
}
fn long(b: &[u8], i: usize) -> u32 {
    u32::from_be_bytes(b[i * 4..i * 4 + 4].try_into().unwrap())
}
fn partitions(discs: &[HardDisc]) -> Vec<Partition> {
    let mut out = vec![];
    for (unit, d) in discs.iter().enumerate() {
        let mut b = [0; 512];
        let Some(at) = (0..16).find(|i| {
            d.read(*i, &mut b);
            b.starts_with(b"RDSK")
        }) else { continue };
        d.read(at, &mut b);
        let (mut next, systems) = (long(&b, 7), long(&b, 8));
        let from = out.len();
        while next != u32::MAX && (next as u64) < d.blocks() && out.len() - from < 32 {
            d.read(next as u64, &mut b);
            if !b.starts_with(b"PART") {
                break;
            }
            let flags = long(&b, 5);
            let n = (b[36] as usize).min(30);
            let size = long(&b, 32).clamp(11, 19) as usize;
            let environment: Vec<u32> = (0..=size).map(|i| long(&b, 32 + i)).collect();
            if flags & 2 == 0 {
                out.push(Partition { unit: unit as u32, name: b[37..37 + n].to_vec(), kind: environment.get(16).copied().unwrap_or(fs::OFS), environment, boot: flags & 1 != 0, systems });
            }
            next = long(&b, 4);
        }
    }
    // Two of the same name won't do.
    for i in 0..out.len() {
        while out[..i].iter().any(|p| p.name.eq_ignore_ascii_case(&out[i].name)) {
            let n = &mut out[i].name;
            match n.last_mut() {
                Some(c) if c.is_ascii_digit() && *c < b'9' => *c += 1,
                _ => n.push(b'0'),
            }
        }
    }
    out
}
/// A file system from a disc's own blocks: the header's, and the program.
fn system(d: &HardDisc, first: u32, kind: u32) -> Option<([u32; 20], crate::asm::Program)> {
    let mut b = [0; 512];
    let mut next = first;
    for _ in 0..32 {
        if next as u64 >= d.blocks() {
            return None;
        }
        d.read(next as u64, &mut b);
        if !b.starts_with(b"FSHD") {
            return None;
        }
        if long(&b, 8) == kind {
            let header = std::array::from_fn(|i| long(&b, i));
            let mut code = vec![];
            let mut at = header[18];
            while (at as u64) < d.blocks() && code.len() < 1 << 20 {
                d.read(at as u64, &mut b);
                if !b.starts_with(b"LSEG") {
                    break;
                }
                let n = (long(&b, 1) as usize).clamp(5, 128);
                code.extend(&b[20..n * 4]);
                at = long(&b, 4);
            }
            return hunk::read(&code).ok().map(|p| (header, p));
        }
        next = long(&b, 4);
    }
    None
}

impl Board {
    fn poke32(&mut self, a: u32, v: u32) {
        for (i, b) in v.to_be_bytes().iter().enumerate() {
            self.poke8(a.wrapping_add(i as u32), *b);
        }
    }
    pub(crate) fn controller_write(&mut self, o: u32, size: u32, v: u32) {
        let Some(c) = &mut self.controller else { return };
        let (o, v) = match (o, size) {
            (0x100 | 0x104, 4) => (o, v),
            (0x100 | 0x104, 2) => {
                c.high = v;
                return;
            }
            (0x102 | 0x106, 2) => (o - 2, c.high << 16 | v & 0xFFFF),
            _ => return,
        };
        // (It's out while it's being used, along with the memory.)
        let mut c = self.controller.take().unwrap();
        if o == 0x100 { self.request_io(&mut c, v) } else { self.set_up(&mut c, v) }
        if let Some(card) = self.cards.iter_mut().find(|c| c.is_controller()) {
            card.reply = c.reply;
        }
        self.controller = Some(c);
    }

    fn set_up(&mut self, c: &mut Controller, a: u32) {
        let get = |b: &Board, i: u32| b.peek32(a + i);
        let list = partitions(&c.discs);
        let n = get(self, 4) as usize;
        let Some(p) = list.get(n) else {
            return self.poke32(a, 0);
        };
        let disc = &c.discs[p.unit as usize];
        match get(self, 0) {
            0 => {
                // Does the ROM have a file system for it?
                let version = get(self, 8);
                let known = p.kind >> 8 == fs::OFS >> 8 && match version {
                    0..=35 => p.kind & 0xFF == 0,
                    36..=38 => p.kind & 0xFF < 4,
                    _ => p.kind & 0xFF < 8,
                };
                let own = if known { None } else { system(disc, p.systems, p.kind) };
                self.poke32(a + 12, p.environment.get(15).copied().unwrap_or(0));
                self.poke32(a + 16, p.boot as u32);
                self.poke32(a + 20, own.map_or(0, |s| s.1.sections.len() as u32));
                self.poke32(a + 32, a + 160);
                self.poke32(a + 40, p.unit);
                self.poke32(a + 44, 0);
                let mut e = p.environment.clone();
                if e[0] < 16 {
                    e.resize(17, 0);
                }
                // (No more than there's room for, or that it says it has.)
                e.truncate(20);
                e[0] = e.len() as u32 - 1;
                for (i, v) in e.iter().enumerate() {
                    self.poke32(a + 48 + i as u32 * 4, *v);
                }
                for (i, b) in p.name.iter().chain(&[0]).enumerate() {
                    self.poke8(a + 160 + i as u32, *b);
                }
                c.pieces.clear();
                self.poke32(a, 1);
            }
            k @ 1..=3 => {
                let Some((header, program)) = system(disc, p.systems, p.kind) else { return };
                let piece = get(self, 24) as usize;
                match k {
                    1 => {
                        let n = program.sections.get(piece).map_or(0, |s| s.size.max(s.data.len() as u32));
                        self.poke32(a + 28, n + 8);
                    }
                    2 => c.pieces.push(get(self, 28)),
                    _ => {
                        let node = get(self, 28);
                        if c.pieces.len() != program.sections.len() {
                            return;
                        }
                        // Each is its length, a link to the next, and what's in it.
                        let bases: Vec<u32> = c.pieces.iter().map(|p| p + 8).collect();
                        for (i, (at, data)) in program.place(&bases).into_iter().enumerate() {
                            self.poke32(at - 8, program.sections[i].size + 8);
                            self.poke32(at - 4, bases.get(i + 1).map_or(0, |n| (n - 4) >> 2));
                            for (k, b) in data.iter().enumerate() {
                                self.poke8(at + k as u32, *b);
                            }
                        }
                        self.poke32(node + 20, if header[10] & 16 != 0 { header[15] } else { 4096 });
                        self.poke32(node + 24, if header[10] & 32 != 0 { header[16] } else { 10 });
                        self.poke32(node + 32, (bases[0] - 4) >> 2);
                        self.poke32(node + 36, if header[10] & 256 != 0 { header[19] } else { u32::MAX });
                    }
                }
            }
            _ => {}
        }
    }

    fn request_io(&mut self, c: &mut Controller, a: u32) {
        c.reply = true;
        let unit = self.peek32(self.peek32(a + 24)) as usize;
        let command = self.peek16(a + 28);
        let (high, length, data, offset) = (self.peek32(a + 32), self.peek32(a + 36), self.peek32(a + 40), self.peek32(a + 44));
        let mut error = 0u8;
        let mut actual = 0;
        let Some(d) = c.discs.get_mut(unit) else {
            self.poke8(a + 31, -1i8 as u8);
            return;
        };
        match command {
            // Reading, writing and formatting: with 32 bits of offset, or 64.
            2 | 3 | 11 | 24 | 25 | 27 | 0xC000 | 0xC001 | 0xC003 => {
                let wide = !matches!(command, 2 | 3 | 11);
                let at = offset as u64 | if wide { (high as u64) << 32 } else { 0 };
                let mut b = [0; 512];
                if at % 512 != 0 || length % 512 != 0 {
                    error = -4i8 as u8;
                } else if at + length as u64 > d.blocks() * 512 {
                    error = -5i8 as u8;
                } else {
                    c.activity = c.activity.wrapping_add(1);
                    let reading = matches!(command, 2 | 24 | 0xC000);
                    if !reading && d.read_only {
                        error = 28;
                    } else {
                        for i in 0..length / 512 {
                            let to = data.wrapping_add(i * 512);
                            if reading {
                                d.read(at / 512 + i as u64, &mut b);
                                b.iter().enumerate().for_each(|(k, v)| self.poke8(to.wrapping_add(k as u32), *v));
                            } else {
                                b.iter_mut().enumerate().for_each(|(k, v)| *v = self.peek8(to.wrapping_add(k as u32)));
                                d.write(at / 512 + i as u64, &b);
                            }
                        }
                        actual = length;
                    }
                }
            }
            // Resetting, updating, clearing, seeking, the motor, and whether it's changed: nothing to do.
            1 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 12 | 13 | 14 | 21 | 26 | 0xC002 => {}
            15 => actual = d.read_only as u32,
            18 => actual = 1,
            19 => actual = 1,
            // (Told when the disc changes, which it won't be: so it's kept.)
            20 => c.reply = false,
            22 => {
                let (cylinders, heads, sectors) = d.geometry();
                for (i, v) in [512, (cylinders * heads * sectors), cylinders, heads * sectors, heads, sectors, 1, 0].iter().enumerate() {
                    self.poke32(data + i as u32 * 4, *v);
                }
                actual = 32;
            }
            0x4000 if length >= 16 => {
                // What it can do.
                for (i, v) in [0u32, 16, 5 << 16, 0].iter().enumerate() {
                    self.poke32(data + i as u32 * 4, *v);
                }
                actual = 16;
            }
            _ => error = -3i8 as u8,
        }
        self.poke32(a + 32, actual);
        self.poke8(a + 31, error);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn assembles() {
        let r = super::rom();
        assert!(r.len() < 1500 && r[0] == 0x90 && u16::from_be_bytes([r[2], r[3]]) as usize == r.len());
    }
}
