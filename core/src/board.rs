//! Everything the processor's plugged into: memory, the custom chips and
//! what's around them. It goes a colour clock at a time (`tick`, in
//! agnus.rs), and the processor's accesses wait for their turn.

use crate::agnus::{Agnus, Chipset, LINE, LINES, Owner};
use crate::blitter::Blitter;
use crate::cia::Cia;
use crate::cpu;
use crate::denise::Denise;
use crate::expansion::{Card, Clock, Gayle};
use crate::floppy::Floppies;
use crate::ide::Ide;
use crate::keyboard::Keyboard;
use crate::paula::Paula;
use crate::state::{State, Sync};
use crate::sync_fields;
use std::sync::Arc;

/// Memory that knows which of its pages have been written to since last asked.
#[derive(Clone, Default)]
pub struct Ram {
    pub data: Vec<u8>,
    pub dirty: Vec<bool>,
}
pub const PAGE: usize = 4096;

impl Ram {
    pub fn new(size: usize) -> Ram {
        Ram { data: vec![0; size], dirty: vec![true; size.div_ceil(PAGE)] }
    }
    #[inline(always)]
    pub fn r8(&self, a: usize) -> u8 {
        self.data[a]
    }
    #[inline(always)]
    pub fn r16(&self, a: usize) -> u16 {
        u16::from_be_bytes(self.data[a..a + 2].try_into().unwrap())
    }
    #[inline(always)]
    pub fn r32(&self, a: usize) -> u32 {
        u32::from_be_bytes(self.data[a..a + 4].try_into().unwrap())
    }
    #[inline(always)]
    pub fn w8(&mut self, a: usize, v: u8) {
        self.data[a] = v;
        self.dirty[a / PAGE] = true;
    }
    #[inline(always)]
    pub fn w16(&mut self, a: usize, v: u16) {
        self.data[a..a + 2].copy_from_slice(&v.to_be_bytes());
        self.dirty[a / PAGE] = true;
    }
    #[inline(always)]
    pub fn w32(&mut self, a: usize, v: u32) {
        self.data[a..a + 4].copy_from_slice(&v.to_be_bytes());
        self.dirty[a / PAGE] = true;
        self.dirty[(a + 3) / PAGE] = true;
    }
    pub fn len(&self) -> usize {
        self.data.len()
    }
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

/// What's at each 64K of the first 16M.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Region {
    Nothing,
    Chip,
    Slow,
    Rom,
    Extended,
    Cia,
    Custom,
    Clock,
    Gayle,
    Ide,
    /// The A4000's own IDE port.
    Ide4000,
    /// Where cards say what they are.
    Config,
    /// A Zorro II card, by its number.
    Card(u8),
    Akiko,
    /// The big box machines' memory controller.
    Ramsey,
}

/// What's plugged into the two ports, and what's being done to it.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Port {
    /// 0 a mouse, 1 a joystick, 2 a CD32 pad, 3 nothing, 4 an analogue joystick.
    pub kind: u8,
    /// Up 1, down 2, left 4, right 8; fire (the left button) 16, the second (right) 32, the third (middle) 64;
    /// and for the CD32's: green 128, yellow 256, play 512, back 1024, forward 2048.
    pub bits: u16,
    /// The mouse's counters, or the stick's position.
    pub x: u8,
    pub y: u8,
    /// Where the pad's shift register has got to, and its clock.
    pub(crate) shift: u8,
    pub(crate) clock: bool,
}
sync_fields!(Port { kind, bits, x, y, shift, clock });

/// Someone wants to know about these addresses.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Watch {
    pub from: u32,
    pub length: u32,
    pub kinds: u8,
}
pub const WATCH_READ: u8 = 1;
pub const WATCH_WRITE: u8 = 2;
#[derive(Clone, Copy, Debug, Default)]
pub struct Access {
    pub address: u32,
    pub value: u32,
    pub size: u8,
    pub write: bool,
    /// The copper did it, from this address.
    pub copper: Option<u32>,
}

pub struct Board {
    pub now: u64,
    pub chipset: Chipset,
    pub agnus: Agnus,
    pub denise: Denise,
    pub blitter: Blitter,
    pub paula: Paula,
    pub cia: [Cia; 2],
    pub keyboard: Keyboard,
    pub floppies: Floppies,
    pub ports: [Port; 2],

    pub chip: Ram,
    pub chip_mask: u32,
    pub slow: Ram,
    /// On the motherboard of the big ones, below 08000000.
    pub board_ram: Ram,
    /// On the processor's card, from 08000000.
    pub cpu_ram: Ram,
    pub rom: Arc<Vec<u8>>,
    pub extended: Arc<Vec<u8>>,
    pub extended_at: u32,
    pub cards: Vec<Card>,
    pub clock: Option<Clock>,
    pub gayle: Option<Gayle>,
    pub ide: Option<Ide>,
    pub controller: Option<crate::controller::Controller>,
    /// It's an A4000's rather than on a Gayle.
    pub ide_4000: bool,
    pub akiko: Option<crate::akiko::Akiko>,
    pub ramsey: Option<u8>,
    map: [Region; 256],
    pub overlay: bool,
    pub wide_address: bool,
    pub led: bool,

    pub(crate) next_e: u64,
    pub owner: Owner,
    /// Who had each colour clock of the frame.
    pub owners: Vec<u8>,
    pub(crate) data_bus: u16,
    pub(crate) cpu_waiting: u8,
    /// A register the processor's writing, when it gets its turn.
    pub(crate) cpu_write: (u16, u16),
    pub(crate) cpu_writing: bool,
    pub disk_transfers: u64,
    /// What was last written to each of the chips' registers: for looking at the ones that can't be read.
    pub written: [u16; 256],

    // The processor's side.
    /// Colour clocks to one of its clocks, in 65536ths.
    pub ratio: u32,
    fraction: u32,
    /// It's a 68000 at its own speed, so it's kept exactly in step.
    exact: bool,
    /// Its clocks for a word or long of fast memory, and of ROM.
    fast_clocks: u32,
    rom_clocks: u32,
    pub(crate) reset_line: bool,
    bus_error: bool,
    /// Accesses to nothing at all give bus errors, as on machines with an MMU or a Gayle... or not.
    pub strict: bool,

