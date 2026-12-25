//! Agnus (and Alice): the beam, and who gets the chip memory at every
//! colour clock. Refresh, disk, sound and sprites have their own places in
//! the line; bitplanes take what they need; then the copper, the blitter,
//! and last the processor.

use crate::board::Board;
use crate::sync_fields;

/// Who had a colour clock.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Owner {
    #[default]
    None,
    Refresh,
    Disk,
    Audio,
    Bitplane,
    Sprite,
    Copper,
    Blitter,
    Cpu,
}
pub const OWNERS: [&str; 9] = ["free", "refresh", "disk", "audio", "bitplanes", "sprites", "copper", "blitter", "cpu"];

/// Colour clocks in the longest line, and lines in the tallest frame.
pub const LINE: usize = 228;
pub const LINES: usize = 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, PartialOrd)]
pub enum Chipset {
    #[default]
    Ocs,
    /// The new Agnus with the old Denise: later A500s and A2000s.
    EcsAgnus,
    Ecs,
    Aga,
}

pub const DMA_AUD: u16 = 0xF;
pub const DMA_DSK: u16 = 0x10;
pub const DMA_SPR: u16 = 0x20;
pub const DMA_BLT: u16 = 0x40;
pub const DMA_COP: u16 = 0x80;
pub const DMA_BPL: u16 = 0x100;
pub const DMA_ALL: u16 = 0x200;
pub const DMA_PRI: u16 = 0x400;

#[derive(Default, Clone)]
pub struct Agnus {
    pub ntsc: bool,
    pub h: u16,
    pub v: u16,
    /// This frame's the long one, and this line (NTSC only).
    pub lof: bool,
    pub lol: bool,
    pub frame: u64,
    pub dmacon: u16,
    pub beamcon: u16,
    pub htotal: u16,
    pub vtotal: u16,
    pub hsstop: u16,
    pub hsstrt: u16,
    pub hbstrt: u16,
    pub hbstop: u16,
    pub vbstrt: u16,
    pub vbstop: u16,
    pub vsstrt: u16,
    pub vsstop: u16,
    pub ddfstrt: u16,
    pub ddfstop: u16,
    pub diwstrt: u16,
    pub diwstop: u16,
    pub diwhigh: u16,
    pub bplcon0: u16,
    pub fmode: u16,
    pub bplpt: [u32; 8],
    pub bplmod: [i16; 2],
    pub sprpt: [u32; 8],
    /// When each bitplane and sprite pointer was last written, and what it was: a write that meets the pointer being used is lost.
    pub written: [(u64, u32); 16],
    pub spr_start: [u16; 8],
    /// Where each sprite was last shown, across and down, how tall, and where its picture is.
    pub shown: [[u32; 4]; 8],
    pub spr_stop: [u16; 8],
    pub spr_on: u8,

    /// Between the display window's top and bottom.
    pub window: bool,
    /// Fetching bitplanes: started, the last unit, been told to stop, and how far through the unit.
    pub(crate) running: bool,
    pub(crate) last_unit: bool,
    pub(crate) stopping: bool,
    pub(crate) started: bool,
    pub(crate) allowed: bool,
    pub(crate) unit: u8,
    /// What's fetched at each clock of a unit: 0 for nothing, or a plane. With 0x80 on the plane's last.
    pub(crate) sequence: [u8; 32],
    pub(crate) unit_length: u8,

    pub cop1lc: u32,
    pub cop2lc: u32,
    pub coppc: u32,
    pub copcon: bool,
    pub ir1: u16,
    pub ir2: u16,
    pub cop: Cop,
    /// Where the instruction being carried out was.
    pub cop_at: u32,
    pub(crate) skip: bool,

