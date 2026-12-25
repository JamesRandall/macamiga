//! The blitter: areas, fills and lines, a word at a time in the clocks it
//! really takes them.

use crate::agnus::{DMA_BLT, DMA_PRI, Owner};
use crate::board::Board;
use crate::sync_fields;

#[derive(Default, Clone)]
pub struct Blitter {
    pub con0: u16,
    pub con1: u16,
    /// Pointers and modulos: A, B, C, D.
    pub pt: [u32; 4],
    pub modulo: [i16; 4],
    pub first_mask: u16,
    pub last_mask: u16,
    /// What's in the data registers: A, B, C.
    pub dat: [u16; 3],
    pub width: u16,
    pub height: u16,

    /// As DMACONR says, and working (which starts a little later).
    pub busy: bool,
    pub running: bool,
    pub zero: bool,
    pub(crate) delay: u8,
    pub(crate) x: u16,
    pub(crate) y: u16,
    /// Where in the cycle for a word it is.
    pub(crate) step: u8,
    pub(crate) a_old: u16,
    pub(crate) b_old: u16,
    pub(crate) a_shifted: u16,
    pub(crate) b_hold: u16,
    pub(crate) d: u16,
    /// There's a result waiting to be written, and where.
    pub(crate) d_full: bool,
    pub(crate) fill_carry: bool,
    /// All that's left is writing the last word.
    pub(crate) ending: bool,

    /// For lines.
    pub(crate) sign: bool,
    pub(crate) ash: u8,
    pub(crate) bsh: u8,
    pub(crate) one_dot: bool,
    /// For debuggers: how many there've been, and words done.
    pub blits: u64,
    pub words: u64,
    /// Turns the processor's been kept waiting.
    pub(crate) kept: u8,
}

sync_fields!(Blitter {
    con0, con1, pt, modulo, first_mask, last_mask, dat, width, height, busy, running, zero, delay, x, y, step, a_old, b_old, a_shifted, b_hold, d, d_full, fill_carry, ending, sign, ash, bsh, one_dot, blits, words, kept,
});

const N: u8 = 0;
const A: u8 = 1;
const B: u8 = 2;
const C: u8 = 3;
const D: u8 = 4;

/// What happens in the clocks for one word, by which channels are on (A is 8, and D is 1).
const COPY: [&[u8]; 16] = [
    &[N, N], &[N, D], &[N, C], &[N, C, D], &[N, B, N], &[N, B, D], &[N, B, C], &[N, B, C, D],
    &[A, N], &[A, D], &[A, C], &[A, C, D], &[A, B, N], &[A, B, D], &[A, B, C], &[A, B, C, D],
];
const FILL: [&[u8]; 16] = [
    &[N, N], &[N, D, N], &[N, C], &[N, C, D], &[N, B, N], &[N, B, D, N], &[N, B, C], &[N, B, C, D],
    &[A, N], &[A, D, N], &[A, C], &[A, C, D], &[A, B, N], &[A, B, D, N], &[A, B, C], &[A, B, C, D],
];
const LINE: [u8; 4] = [N, C, N, D];
const LINE_B: [u8; 5] = [N, B, C, N, D];

impl Blitter {
    /// The logic function: a bit of the minterm for every combination.
    fn combine(&self, a: u16, b: u16, c: u16) -> u16 {
        let m = self.con0;
        let mut r = 0;
        if m & 0x80 != 0 { r |= a & b & c }
        if m & 0x40 != 0 { r |= a & b & !c }
        if m & 0x20 != 0 { r |= a & !b & c }
        if m & 0x10 != 0 { r |= a & !b & !c }
        if m & 0x08 != 0 { r |= !a & b & c }
        if m & 0x04 != 0 { r |= !a & b & !c }
        if m & 0x02 != 0 { r |= !a & !b & c }
        if m & 0x01 != 0 { r |= !a & !b & !c }
        r
    }
    fn fill(&mut self, v: u16) -> u16 {
        let exclusive = self.con1 & 0x10 != 0;
        let mut r = v;
        for i in 0..16 {
            let bit = v >> i & 1 != 0;
            if self.fill_carry {
                if exclusive { r ^= 1 << i } else { r |= 1 << i }
            }
            self.fill_carry ^= bit;
        }
        r
    }
    fn line_mode(&self) -> bool {
        self.con1 & 1 != 0
    }
    fn descending(&self) -> bool {
        self.con1 & 2 != 0 && !self.line_mode()
    }
    pub fn set_b(&mut self, v: u16) {
        // (Its shifter works as it's loaded.)
        self.load_b(v);
    }
    fn load_b(&mut self, v: u16) {
        let sh = self.con1 >> 12;
        self.b_hold = if self.descending() { ((((v as u32) << 16 | self.b_old as u32) >> (16 - sh as u32)) & 0xFFFF) as u16 } else { ((self.b_old as u32) << 16 | v as u32).wrapping_shr(sh as u32) as u16 };
        self.b_old = v;
        self.dat[1] = v;
    }
}