    pub printer_on: bool,
    pub printed: Vec<u8>,
    pub printed_total: u64,

    pub watches: Vec<Watch>,
    pub watch_any: bool,
    pub hit: Option<Access>,
}

impl Board {
    pub fn new(chipset: Chipset) -> Board {
        Board {
            now: 0, chipset, agnus: Agnus::default(), denise: Denise::new(chipset), blitter: Blitter::default(), paula: Paula::default(), cia: Default::default(), keyboard: Keyboard::default(), floppies: Floppies::default(), ports: Default::default(),
            chip: Ram::new(512 << 10), chip_mask: 0x7FFFF, slow: Ram::default(), board_ram: Ram::default(), cpu_ram: Ram::default(), rom: Arc::new(vec![]), extended: Arc::new(vec![]), extended_at: 0xE0_0000, cards: vec![], clock: None, gayle: None, ide: None, controller: None,
            ide_4000: false, akiko: None, ramsey: None, map: [Region::Nothing; 256], overlay: true, wide_address: false, led: false, next_e: 0, owner: Owner::None, owners: vec![0; LINE * LINES], data_bus: 0xFFFF, cpu_waiting: 0, cpu_write: (0, 0), cpu_writing: false, disk_transfers: 0, written: [0; 256],
            ratio: 32768, fraction: 0, exact: true, fast_clocks: 4, rom_clocks: 4, reset_line: false, bus_error: false, strict: false, printer_on: true, printed: vec![], printed_total: 0, watches: vec![], watch_any: false, hit: None,
        }
    }

    /// How fast the processor goes, and what it's like at reading memory.
    pub fn set_speed(&mut self, model: cpu::Model, clock: f64, cck: f64) {
        self.ratio = (cck / clock * 65536.0) as u32;
        self.exact = model <= cpu::Model::M68010 && (clock / cck - 2.0).abs() < 0.01;
        if self.exact {
            self.ratio = 32768;
        }
        (self.fast_clocks, self.rom_clocks) = match model {
            cpu::Model::M68000 | cpu::Model::M68010 => (4, 4),
            cpu::Model::M68EC020 | cpu::Model::M68020 => (3, 6),
            cpu::Model::M68030 => (3, 8),
            cpu::Model::M68040 => (1, 8),
            cpu::Model::M68060 => (1, 10),
        };
    }

    /// Works out what's where.
    pub fn remap(&mut self) {
        let m = &mut self.map;
        *m = [Region::Nothing; 256];
        // Chip memory repeats through its two megabytes.
        m[..0x20].fill(Region::Chip);
        // The chips are at the end of what slow memory could fill, and echo through what it doesn't.
        m[0xC0..0xE0].fill(Region::Custom);
        for i in 0..self.slow.len() >> 16 {
            m[0xC0 + i] = Region::Slow;
        }
        m[0xA0..0xC0].fill(Region::Cia);
        if self.gayle.is_some() {
            m[0xA0..0xA8].fill(Region::Nothing);
            m[0xDA] = Region::Gayle;
            m[0xD8] = Region::Nothing;
            m[0xD9] = Region::Nothing;
            m[0xDD] = Region::Nothing;
            m[0xDE] = Region::Gayle;
            m[0xDB] = Region::Nothing;
        }
        if self.ide_4000 {
            m[0xDD] = Region::Ide4000;
        }
        if self.ramsey.is_some() {
            m[0xDE] = Region::Ramsey;
            m[0xDA] = Region::Nothing;
            m[0xDB] = Region::Nothing;
        }
        if self.akiko.is_some() {
            m[0xB8] = Region::Akiko;
        }
        m[0xDC] = if self.clock.is_some() { Region::Clock } else { Region::Nothing };
        if !self.rom.is_empty() {
            m[0xF8..].fill(Region::Rom);
            if self.rom.len() > 512 << 10 {
                // A megabyte of it: the rest's lower down.
                m[0xE0..0xE8].fill(Region::Rom);
            }
        }
        if !self.extended.is_empty() {
            let at = (self.extended_at >> 16) as usize;
            let n = self.extended.len().div_ceil(65536);
            m[at..(at + n).min(256)].fill(Region::Extended);
        }
        m[0xE8] = Region::Config;
        for (i, c) in self.cards.iter().enumerate() {
            if let Some(base) = c.base.filter(|_| !c.zorro3) {
                let at = (base >> 16) as usize;
                for k in 0..(c.size >> 16).max(1) as usize {
                    if at + k < 256 {
                        m[at + k] = Region::Card(i as u8);
                    }
                }
            }
        }
        if self.overlay && !self.rom.is_empty() {
            m[..8].fill(Region::Rom);
            if self.rom.len() <= 512 << 10 {
                m[8..0x10].fill(Region::Rom);
            }
        }
    }
    pub(crate) fn set_overlay(&mut self, on: bool) {
        if self.overlay != on {
            self.overlay = on;
            self.remap();
        }
    }

    /// The reset line, which a processor can pull on everything else with.
    pub fn reset_chips(&mut self) {
        let a = &mut self.agnus;
        *a = Agnus { ntsc: a.ntsc, h: a.h, v: a.v, lof: true, frame: a.frame, cop: a.cop, beamcon: if a.ntsc { 0 } else { 0x20 }, ..Default::default() };
        a.cop = crate::agnus::Cop::Off;
        a.plan(self.chipset);
        self.denise.reset();
        self.blitter = Blitter { blits: self.blitter.blits, words: self.blitter.words, ..Default::default() };
        self.paula.reset();
        self.cia.iter_mut().for_each(|c| c.reset());
        self.floppies.reset();
        if let Some(i) = &mut self.ide {
            i.reset();
        }
        if let Some(g) = &mut self.gayle {
            g.reset();
        }
        if let Some(k) = &mut self.akiko {
            k.reset();
        }
        for c in self.cards.iter_mut() {
            c.base = None;
            c.shut_up = false;
        }
        self.led = false;
        self.overlay = true;
        self.remap();
    }