    pub refresh: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Cop {
    #[default]
    Off,
    Fetch,
    Second,
    WaitStart,
    Waiting,
    Woken,
    SkipStart,
    Jump1,
    Jump2,
    Vblank,
}
const COPS: [Cop; 10] = [Cop::Off, Cop::Fetch, Cop::Second, Cop::WaitStart, Cop::Waiting, Cop::Woken, Cop::SkipStart, Cop::Jump1, Cop::Jump2, Cop::Vblank];
impl crate::state::Sync for Cop {
    fn sync(&mut self, s: &mut crate::state::State) {
        let mut v = *self as u8;
        v.sync(s);
        *self = COPS[v as usize % COPS.len()];
    }
}

sync_fields!(Agnus {
    ntsc, h, v, lof, lol, frame, dmacon, beamcon, htotal, vtotal, hsstop, hsstrt, hbstrt, hbstop, vbstrt, vbstop, vsstrt, vsstop, ddfstrt, ddfstop, diwstrt, diwstop, diwhigh, bplcon0, fmode,
    bplpt, bplmod, sprpt, written, shown, spr_start, spr_stop, spr_on, window, running, last_unit, stopping, started, allowed, unit, sequence, unit_length,
    cop1lc, cop2lc, coppc, copcon, ir1, ir2, cop, cop_at, skip, refresh,
});

/// Planes 1 to 8 in the order they're fetched, for superhires, hires and lores.
const ORDER: [[u8; 8]; 3] = [[2, 1, 2, 1, 2, 1, 2, 1], [4, 2, 3, 1, 4, 2, 3, 1], [8, 4, 6, 2, 7, 3, 5, 1]];

impl Agnus {
    pub fn on(&self, dma: u16) -> bool {
        self.dmacon & DMA_ALL != 0 && self.dmacon & dma != 0
    }
    pub fn var_beam(&self) -> bool {
        self.beamcon & 0x80 != 0
    }
    /// Colour clocks in this line.
    pub fn line_length(&self) -> u16 {
        if self.var_beam() {
            return (self.htotal & 0xFF).clamp(60, 227) + 1;
        }
        if self.ntsc && self.lol { 228 } else { 227 }
    }
    pub fn lines(&self) -> u16 {
        if self.var_beam() {
            return (self.vtotal & 0x7FF).clamp(100, LINES as u16 - 2) + self.lof as u16;
        }
        if self.ntsc { 262 + self.lof as u16 } else { 312 + self.lof as u16 }
    }
    /// The first line that isn't blank, and where sprites start.
    pub fn vblank_end(&self) -> u16 {
        if self.var_beam() && self.beamcon & 0x1000 != 0 {
            return self.vbstop & 0x7FF;
        }
        if self.ntsc { 20 } else { 25 }
    }

    /// 0 for lores, 1 for hires, 2 for superhires.
    pub fn resolution(&self) -> usize {
        if self.bplcon0 & 0x8000 != 0 {
            1
        } else if self.bplcon0 & 0x40 != 0 {
            2
        } else {
            0
        }
    }
    pub fn planes(&self) -> u8 {
        (self.bplcon0 >> 12 & 7) as u8 | (self.bplcon0 >> 1 & 8) as u8
    }
    /// Words fetched at a time.
    pub fn bpl_words(&self) -> u32 {
        [1, 2, 2, 4][(self.fmode & 3) as usize]
    }
    pub fn spr_words(&self) -> u32 {
        [1, 2, 2, 4][(self.fmode >> 2 & 3) as usize]
    }

    pub fn plan(&mut self, chipset: Chipset) {
        let res = self.resolution();
        let mut planes = self.planes();
        let wide = [0, 1, 1, 2][(self.fmode & 3) as usize];
        // How many planes there's room for: 8, 4 or 2, doubled as fetches widen.
        let room = (3 - res + wide).min(3);
        if chipset != Chipset::Aga && res == 0 && planes == 7 {
            planes = 4;
        }
        if planes > 1 << room {
            planes = 0;
        }
        let period = 8usize << wide >> res;
        self.unit_length = period.max(8) as u8;
        self.sequence = [0; 32];
        let order = &ORDER[room - 1];
        let mut seen = 0u16;
        for i in (0..self.unit_length as usize).rev() {
            let k = i % period;
            if k < 1 << room {
                let p = order[k];
                if p <= planes {
                    let last = seen >> p & 1 == 0;
                    seen |= 1 << p;
                    self.sequence[i] = p | (last as u8) << 7;
                }
            }
        }
        self.unit %= self.unit_length;
    }