impl Board {
    pub fn blitter_start(&mut self, width: u16, height: u16) {
        let b = &mut self.blitter;
        b.width = width;
        b.height = height;
        b.busy = true;
        b.running = true;
        b.zero = true;
        b.delay = 3;
        (b.x, b.y, b.step) = (0, 0, 0);
        b.a_old = 0;
        b.b_old = 0;
        b.d_full = false;
        b.ending = false;
        b.fill_carry = b.con1 & 4 != 0;
        b.sign = b.con1 & 0x40 != 0;
        b.ash = (b.con0 >> 12) as u8;
        b.bsh = (b.con1 >> 12) as u8;
        b.one_dot = false;
        b.blits += 1;
        b.kept = 0;
    }

    /// Whether it took this colour clock.
    #[inline]
    pub fn blitter_tick(&mut self, owner: Owner) -> bool {
        if !self.agnus.on(DMA_BLT) || owner != Owner::None {
            return false;
        }
        // Every so often the processor gets a turn, unless it's being nasty.
        if self.cpu_waiting >= 3 && self.agnus.dmacon & DMA_PRI == 0 {
            return false;
        }
        let b = &mut self.blitter;
        if b.delay > 0 {
            b.delay -= 1;
            return false;
        }
        if b.line_mode() {
            return self.blitter_line();
        }
        if b.ending {
            // The last word's still to be written.
            let wrote = b.d_full;
            if wrote {
                self.blitter_write();
            }
            self.blitter_done();
            return wrote;
        }
        let channels = (b.con0 >> 8 & 15) as usize;
        let steps = if b.con1 & 0x18 != 0 { FILL[channels] } else { COPY[channels] };
        let what = steps[b.step as usize];
        let down = b.descending();
        let two = if down { -2i32 } else { 2 };
        let mut used = false;
        match what {
            A | B | C => {
                let i = what as usize - 1;
                let at = b.pt[i];
                let v = self.chip16(at);
                self.data_bus = v;
                let b = &mut self.blitter;
                b.pt[i] = at.wrapping_add(two as u32);
                if b.x + 1 == b.width {
                    let m = b.modulo[i] as i32;
                    b.pt[i] = b.pt[i].wrapping_add(if down { -m } else { m } as u32);
                }
                if i == 1 { b.load_b(v) } else { b.dat[i] = v }
                used = true;
            }
            D if self.blitter.d_full => {
                self.blitter_write();
                used = true;
            }
            _ => {}
        }
        let b = &mut self.blitter;
        b.step += 1;
        if b.step as usize == steps.len() {
            b.step = 0;
            self.blitter_word();
        }
        used
    }

    /// A word's worth has been read: works out the result.
    fn blitter_word(&mut self) {
        let b = &mut self.blitter;
        let mut a = b.dat[0];
        if b.x == 0 {
            a &= b.first_mask;
        }
        if b.x + 1 == b.width {
            a &= b.last_mask;
        }
        let sh = (b.con0 >> 12) as u32;
        b.a_shifted = if b.descending() { (((a as u32) << 16 | b.a_old as u32) >> (16 - sh) & 0xFFFF) as u16 } else { (((b.a_old as u32) << 16 | a as u32) >> sh) as u16 };
        b.a_old = a;
        let mut d = b.combine(b.a_shifted, b.b_hold, b.dat[2]);
        if b.con1 & 0x18 != 0 {
            d = b.fill(d);
        }
        if d != 0 {
            b.zero = false;
        }
        b.d = d;
        b.d_full = b.con0 & 0x100 != 0;
        b.words += 1;
        b.x += 1;
        if b.x == b.width {
            b.x = 0;
            b.y += 1;
            b.fill_carry = b.con1 & 4 != 0;
            if b.y == b.height {
                b.ending = true;
            }
        }
    }