    // MARK: Chip memory, for the chips

    #[inline(always)]
    pub fn chip16(&self, a: u32) -> u16 {
        self.chip.r16((a & self.chip_mask & !1) as usize)
    }
    #[inline(always)]
    pub(crate) fn dma_write(&mut self, a: u32, v: u16) {
        self.chip.w16((a & self.chip_mask & !1) as usize, v);
    }

    pub(crate) fn frame_end(&mut self) {
        self.cia[0].tod_tick();
        let lines = if self.agnus.var_beam() { self.agnus.lines() as usize } else if self.agnus.ntsc { 263 } else { 313 };
        self.denise.frame_end(lines, self.agnus.frame);
    }
    /// Interrupts from anything that isn't one of the chips.
    pub(crate) fn other_lines(&mut self) {
        let ide = self.ide.as_ref().is_some_and(|i| i.irq);
        if let Some(g) = &mut self.gayle {
            if ide {
                g.status |= 0x80;
            }
            if g.status & g.enable & 0x80 != 0 {
                self.request(3);
            }
        } else if ide {
            self.request(3);
        }
        if self.cards.iter().any(|c| c.interrupting()) || self.akiko.as_ref().is_some_and(|a| a.interrupting()) {
            self.request(3);
        }
    }
    pub(crate) fn cia_acknowledged(&mut self) {}

    // MARK: The ports

    pub(crate) fn fire_buttons(&self) -> u8 {
        let mut v = 0xC0;
        for i in 0..2 {
            if self.ports[i].bits & 16 != 0 && !self.pad_mode(i) {
                v &= !(0x40 << i);
            }
        }
        v
    }
    fn joydat(&self, i: usize) -> u16 {
        let p = &self.ports[i];
        match p.kind {
            0 => (p.y as u16) << 8 | p.x as u16,
            1 | 2 => {
                let (u, d, l, r) = (p.bits & 1, p.bits >> 1 & 1, p.bits >> 2 & 1, p.bits >> 3 & 1);
                (l << 1 | (u ^ l)) << 8 | r << 1 | (d ^ r)
            }
            _ => 0,
        }
    }
    /// A CD32 pad's been told to send its buttons one at a time: pin 5's held low.
    fn pad_mode(&self, i: usize) -> bool {
        let g = self.paula.potgo;
        let (out, dat) = if i == 0 { (9, 8) } else { (13, 12) };
        self.ports[i].kind == 2 && g >> out & 1 != 0 && g >> dat & 1 == 0
    }
    pub(crate) fn pad_clock(&mut self, pra: u8) {
        for i in 0..2 {
            let high = pra >> (6 + i) & 1 != 0;
            let mode = self.pad_mode(i);
            let p = &mut self.ports[i];
            if !mode {
                p.shift = 0;
            } else if high && !p.clock {
                p.shift = p.shift.saturating_add(1);
            }
            p.clock = high;
        }
    }
    fn potgor(&self) -> u16 {
        let g = self.paula.potgo;
        let mut v = 0;
        for i in 0..2 {
            let p = &self.ports[i];
            let base = 8 + 4 * i;
            // (Pin 5 is X's, and the middle button's; pin 9 is Y's, and the right.)
            for (k, button) in [(0, 64u16), (1, 32)] {
                let (dat, out) = (base + k * 2, base + k * 2 + 1);
                let mut level = true;
                if g >> out & 1 != 0 {
                    // Driving it high is only a pull-up: a button still shorts it to ground.
                    level = g >> dat & 1 != 0 && p.bits & button == 0;
                } else if k == 1 && self.pad_mode(i) {
                    // Blue, red, yellow, green, forward, back, play; then ones to say what it is.
                    let order = [32u16, 16, 256, 128, 2048, 1024, 512];
                    level = order.get(p.shift as usize).is_none_or(|b| p.bits & b == 0) && p.shift != 8;
                } else if p.bits & button != 0 {
                    level = false;
                }
                v |= (level as u16) << dat;
            }
        }
        v
    }

    // MARK: The custom chips' registers

    fn agnus_id(&self) -> u16 {
        let n = if self.agnus.ntsc { 0x10 } else { 0 };
        match self.chipset {
            Chipset::Ocs => n,
            Chipset::EcsAgnus | Chipset::Ecs => 0x20 | n,
            Chipset::Aga => 0x23 | n,
        }
    }
    pub fn custom_read(&mut self, r: u16) -> u16 {
        let v = self.custom_peek(r);
        match r {
            0x00E => self.denise.clxdat = 0,
            0x01A => {
                self.paula.byte_ready = false;
            }
            _ => {}
        }
        v
    }
    /// A register as it'd be read, changing nothing.
    pub fn custom_peek(&self, r: u16) -> u16 {
        let a = &self.agnus;
        // Where the beam seems to be from here.
        let (mut v, mut h) = (a.v, a.h + 4);
        if h >= a.line_length() {
            h -= a.line_length();
            v += 1;
            if v >= a.lines() {
                v = 0;
            }
        }
        match r {
            0x002 => self.agnus.dmacon & 0x7FF | (self.blitter.busy as u16) << 14 | (self.blitter.zero as u16) << 13,
            0x004 => (a.lof as u16) << 15 | self.agnus_id() << 8 | (a.lol as u16) << 7 | v >> 8,
            0x006 => v << 8 | h & 0xFF,
            0x00A => self.joydat(0),
            0x00C => self.joydat(1),
            0x00E => self.denise.clxdat | 0x8000,
            0x010 => self.paula.adkcon,
            0x012 => self.pot(self.stick(0)),
            0x014 => self.pot(self.stick(1)),
            0x016 => self.potgor(),
            0x018 => self.serdatr(),
            0x01A => self.dskbytr(),
            0x01C => self.paula.intena,
            0x01E => self.paula.intreq,
            0x07C => match self.chipset {
                Chipset::Ecs => 0xFFFC,
                Chipset::Aga => 0x00F8,
                _ => 0xFFFF,
            },
            0x180..=0x1BE if self.chipset == Chipset::Aga && self.denise.bplcon2 & 0x100 != 0 => self.denise.colour((r as usize - 0x180) / 2),
            _ => 0xFFFF,
        }
    }
    fn stick(&self, i: usize) -> [u8; 2] {
        let p = &self.ports[i];
        if p.kind == 4 { [p.x, p.y] } else { [255, 255] }
    }