    pub fn window_lines(&self, chipset: Chipset) -> (u16, u16) {
        let (mut a, mut b) = (self.diwstrt >> 8, self.diwstop >> 8);
        if self.diwhigh & 0x8000 != 0 && chipset >= Chipset::EcsAgnus {
            a |= (self.diwhigh & 7) << 8;
            b |= (self.diwhigh >> 8 & 7) << 8;
        } else {
            b |= (!b & 0x80) << 1;
        }
        (a, b)
    }

    /// Which plane's fetched now, if any.
    #[inline]
    fn bitplane(&mut self, chipset: Chipset) -> u8 {
        let h = self.h;
        if h == 0x18 {
            self.allowed = true;
        }
        let dma = self.dmacon & (DMA_ALL | DMA_BPL) == DMA_ALL | DMA_BPL;
        if h == self.ddfstrt && self.allowed && !self.running {
            self.started = chipset != Chipset::Ocs || dma && self.window;
        }
        if h == self.ddfstop || h == 0xD8 {
            if self.running {
                self.stopping = true;
            } else if h != self.ddfstrt {
                self.started = false;
            }
            if h == 0xD8 {
                self.allowed = false;
            }
        }
        if self.started && dma && self.window {
            self.started = false;
            self.running = true;
            self.last_unit = false;
            self.unit = 0;
        }
        if !self.running {
            return 0;
        }
        if self.unit == 0 {
            if self.last_unit {
                self.running = false;
                self.last_unit = false;
                return 0;
            }
            if self.stopping {
                self.stopping = false;
                self.last_unit = true;
            }
        }
        let p = self.sequence[self.unit as usize];
        self.unit += 1;
        if self.unit >= self.unit_length {
            self.unit = 0;
        }
        if dma && self.window { p } else { 0 }
    }

    /// The beam where the copper's comparator sees it: two clocks on.
    fn seen(&self) -> (u16, u16) {
        let h = self.h + 2;
        if h >= self.line_length() { (self.v + 1, h - self.line_length()) } else { (self.v, h) }
    }
    /// Whether a WAIT's or SKIP's been reached.
    fn reached(&self, blitting: bool) -> bool {
        if self.ir2 & 0x8000 == 0 && blitting {
            return false;
        }
        let (v, h) = self.seen();
        let beam = (v & 0xFF) << 8 | h & 0xFE;
        let mask = self.ir2 & 0x7FFE | 0x8000;
        beam & mask >= self.ir1 & 0xFFFE & mask
    }
}

/// Registers the copper can't write, or only when it's allowed to be dangerous.
fn copper_may(reg: u16, danger: bool, chipset: Chipset) -> bool {
    if reg >= 0x80 {
        return true;
    }
    danger && (reg >= 0x40 || chipset >= Chipset::EcsAgnus)
}

impl Board {
    /// One colour clock.
    #[inline]
    pub fn tick(&mut self) {
        let a = &mut self.agnus;
        let h = a.h;
        let mut owner = Owner::None;
        if h == 0 {
            self.line_start();
        }
        let a = &mut self.agnus;
        // Bitplanes first: they'd take a sprite's place.
        let p = a.bitplane(self.chipset);
        if p != 0 {
            owner = Owner::Bitplane;
            self.fetch_bitplane((p & 0x7F) as usize - 1, p & 0x80 != 0);
        } else if h & 1 != 0 && h < 0x35 {
            owner = self.fixed(h);
        } else if h == 0xE2 {
            owner = Owner::Refresh;
        }
        if h & 1 == 0 && self.agnus.cop != Cop::Off {
            self.copper(&mut owner);
        }
        if self.blitter.running && self.blitter_tick(owner) {
            owner = Owner::Blitter;
        }
        if self.cpu_writing && owner == Owner::None {
            self.cpu_writing = false;
            owner = Owner::Cpu;
            let (r, v) = self.cpu_write;
            self.data_bus = v;
            self.custom_write(r, v);
        }
        self.owner = owner;
        self.owners[self.agnus.v as usize * LINE + h as usize] = owner as u8;
        self.denise.pixels(h, self.agnus.v);
        self.paula_tick();
        self.now += 1;
        self.agnus.h += 1;
        if self.agnus.h >= self.agnus.line_length() {
            self.agnus.h = 0;
            self.line_end();
        }
    }