    fn blitter_write(&mut self) {
        let b = &mut self.blitter;
        let at = b.pt[3];
        let down = b.descending();
        b.pt[3] = at.wrapping_add(if down { -2i32 } else { 2 } as u32);
        // It's the word before the one being read: the end of a row, if that's the first.
        if b.x == 0 && !b.ending && b.y > 0 || b.ending {
            let m = b.modulo[3] as i32;
            b.pt[3] = b.pt[3].wrapping_add(if down { -m } else { m } as u32);
        }
        b.d_full = false;
        let d = b.d;
        self.data_bus = d;
        self.dma_write(at, d);
    }

    fn blitter_done(&mut self) {
        let b = &mut self.blitter;
        b.busy = false;
        b.running = false;
        b.ending = false;
        self.request(6);
    }

    fn blitter_line(&mut self) -> bool {
        let b = &mut self.blitter;
        let steps: &[u8] = if b.con0 & 0x400 != 0 { &LINE_B } else { &LINE };
        let what = steps[b.step as usize];
        let mut used = false;
        match what {
            B => {
                let at = b.pt[1];
                let v = self.chip16(at);
                self.blitter.pt[1] = at.wrapping_add(self.blitter.modulo[1] as u32);
                self.blitter.dat[1] = v;
                used = true;
            }
            C => {
                if b.con0 & 0x200 != 0 {
                    let at = b.pt[2];
                    self.blitter.dat[2] = self.chip16(at);
                    used = true;
                }
            }
            D => {
                self.line_dot();
                used = self.blitter.con0 & 0x200 != 0;
            }
            _ => {}
        }
        let b = &mut self.blitter;
        b.step += 1;
        if b.step as usize == steps.len() {
            b.step = 0;
            b.y += 1;
            b.words += 1;
            if b.y == b.height {
                self.blitter_done();
            }
        }
        used
    }

    fn line_dot(&mut self) {
        let b = &mut self.blitter;
        let a = ((b.dat[0] & b.first_mask) as u32 >> b.ash) as u16;
        let texture = b.dat[1].rotate_right(b.bsh as u32);
        let pattern = if texture & 1 != 0 { 0xFFFF } else { 0 };
        let single = b.con1 & 2 != 0;
        let draw = if single && b.one_dot { 0 } else { a };
        let d = b.combine(draw, pattern, b.dat[2]);
        b.one_dot = true;
        // (Dots that are left out count too.)
        if d != 0 || b.combine(a, pattern, b.dat[2]) != 0 {
            b.zero = false;
        }
        let at = if b.y == 0 { b.pt[3] } else { b.pt[2] };
        // The next dot.
        let c1 = b.con1;
        let (sud, sul, aul) = (c1 & 0x10 != 0, c1 & 8 != 0, c1 & 4 != 0);
        let up_down = |b: &mut Blitter, up: bool| {
            let m = b.modulo[2] as u32;
            b.pt[2] = if up { b.pt[2].wrapping_sub(m) } else { b.pt[2].wrapping_add(m) };
            b.one_dot = false;
        };
        let across = |b: &mut Blitter, left: bool| {
            if left {
                if b.ash == 0 {
                    b.ash = 15;
                    b.pt[2] = b.pt[2].wrapping_sub(2);
                } else {
                    b.ash -= 1;
                }
            } else if b.ash == 15 {
                b.ash = 0;
                b.pt[2] = b.pt[2].wrapping_add(2);
            } else {
                b.ash += 1;
            }
        };
        if !b.sign {
            // Both ways.
            if sud { up_down(b, sul) } else { across(b, sul) }
        }
        if sud { across(b, aul) } else { up_down(b, aul) }
        let add = if b.sign { b.modulo[1] } else { b.modulo[0] };
        if b.con0 & 0x800 != 0 {
            b.pt[0] = b.pt[0] & 0xFFFF_0000 | (b.pt[0] as u16).wrapping_add(add as u16) as u32;
        }
        b.sign = b.pt[0] & 0x8000 != 0;
        b.bsh = b.bsh.wrapping_sub(1) & 15;
        if b.con0 & 0x200 != 0 {
            self.data_bus = d;
            self.dma_write(at, d);
        }
        let b = &mut self.blitter;
        b.pt[3] = b.pt[2];
        b.con0 = b.con0 & 0xFFF | (b.ash as u16) << 12;
        b.con1 = b.con1 & 0xFFF & !0x40 | (b.bsh as u16) << 12 | (b.sign as u16) << 6;
    }
}