    pub fn custom_write(&mut self, r: u16, v: u16) {
        self.written[r as usize / 2 & 255] = v;
        let ecs = self.chipset >= Chipset::EcsAgnus;
        let aga = self.chipset == Chipset::Aga;
        // Pointers' tops: 2M for the later ones.
        let high = |v: u16| ((v & if ecs { 0x1F } else { 7 }) as u32) << 16;
        let set_high = |p: &mut u32| *p = high(v) | *p & 0xFFFF;
        let set_low = |p: &mut u32| *p = *p & 0xFFFF_0000 | (v & 0xFFFE) as u32;
        let a = &mut self.agnus;
        let b = &mut self.blitter;
        match r {
            0x020 => set_high(&mut self.paula.dskpt),
            0x022 => set_low(&mut self.paula.dskpt),
            0x024 => self.dsklen_write(v),
            0x02A => {
                a.lof = v & 0x8000 != 0;
                a.v = a.v & 0xFF | (v & 7) << 8;
            }
            0x02C => {
                a.v = a.v & 0x700 | v >> 8;
                a.h = (v & 0xFF).min(a.line_length() - 1);
            }
            0x02E => a.copcon = v & 2 != 0,
            0x030 => self.serdat_write(v),
            0x032 => self.paula.serper = v,
            0x034 => {
                self.potgo_write(v);
                let out = self.cia[0].pra | !self.cia[0].ddra;
                self.pad_clock(out);
            }
            0x036 => {
                // JOYTEST sets both mice's counters, but for the bottom bits.
                for p in self.ports.iter_mut().filter(|p| p.kind == 0) {
                    p.x = p.x & 3 | v as u8 & 0xFC;
                    p.y = p.y & 3 | (v >> 8) as u8 & 0xFC;
                }
            }
            0x040 => b.con0 = v,
            0x042 => b.con1 = v,
            0x044 => b.first_mask = v,
            0x046 => b.last_mask = v,
            0x048 => set_high(&mut b.pt[2]),
            0x04A => set_low(&mut b.pt[2]),
            0x04C => set_high(&mut b.pt[1]),
            0x04E => set_low(&mut b.pt[1]),
            0x050 => set_high(&mut b.pt[0]),
            0x052 => b.pt[0] = b.pt[0] & 0xFFFF_0000 | (v & 0xFFFE) as u32,
            0x054 => set_high(&mut b.pt[3]),
            0x056 => set_low(&mut b.pt[3]),
            0x058 => {
                let (w, h) = (v & 63, v >> 6);
                self.blitter_start(if w == 0 { 64 } else { w }, if h == 0 { 1024 } else { h });
            }
            0x05A if ecs => b.con0 = b.con0 & 0xFF00 | v & 0xFF,
            0x05C if ecs => b.height = v & 0x7FFF,
            0x05E if ecs => {
                let (w, h) = (v & 0x7FF, b.height);
                self.blitter_start(if w == 0 { 2048 } else { w }, if h == 0 { 32768 } else { h });
            }
            0x060 => b.modulo[2] = (v & 0xFFFE) as i16,
            0x062 => b.modulo[1] = (v & 0xFFFE) as i16,
            0x064 => b.modulo[0] = (v & 0xFFFE) as i16,
            0x066 => b.modulo[3] = (v & 0xFFFE) as i16,
            0x070 => b.dat[2] = v,
            0x072 => b.set_b(v),
            0x074 => b.dat[0] = v,
            0x07E => self.paula.dsksync = v,
            0x080 => set_high(&mut a.cop1lc),
            0x082 => set_low(&mut a.cop1lc),
            0x084 => set_high(&mut a.cop2lc),
            0x086 => set_low(&mut a.cop2lc),
            0x088 => self.copper_jump(false),
            0x08A => self.copper_jump(true),
            0x08E => {
                a.diwstrt = v;
                a.diwhigh = 0;
                self.denise.diwstrt = v;
                self.denise.diwhigh = 0;
                self.denise.window();
            }
            0x090 => {
                a.diwstop = v;
                a.diwhigh = 0;
                self.denise.diwstop = v;
                self.denise.diwhigh = 0;
                self.denise.window();
            }
            0x092 => a.ddfstrt = v & if ecs { 0xFE } else { 0xFC },
            0x094 => a.ddfstop = v & if ecs { 0xFE } else { 0xFC },
            0x096 => {
                if v & 0x8000 != 0 { a.dmacon |= v & 0x7FF } else { a.dmacon &= !v }
                self.audio_dma();
            }
            0x098 => {
                self.denise.clxcon = v;
                self.denise.clxcon2 = 0;
            }
            0x09A => self.intena_write(v),
            0x09C => self.intreq_write(v),
            0x09E => {
                let p = &mut self.paula;
                if v & 0x8000 != 0 { p.adkcon |= v & 0x7FFF } else { p.adkcon &= !v }
            }
            0x0A0..=0x0DE => {
                let i = (r as usize - 0xA0) / 16;
                let c = &mut self.paula.channels[i];
                match r & 15 {
                    0 => set_high(&mut c.location),
                    2 => set_low(&mut c.location),
                    4 => c.length = v,
                    6 => c.period = v,
                    8 => c.volume = v & 0x7F,
                    0xA => self.audio_data(i, v),
                    _ => {}
                }
            }
            0x0E0..=0x0FE => {
                let n = (r as usize - 0xE0) / 4;
                let p = &mut a.bplpt[n];
                a.written[n] = (self.now, *p);
                if r & 2 == 0 { set_high(p) } else { set_low(p) }
            }
            0x100 => {
                a.bplcon0 = v;
                a.plan(self.chipset);
                self.denise.bplcon0 = v;
                self.denise.plan();
            }
            0x102 => self.denise.bplcon1 = v,
            0x104 => self.denise.bplcon2 = v,
            0x106 if self.chipset >= Chipset::Ecs => self.denise.bplcon3 = v,
            0x108 => a.bplmod[0] = (v & 0xFFFE) as i16,
            0x10A => a.bplmod[1] = (v & 0xFFFE) as i16,
            0x10C if aga => self.denise.bplcon4 = v,
            0x10E if aga => self.denise.clxcon2 = v,
            0x110..=0x11E => {
                let w = (v as u64) << 48;
                self.denise.plane((r as usize - 0x110) / 2, w | w >> 16 | w >> 32 | w >> 48);
            }
            0x120..=0x13E => {
                let n = (r as usize - 0x120) / 4;
                let p = &mut a.sprpt[n];
                a.written[n + 8] = (self.now, *p);
                if r & 2 == 0 { set_high(p) } else { set_low(p) }
            }
            0x140..=0x17E => {
                let i = (r as usize - 0x140) / 8;
                match r & 6 {
                    0 => self.sprite_pos(i, v),
                    2 => self.sprite_ctl(i, v),
                    k => {
                        let w = (v as u64) << 48;
                        self.denise.sprite_data(i, k == 6, w);
                    }
                }
            }
            0x180..=0x1BE => self.denise.palette((r as usize - 0x180) / 2, v),
            0x1C0 if ecs => a.htotal = v,
            0x1C2 if ecs => a.hsstop = v,
            0x1C4 if ecs => a.hbstrt = v,
            0x1C6 if ecs => a.hbstop = v,
            0x1C8 if ecs => a.vtotal = v,
            0x1CA if ecs => a.vsstop = v,
            0x1CC if ecs => a.vbstrt = v,
            0x1CE if ecs => a.vbstop = v,
            0x1DC if ecs => {
                a.beamcon = v;
                a.ntsc = v & 0x20 == 0;
            }
            0x1DE if ecs => a.hsstrt = v,
            0x1E0 if ecs => a.vsstrt = v,
            0x1E4 if ecs => {
                a.diwhigh = v | 0x8000;
                self.denise.diwhigh = v | 0x8000;
                self.denise.window();
            }
            0x1FC if aga => {
                a.fmode = v;
                a.plan(self.chipset);
                self.denise.fmode = v;
            }
            _ => {}
        }
    }