    fn line_start(&mut self) {
        let a = &mut self.agnus;
        let (top, bottom) = a.window_lines(self.chipset);
        if a.v == top {
            a.window = true;
        }
        if a.v == bottom || a.v == 0 {
            a.window = false;
        }
        a.running = false;
        a.last_unit = false;
        a.stopping = false;
        a.started = false;
        if a.v == 0 {
            // The copper starts again from the top.
            a.cop = Cop::Vblank;
            a.spr_on = 0;
        }
        let begin = a.v == a.vblank_end() && a.on(DMA_SPR);
        for n in 0..8 {
            if begin {
                a.spr_stop[n] = a.v;
            }
            if a.v == a.spr_start[n] {
                if a.spr_stop[n] > a.v {
                    a.shown[n] = [self.denise.sprite(n).0 as u32, a.v as u32, (a.spr_stop[n] - a.v) as u32, a.sprpt[n]];
                }
                a.spr_on |= 1 << n;
            }
            if a.v == a.spr_stop[n] {
                a.spr_on &= !(1 << n);
            }
        }
        if self.agnus.v == 0 {
            self.request(5);
        }
        self.denise.line_start(self.agnus.v, self.agnus.lof);
    }

    fn line_end(&mut self) {
        let a = &mut self.agnus;
        a.v += 1;
        if a.ntsc && a.beamcon & 0x800 == 0 {
            a.lol = !a.lol;
        } else {
            a.lol = false;
        }
        // (The last line depends on LOF as it is at the time.)
        if a.v >= a.lines() {
            a.v = 0;
            a.frame += 1;
            if a.bplcon0 & 4 != 0 {
                a.lof = !a.lof;
            }
            self.frame_end();
        }
        self.cia_line();
    }

    /// The odd clocks at the start of a line, which are spoken for.
    fn fixed(&mut self, h: u16) -> Owner {
        match h {
            1 | 3 | 5 => Owner::Refresh,
            7 | 9 | 0xB => {
                if self.agnus.on(DMA_DSK) && self.disk_slot() { Owner::Disk } else { Owner::None }
            }
            0xD | 0xF | 0x11 | 0x13 => {
                if self.audio_slot((h as usize - 0xD) / 2) { Owner::Audio } else { Owner::None }
            }
            _ => {
                let n = (h as usize - 0x15) / 4;
                if self.sprite_slot(n, (h - 0x15) & 2 != 0) { Owner::Sprite } else { Owner::None }
            }
        }
    }

    fn pointer(&self, n: usize, v: u32) -> u32 {
        let (when, was) = self.agnus.written[n];
        if when + 1 == self.now { was } else { v }
    }
    fn fetch_bitplane(&mut self, p: usize, last: bool) {
        let words = self.agnus.bpl_words();
        let at = self.pointer(p, self.agnus.bplpt[p]);
        let v = self.dma_read(at, words);
        let a = &mut self.agnus;
        let mut next = at.wrapping_add(words * 2);
        if last && a.last_unit {
            let which = if a.fmode & 0x4000 != 0 { ((a.diwstrt >> 8 ^ a.v) & 1) as usize } else { p & 1 };
            next = next.wrapping_add(a.bplmod[which] as u32);
        }
        a.bplpt[p] = next & self.chip_mask;
        self.denise.plane(p, v);
    }

    /// So many words from chip memory, the first at the top.
    #[inline]
    pub fn dma_read(&mut self, a: u32, words: u32) -> u64 {
        match words {
            1 => {
                let v = self.chip16(a);
                self.data_bus = v;
                (v as u64) << 48
            }
            2 => ((self.chip16(a & !3) as u64) << 16 | self.chip16(a & !3 | 2) as u64) << 32,
            _ => (0..4).fold(0, |v, i| v << 16 | self.chip16((a & !7) + i * 2) as u64),
        }
    }