    // MARK: Looking without touching

    /// A byte of memory as it is, wherever it is. Registers read as they were last known.
    pub fn peek8(&self, a: u32) -> u8 {
        if a >> 24 != 0 && self.wide_address {
            return self.big(a).map_or(0, |(r, o)| r.r8(o));
        }
        let a = a & 0xFF_FFFF;
        match self.map[(a >> 16) as usize] {
            Region::Chip => self.chip.data[(a & self.chip_mask) as usize],
            Region::Slow => self.slow.data[a as usize - 0xC0_0000],
            Region::Rom => self.rom[self.rom_at(a)],
            Region::Extended => self.extended[(a - self.extended_at) as usize % self.extended.len()],
            Region::Card(i) => self.cards[i as usize].peek(a),
            Region::Cia => {
                let r = a >> 8 & 15;
                if a & 1 != 0 && a & 0x1000 == 0 { self.cia[0].peek(r) } else if a & 1 == 0 && a & 0x2000 == 0 { self.cia[1].peek(r) } else { 0xFF }
            }
            _ => 0,
        }
    }
    pub fn peek16(&self, a: u32) -> u16 {
        (self.peek8(a) as u16) << 8 | self.peek8(a.wrapping_add(1)) as u16
    }
    pub fn peek32(&self, a: u32) -> u32 {
        (self.peek16(a) as u32) << 16 | self.peek16(a.wrapping_add(2)) as u32
    }
    /// Changes memory behind everyone's back. Registers are written to as a program would.
    pub fn poke8(&mut self, a: u32, v: u8) {
        if a >> 24 != 0 && self.wide_address {
            if let Some((r, o)) = self.big_mut(a) {
                r.w8(o, v);
            }
            return;
        }
        let a = a & 0xFF_FFFF;
        match self.map[(a >> 16) as usize] {
            // (Even under the ROM.)
            Region::Chip => self.chip.w8((a & self.chip_mask) as usize, v),
            Region::Rom if a < 0x10_0000 => self.chip.w8((a & self.chip_mask) as usize, v),
            Region::Slow => self.slow.w8(a as usize - 0xC0_0000, v),
            Region::Rom => {
                let i = self.rom_at(a);
                Arc::make_mut(&mut self.rom)[i] = v;
            }
            Region::Card(i) => {
                let c = &mut self.cards[i as usize];
                if let Some(base) = c.base {
                    if !c.ram.is_empty() {
                        c.ram.w8((a - base) as usize, v);
                    }
                }
            }
            Region::Cia => {
                let r = a >> 8 & 15;
                if a & 1 != 0 && a & 0x1000 == 0 { self.cia_write(0, r, v) } else if a & 1 == 0 && a & 0x2000 == 0 { self.cia_write(1, r, v) }
            }
            _ => {}
        }
    }
    pub fn region(&self, a: u32) -> Region {
        self.map[(a >> 16 & 0xFF) as usize]
    }
    /// Whether an address is memory of some sort (and so fair game for a program to be in).
    pub fn is_memory(&self, a: u32) -> bool {
        if a >> 24 != 0 && self.wide_address {
            return self.big(a).is_some();
        }
        match self.region(a) {
            Region::Chip | Region::Slow | Region::Rom | Region::Extended => true,
            Region::Card(i) => !self.cards[i as usize].ram.is_empty(),
            _ => false,
        }
    }

    #[inline(always)]
    fn rom_at(&self, a: u32) -> usize {
        let n = self.rom.len();
        if n > 512 << 10 {
            // The first half's at E00000, and the second at F80000.
            return if a >= 0xF8_0000 { a as usize - 0xF8_0000 + (512 << 10) } else if a >= 0xE0_0000 { a as usize - 0xE0_0000 } else { a as usize + (512 << 10) };
        }
        a as usize & (n - 1)
    }
    #[inline]
    fn big(&self, a: u32) -> Option<(&Ram, usize)> {
        if a >= 0x0800_0000 && ((a - 0x0800_0000) as usize) < self.cpu_ram.len() {
            return Some((&self.cpu_ram, (a - 0x0800_0000) as usize));
        }
        if a < 0x0800_0000 && ((0x0800_0000 - a) as usize) <= self.board_ram.len() {
            return Some((&self.board_ram, self.board_ram.len() - (0x0800_0000 - a) as usize));
        }
        self.cards.iter().find_map(|c| c.base.filter(|b| c.zorro3 && a >= *b && a - b < c.size && !c.ram.is_empty()).map(|b| (&c.ram, (a - b) as usize)))
    }
    #[inline]
    fn big_mut(&mut self, a: u32) -> Option<(&mut Ram, usize)> {
        if a >= 0x0800_0000 && ((a - 0x0800_0000) as usize) < self.cpu_ram.len() {
            return Some((&mut self.cpu_ram, (a - 0x0800_0000) as usize));
        }
        if a < 0x0800_0000 && ((0x0800_0000 - a) as usize) <= self.board_ram.len() {
            let at = self.board_ram.len() - (0x0800_0000 - a) as usize;
            return Some((&mut self.board_ram, at));
        }
        self.cards.iter_mut().find_map(|c| c.base.filter(|b| c.zorro3 && a >= *b && a - b < c.size && !c.ram.is_empty()).map(|b| (&mut c.ram, (a - b) as usize)))
    }

    // MARK: The processor's accesses

    #[inline(always)]
    fn pass(&mut self, clocks: u32) {
        self.fraction += clocks * self.ratio;
        while self.fraction >= 65536 {
            self.fraction -= 65536;
            self.tick();
        }
    }
    /// Waits for a colour clock nobody else wants, and has it.
    #[inline]
    fn chip_turn(&mut self) {
        if self.exact {
            self.pass(2);
        } else {
            // It has to be in step with the chips first.
            self.fraction = 0;
            self.tick();
        }
        self.cpu_waiting = 0;
        while self.owner != Owner::None && self.owner != Owner::Cpu {
            self.cpu_waiting = self.cpu_waiting.saturating_add(1);
            self.tick();
        }
        self.cpu_waiting = 0;
        self.owner = Owner::Cpu;
        let (v, h) = (self.agnus.v as usize, self.agnus.h as usize);
        // (That clock's just gone by.)
        let at = v * LINE + h;
        if at > 0 {
            self.owners[at - 1] = Owner::Cpu as u8;
        }
    }
    #[inline]
    fn chip_done(&mut self) {
        if self.exact {
            self.pass(2);
        } else {
            self.tick();
        }
    }
    /// The CIAs are read in time with their clock, which is a tenth as fast.
    fn cia_turn(&mut self) {
        self.pass(2);
        self.fraction = 0;
        loop {
            self.tick();
            if self.next_e - self.now == 1 {
                break;
            }
        }
    }
    #[cold]
    fn watched(&mut self, a: u32, size: u8, write: bool, value: u32) {
        let kind = if write { WATCH_WRITE } else { WATCH_READ };
        let a = if self.wide_address { a } else { a & 0xFF_FFFF };
        if self.hit.is_none() && self.watches.iter().any(|w| w.kinds & kind != 0 && a < w.from.saturating_add(w.length) && a.saturating_add(size as u32) > w.from) {
            self.hit = Some(Access { address: a, value, size, write, copper: None });
        }
    }
    #[cold]
    pub(crate) fn watch_copper(&mut self, at: u32, r: u16, v: u16) {
        let a = 0xDF_F000 + r as u32;
        if self.hit.is_none() && self.watches.iter().any(|w| w.kinds & WATCH_WRITE != 0 && a < w.from.saturating_add(w.length) && a + 2 > w.from) {
            self.hit = Some(Access { address: a, value: v as u32, size: 2, write: true, copper: Some(at) });
        }
    }

    /// Reads one, two or four bytes. (Two and four are never across a word boundary: `split` sees to that.)
    #[inline]
    fn get(&mut self, a: u32, size: u32) -> u32 {
        if a >> 24 != 0 && self.wide_address {
            return self.get_big(a, size);
        }
        let a = a & 0xFF_FFFF;
        match self.map[(a >> 16) as usize] {
            Region::Chip => {
                self.chip_turn();
                let o = (a & self.chip_mask) as usize;
                let v = match size {
                    1 => self.chip.r8(o) as u32,
                    2 => self.chip.r16(o) as u32,
                    _ => {
                        if self.chipset != Chipset::Aga || a & 2 != 0 {
                            self.chip_done();
                            self.chip_turn();
                        }
                        self.peek_chip32(o)
                    }
                };
                self.chip_done();
                v
            }
            Region::Rom => {
                self.pass(self.rom_clocks);
                let o = self.rom_at(a);
                read(&self.rom, o, size)
            }
            Region::Extended => {
                self.pass(self.rom_clocks);
                let o = (a - self.extended_at) as usize % self.extended.len();
                read(&self.extended, o, size)
            }
            Region::Slow => {
                self.chip_turn();
                if size == 4 {
                    self.chip_done();
                    self.chip_turn();
                }
                self.chip_done();
                read(&self.slow.data, a as usize - 0xC0_0000, size)
            }
            Region::Card(i) => {
                if self.exact {
                    self.pass(if size == 4 { 8 } else { 4 });
                } else {
                    // Zorro II's no faster for a faster processor.
                    self.pass(65536 * 2 / self.ratio.max(1) * if size == 4 { 2 } else { 1 });
                }
                self.cards[i as usize].read(a, size)
            }
            r => self.get_other(r, a, size),
        }
    }
    #[inline]
    fn peek_chip32(&self, o: usize) -> u32 {
        read(&self.chip.data, o, 4)
    }
    fn get_big(&mut self, a: u32, size: u32) -> u32 {
        self.pass(self.fast_clocks);
        if let Some((r, o)) = self.big(a) {
            return read(&r.data, o, size);
        }
        if a >> 16 == 0xFF00 {
            return self.config_read(a, size, true);
        }
        if self.strict {
            self.bus_error = true;
        }
        0
    }