    fn sprite_slot(&mut self, n: usize, second: bool) -> bool {
        let a = &mut self.agnus;
        let v = a.v;
        let dma = a.on(DMA_SPR);
        if v < a.vblank_end() {
            return false;
        }
        let bit = 1 << n;
        let control = v == a.spr_stop[n] && a.spr_on & bit == 0;
        if !dma || !control && a.spr_on & bit == 0 {
            return false;
        }
        let words = a.spr_words();
        if a.fmode & 0x8000 != 0 && !control && (v ^ a.spr_start[n]) & 1 != 0 {
            // Doubled: every other line's the same again.
            return false;
        }
        let at = self.pointer(n + 8, self.agnus.sprpt[n]);
        let d = self.dma_read(at, words);
        self.agnus.sprpt[n] = at.wrapping_add(words * 2) & self.chip_mask;
        match (control, second) {
            (true, false) => self.sprite_pos(n, (d >> 48) as u16),
            (true, true) => self.sprite_ctl(n, (d >> 48) as u16),
            (false, false) => self.denise.sprite_data(n, false, d),
            (false, true) => self.denise.sprite_data(n, true, d),
        }
        true
    }
    pub fn sprite_pos(&mut self, n: usize, v: u16) {
        let a = &mut self.agnus;
        a.spr_start[n] = a.spr_start[n] & 0xFF00 | v >> 8;
        self.denise.sprite_pos(n, v);
    }
    pub fn sprite_ctl(&mut self, n: usize, v: u16) {
        let ecs = self.chipset >= Chipset::EcsAgnus;
        let a = &mut self.agnus;
        a.spr_start[n] = a.spr_start[n] & 0xFF | (v & 4) << 6 | if ecs { (v & 0x40) << 3 } else { 0 };
        a.spr_stop[n] = v >> 8 | (v & 2) << 7 | if ecs { (v & 0x20) << 4 } else { 0 };
        self.denise.sprite_ctl(n, v);
    }

    // MARK: The copper

    pub fn copper_jump(&mut self, second: bool) {
        self.agnus.coppc = if second { self.agnus.cop2lc } else { self.agnus.cop1lc };
        self.agnus.cop = Cop::Jump1;
        self.agnus.skip = false;
    }

    /// One of the copper's turns: every other clock.
    #[inline]
    fn copper(&mut self, owner: &mut Owner) {
        let a = &mut self.agnus;
        if a.cop == Cop::Waiting {
            // Watching the beam needs no memory.
            if a.on(DMA_COP) && a.reached(self.blitter.busy) {
                a.cop = Cop::Woken;
            }
            return;
        }
        if !a.on(DMA_COP) || *owner != Owner::None || a.h == 0xE0 {
            return;
        }
        match a.cop {
            Cop::Vblank => {
                a.coppc = a.cop1lc;
                a.skip = false;
                a.cop = Cop::Jump2;
            }
            Cop::Jump1 => {
                *owner = Owner::Copper;
                a.cop = Cop::Jump2;
            }
            Cop::Jump2 => {
                *owner = Owner::Copper;
                a.cop = Cop::Fetch;
            }
            // Waking up takes a turn too: and it's time for the next instruction.
            Cop::Woken | Cop::Fetch => {
                *owner = Owner::Copper;
                a.cop_at = a.coppc;
                a.coppc = a.coppc.wrapping_add(2) & self.chip_mask;
                a.cop = Cop::Second;
                let at = a.cop_at;
                let v = self.chip16(at);
                self.data_bus = v;
                self.agnus.ir1 = v;
            }
            Cop::Second => {
                *owner = Owner::Copper;
                let at = a.coppc;
                a.coppc = a.coppc.wrapping_add(2) & self.chip_mask;
                let v = self.chip16(at);
                self.data_bus = v;
                let a = &mut self.agnus;
                a.ir2 = v;
                if a.ir1 & 1 != 0 {
                    a.skip = false;
                    a.cop = if v & 1 != 0 { Cop::SkipStart } else { Cop::WaitStart };
                    return;
                }
                a.cop = Cop::Fetch;
                let reg = a.ir1 & 0x1FE;
                if std::mem::take(&mut a.skip) {
                    return;
                }
                if !copper_may(reg, a.copcon, self.chipset) {
                    // It's stopped, until the next frame.
                    a.cop = Cop::Off;
                    return;
                }
                if self.watch_any {
                    self.watch_copper(at.wrapping_sub(2), reg, v);
                }
                self.custom_write(reg, v);
            }
            Cop::WaitStart => {
                a.cop = Cop::Waiting;
            }
            Cop::SkipStart => {
                a.skip = a.reached(self.blitter.busy);
                a.cop = Cop::Fetch;
            }
            Cop::Off | Cop::Waiting => {}
        }
    }
}