    /// Anything that isn't memory.
    fn get_other(&mut self, r: Region, a: u32, size: u32) -> u32 {
        if size == 4 {
            return self.get_other(r, a, 2) << 16 | self.get_other(r, a + 2, 2);
        }
        match r {
            Region::Custom => {
                self.chip_turn();
                let v = self.custom_read((a & 0x1FE) as u16) as u32;
                self.chip_done();
                if size == 2 { v } else if a & 1 == 0 { v >> 8 } else { v & 0xFF }
            }
            Region::Cia => {
                self.cia_turn();
                let r = a >> 8 & 15;
                let low = if a & 0x1000 == 0 { self.cia_read(0, r) } else { 0xFF };
                let high = if a & 0x2000 == 0 { self.cia_read(1, r) } else { 0xFF };
                self.pass(4);
                if size == 2 { (high as u32) << 8 | low as u32 } else if a & 1 == 0 { high as u32 } else { low as u32 }
            }
            Region::Config => {
                self.pass(4);
                self.config_read(a, size, false)
            }
            Region::Clock => {
                self.pass(4);
                let v = self.clock.as_mut().map_or(0xFF, |c| c.read(a >> 2 & 15, self.now)) as u32;
                if size == 2 { v | 0x4000 } else if a & 1 != 0 { v } else { 0x40 }
            }
            Region::Gayle => {
                self.pass(4);
                self.gayle_read(a, size)
            }
            Region::Ide4000 => {
                self.pass(4);
                self.ide_4000_read(a, size)
            }
            Region::Akiko => {
                self.pass(4);
                self.akiko_read(a, size)
            }
            Region::Ramsey => {
                self.pass(4);
                // The controller's version, and Gary's timeout bit.
                let v = match a & 0x43 {
                    0x03 => self.ramsey.unwrap_or(0) as u32,
                    0x43 => 0x0F,
                    _ => 0x80,
                };
                if size == 2 { v << 8 | v } else { v }
            }
            _ => {
                self.pass(4);
                if self.strict {
                    self.bus_error = true;
                }
                // Whatever was last on the bus, more or less.
                0
            }
        }
    }

    #[inline]
    fn put(&mut self, a: u32, size: u32, v: u32) {
        if a >> 24 != 0 && self.wide_address {
            self.pass(self.fast_clocks);
            if let Some((r, o)) = self.big_mut(a) {
                store(r, o, size, v);
            } else if a >> 16 == 0xFF00 {
                self.config_write(a, size, v, true);
            } else if self.strict {
                self.bus_error = true;
            }
            return;
        }
        let a = a & 0xFF_FFFF;
        match self.map[(a >> 16) as usize] {
            Region::Chip => {
                self.chip_turn();
                if size == 4 && (self.chipset != Chipset::Aga || a & 2 != 0) {
                    self.chip_done();
                    self.chip_turn();
                }
                let o = (a & self.chip_mask) as usize;
                store(&mut self.chip, o, size, v);
                self.data_bus = v as u16;
                self.chip_done();
            }
            Region::Slow => {
                self.chip_turn();
                if size == 4 {
                    self.chip_done();
                    self.chip_turn();
                }
                store(&mut self.slow, a as usize - 0xC0_0000, size, v);
                self.chip_done();
            }
            Region::Card(i) => {
                if self.exact {
                    self.pass(if size == 4 { 8 } else { 4 });
                } else {
                    self.pass(65536 * 2 / self.ratio.max(1) * if size == 4 { 2 } else { 1 });
                }
                self.card_write(i as usize, a, size, v);
            }
            Region::Rom | Region::Extended => {
                self.pass(self.rom_clocks);
                // (A program that writes under the ROM, before it's out of the way, gets through to memory.)
                if a < 0x10_0000 {
                    let o = (a & self.chip_mask) as usize;
                    store(&mut self.chip, o, size, v);
                }
            }
            r => self.put_other(r, a, size, v),
        }
    }
    fn put_other(&mut self, r: Region, a: u32, size: u32, v: u32) {
        if size == 4 {
            self.put_other(r, a, 2, v >> 16);
            self.put_other(r, a + 2, 2, v & 0xFFFF);
            return;
        }
        match r {
            Region::Custom => {
                // (A byte's on both halves of the bus.)
                let v = if size == 1 { v << 8 | v } else { v } as u16;
                // It's done during the clock, just as the copper's are.
                self.cpu_write = ((a & 0x1FE) as u16, v);
                self.cpu_writing = true;
                self.chip_turn();
                self.chip_done();
            }
            Region::Cia => {
                self.cia_turn();
                let r = a >> 8 & 15;
                if a & 0x1000 == 0 && (size == 2 || a & 1 != 0) {
                    self.cia_write(0, r, v as u8);
                }
                if a & 0x2000 == 0 && (size == 2 || a & 1 == 0) {
                    self.cia_write(1, r, if size == 2 { v >> 8 } else { v } as u8);
                }
                self.pass(4);
            }
            Region::Config => {
                self.pass(4);
                self.config_write(a, size, v, false);
            }
            Region::Clock => {
                self.pass(4);
                if size == 2 || a & 1 != 0 {
                    if let Some(c) = &mut self.clock {
                        c.write(a >> 2 & 15, v as u8 & 15);
                    }
                }
            }
            Region::Gayle => {
                self.pass(4);
                self.gayle_write(a, size, v);
            }
            Region::Ide4000 => {
                self.pass(4);
                self.ide_4000_write(a, size, v);
            }
            Region::Akiko => {
                self.pass(4);
                self.akiko_write(a, size, v);
            }
            Region::Ramsey => self.pass(4),
            _ => {
                self.pass(4);
                if self.strict {
                    self.bus_error = true;
                }
            }
        }
    }
}

#[inline(always)]
fn read(m: &[u8], o: usize, size: u32) -> u32 {
    match size {
        1 => m[o] as u32,
        2 => u16::from_be_bytes([m[o], m[o + 1]]) as u32,
        _ => match m.get(o..o + 4) {
            Some(b) => u32::from_be_bytes(b.try_into().unwrap()),
            None => (0..4).fold(0, |v, i| v << 8 | m.get(o + i).copied().unwrap_or(0) as u32),
        },
    }
}
#[inline(always)]
fn store(r: &mut Ram, o: usize, size: u32, v: u32) {
    match size {
        1 => r.w8(o, v as u8),
        2 => r.w16(o, v as u16),
        _ if o + 4 <= r.len() => r.w32(o, v),
        _ => r.w16(o, (v >> 16) as u16),
    }
}

impl cpu::Bus for Board {
    #[inline]
    fn read8(&mut self, a: u32) -> u8 {
        let v = self.get(a, 1);
        if self.watch_any {
            self.watched(a, 1, false, v);
        }
        v as u8
    }
    #[inline]
    fn read16(&mut self, a: u32) -> u16 {
        let v = if a & 1 == 0 { self.get(a, 2) } else { self.get(a, 1) << 8 | self.get(a.wrapping_add(1), 1) };
        if self.watch_any {
            self.watched(a, 2, false, v);
        }
        v as u16
    }
    #[inline]
    fn read32(&mut self, a: u32) -> u32 {
        let v = if a & 1 == 0 && a & 0xFFFF != 0xFFFE {
            self.get(a, 4)
        } else if a & 1 == 0 {
            self.get(a, 2) << 16 | self.get(a.wrapping_add(2), 2)
        } else {
            self.get(a, 1) << 24 | self.get(a.wrapping_add(1), 2) << 8 | self.get(a.wrapping_add(3), 1)
        };
        if self.watch_any {
            self.watched(a, 4, false, v);
        }
        v
    }
    #[inline]
    fn write8(&mut self, a: u32, v: u8) {
        if self.watch_any {
            self.watched(a, 1, true, v as u32);
        }
        self.put(a, 1, v as u32);
    }
    #[inline]
    fn write16(&mut self, a: u32, v: u16) {
        if self.watch_any {
            self.watched(a, 2, true, v as u32);
        }
        if a & 1 == 0 {
            self.put(a, 2, v as u32);
        } else {
            self.put(a, 1, v as u32 >> 8);
            self.put(a.wrapping_add(1), 1, v as u32 & 0xFF);
        }
    }
    #[inline]
    fn write32(&mut self, a: u32, v: u32) {
        if self.watch_any {
            self.watched(a, 4, true, v);
        }
        if a & 1 == 0 && a & 0xFFFF != 0xFFFE {
            self.put(a, 4, v);
        } else if a & 1 == 0 {
            self.put(a, 2, v >> 16);
            self.put(a.wrapping_add(2), 2, v & 0xFFFF);
        } else {
            self.put(a, 1, v >> 24);
            self.put(a.wrapping_add(1), 2, v >> 8 & 0xFFFF);
            self.put(a.wrapping_add(3), 1, v & 0xFF);
        }
    }
    #[inline]
    fn fetch(&mut self, a: u32, timed: bool) -> u16 {
        if timed {
            return self.get(a, 2) as u16;
        }
        self.peek16_fast(a)
    }
    #[inline]
    fn idle(&mut self, clocks: u32) {
        self.pass(clocks);
    }
    #[inline]
    fn ipl(&self) -> u8 {
        self.paula.interrupt_level()
    }
    fn reset(&mut self) {
        self.reset_line = true;
    }
    #[inline]
    fn take_bus_error(&mut self) -> bool {
        std::mem::take(&mut self.bus_error)
    }
}

impl Board {
    /// An instruction word that's in the cache.
    #[inline]
    fn peek16_fast(&self, a: u32) -> u16 {
        if a >> 24 != 0 && self.wide_address {
            return self.big(a).map_or(0, |(r, o)| read(&r.data, o, 2) as u16);
        }
        let a = a & 0xFF_FFFF;
        match self.map[(a >> 16) as usize] {
            Region::Chip => self.chip.r16((a & self.chip_mask) as usize & !1),
            Region::Rom => read(&self.rom, self.rom_at(a), 2) as u16,
            _ => self.peek16(a),
        }
    }

    /// Everything but the memory, which rewinding keeps by the page.
    pub fn sync_chips(&mut self, s: &mut State) {
        self.now.sync(s);
        self.agnus.sync(s);
        self.denise.sync(s);
        self.blitter.sync(s);
        self.paula.sync(s);
        self.cia.sync(s);
        self.keyboard.sync(s);
        self.floppies.sync(s);
        self.ports.sync(s);
        let mut n = self.cards.len();
        n.sync(s);
        if n != self.cards.len() {
            s.fail();
            return;
        }
        for c in self.cards.iter_mut() {
            c.sync(s);
        }
        if let Some(c) = &mut self.clock {
            c.sync(s);
        }
        if let Some(c) = &mut self.gayle {
            c.sync(s);
        }
        if let Some(c) = &mut self.ide {
            c.sync(s);
        }
        if let Some(c) = &mut self.controller {
            c.sync(s);
        }
        if let Some(c) = &mut self.akiko {
            c.sync(s);
        }
        self.overlay.sync(s);
        self.led.sync(s);
        self.next_e.sync(s);
        self.data_bus.sync(s);
        self.fraction.sync(s);
        self.disk_transfers.sync(s);
        self.printed_total.sync(s);
        self.written.sync(s);
        if s.loading() {
            self.remap();
            self.owner = Owner::None;
        }
    }
    /// All its memory, and where each piece is.
    pub fn ram(&self) -> Vec<(u32, &Ram)> {
        let mut v = vec![(0, &self.chip), (0xC0_0000, &self.slow), (0x0800_0000 - self.board_ram.len() as u32, &self.board_ram), (0x0800_0000, &self.cpu_ram)];
        v.extend(self.cards.iter().filter_map(|c| Some((c.base?, &c.ram))));
        v.retain(|r| !r.1.is_empty());
        v
    }
    /// The memories a machine has, in order.
    pub fn memories(&mut self) -> Vec<&mut Ram> {
        let mut v = vec![&mut self.chip, &mut self.slow, &mut self.board_ram, &mut self.cpu_ram];
        v.extend(self.cards.iter_mut().map(|c| &mut c.ram));
        v.retain(|r| !r.is_empty());
        v
    }
}
