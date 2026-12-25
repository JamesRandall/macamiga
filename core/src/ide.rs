//! IDE, as the A600, A1200 and A4000 have: two hard discs on one cable.

use crate::board::Board;
use crate::hd::HardDisc;
use crate::state::{State, Sync};

#[derive(Clone, Copy, PartialEq, Default)]
#[repr(u8)]
enum Then {
    #[default]
    Nothing,
    Read,
    /// Data's wanted, and it says so with an interrupt; or it doesn't.
    Write,
    First,
    Ready,
    Identify,
}
const THENS: [Then; 6] = [Then::Nothing, Then::Read, Then::Write, Then::First, Then::Ready, Then::Identify];

/// Colour clocks a drive takes to get round to anything.
const COMMAND: u32 = 200;
const NEXT: u32 = 80;

#[derive(Default)]
pub struct Ide {
    pub discs: [Option<HardDisc>; 2],
    pub irq: bool,
    error: u8,
    features: u8,
    count: u8,
    sector: u8,
    cylinder: u16,
    select: u8,
    control: u8,
    status: u8,
    /// What's being moved, and how far it's got.
    buffer: Vec<u8>,
    at: usize,
    writing: bool,
    /// Sectors still to come, where from, and how many to an interrupt.
    left: u32,
    lba: u64,
    multiple: u8,
    /// What it's busy with, how many clocks until that's asked for, and when it'll be ready.
    then: Then,
    wait: u32,
    pub(crate) due: u64,
    /// For the light.
    pub activity: u32,
}
impl Sync for Ide {
    fn sync(&mut self, s: &mut State) {
        self.irq.sync(s);
        self.error.sync(s);
        self.features.sync(s);
        self.count.sync(s);
        self.sector.sync(s);
        self.cylinder.sync(s);
        self.select.sync(s);
        self.control.sync(s);
        self.status.sync(s);
        s.vec(&mut self.buffer, 1 << 20);
        self.at.sync(s);
        self.writing.sync(s);
        self.left.sync(s);
        self.lba.sync(s);
        self.multiple.sync(s);
        let mut then = self.then as u8;
        then.sync(s);
        self.then = THENS[then as usize % THENS.len()];
        self.wait.sync(s);
        self.due.sync(s);
        self.activity.sync(s);
    }
}

const BUSY_NOT_READY: u8 = 0x50;
const DATA: u8 = 8;
const ERROR: u8 = 1;

impl Ide {
    pub fn reset(&mut self) {
        let discs = std::mem::take(&mut self.discs);
        *self = Ide { discs, activity: self.activity, ..Default::default() };
        self.signature();
    }
    fn signature(&mut self) {
        (self.error, self.count, self.sector, self.cylinder, self.select) = (1, 1, 1, 0, 0);
        self.status = BUSY_NOT_READY;
        self.buffer.clear();
        self.at = 0;
        self.left = 0;
        self.irq = false;
        (self.then, self.wait, self.due) = (Then::Nothing, 0, 0);
    }
    /// Goes away to do something.
    fn soon(&mut self, then: Then, clocks: u32) {
        (self.then, self.wait) = (then, clocks);
        self.status = 0x80;
    }
    fn carry_on(&mut self) {
        match std::mem::take(&mut self.then) {
            Then::Nothing => {}
            Then::Read => self.next_read(),
            Then::Write => {
                self.next_write();
                self.raise();
            }
            Then::First => self.next_write(),
            Then::Ready => self.done(),
            Then::Identify => {
                let u = self.unit();
                self.buffer = self.discs[u].as_ref().unwrap().identify(u);
                self.at = 0;
                self.left = 0;
                self.writing = false;
                self.status = BUSY_NOT_READY | DATA;
                self.raise();
            }
        }
    }
    fn unit(&self) -> usize {
        (self.select >> 4 & 1) as usize
    }
    fn raise(&mut self) {
        self.irq = self.control & 2 == 0;
    }
    fn fail(&mut self, why: u8) {
        self.error = why;
        self.status = BUSY_NOT_READY | ERROR;
        self.buffer.clear();
        self.left = 0;
        self.raise();
    }
    fn done(&mut self) {
        self.status = BUSY_NOT_READY;
        self.buffer.clear();
        self.raise();
    }
    /// The block the registers name.
    fn block(&self) -> u64 {
        if self.select & 0x40 != 0 {
            return (self.select as u64 & 15) << 24 | (self.cylinder as u64) << 8 | self.sector as u64;
        }
        let (_, heads, sectors) = self.discs[self.unit()].as_ref().map_or((0, 16, 63), |d| d.geometry());
        (self.cylinder as u64 * heads as u64 + (self.select & 15) as u64) * sectors as u64 + (self.sector as u64).saturating_sub(1)
    }

    fn command(&mut self, c: u8) {
        self.irq = false;
        self.error = 0;
        let u = self.unit();
        let Some(d) = &self.discs[u] else { return };
        let size = d.blocks();
        self.activity = self.activity.wrapping_add(1);
        match c {
            0x10..=0x1F | 0x70..=0x7F | 0x91 | 0xE0..=0xE3 | 0xE7 | 0x94..=0x97 => self.soon(Then::Ready, COMMAND),
            0x90 => {
                self.error = 1;
                self.done();
            }
            0xEF => self.done(),
            0xC6 => {
                if self.count > 0 && self.count <= 16 {
                    self.multiple = self.count;
                    self.done();
                } else {
                    self.fail(4);
                }
            }
            0xEC => self.soon(Then::Identify, COMMAND),
            0x20 | 0x21 | 0xC4 | 0x30 | 0x31 | 0xC5 | 0x40 | 0x41 => {
                self.lba = self.block();
                self.left = if self.count == 0 { 256 } else { self.count as u32 };
                if self.lba + self.left as u64 > size {
                    return self.fail(0x10);
                }
                if c & 0xF0 == 0x40 {
                    self.left = 0;
                    return self.done();
                }
                if c < 0xC0 {
                    self.multiple = self.multiple & 0x7F | 0x80;
                } else {
                    self.multiple &= 0x7F;
                }
                self.writing = c & 0xF0 == 0x30 || c == 0xC5;
                if self.writing {
                    if d.read_only {
                        return self.fail(0x40);
                    }
                    self.soon(Then::First, 20);
                } else {
                    self.soon(Then::Read, COMMAND);
                }
            }
            _ => self.fail(4),
        }
    }
    /// Sectors to an interrupt.
    fn batch(&self) -> u32 {
        if self.multiple & 0x80 != 0 { 1 } else { (self.multiple as u32).max(1) }.min(self.left)
    }
    fn next_read(&mut self) {
        let n = self.batch();
        let u = self.unit();
        self.buffer.clear();
        for i in 0..n {
            let mut b = [0; 512];
            self.discs[u].as_ref().unwrap().read(self.lba + i as u64, &mut b);
            self.buffer.extend(b);
        }
        self.lba += n as u64;
        self.left -= n;
        self.at = 0;
        self.status = BUSY_NOT_READY | DATA;
        self.raise();
    }
    fn next_write(&mut self) {
        let n = self.batch();
        self.buffer = vec![0; n as usize * 512];
        self.at = 0;
        self.status = BUSY_NOT_READY | DATA;
    }

    fn data_in(&mut self) -> u16 {
        if self.writing || self.at + 2 > self.buffer.len() {
            return 0xFFFF;
        }
        let v = u16::from_be_bytes([self.buffer[self.at], self.buffer[self.at + 1]]);
        self.at += 2;
        if self.at == self.buffer.len() {
            if self.left > 0 {
                self.soon(Then::Read, NEXT);
            } else {
                self.status = BUSY_NOT_READY;
                self.buffer.clear();
                self.at = 0;
            }
        }
        v
    }
    fn data_out(&mut self, v: u16) {
        if !self.writing || self.at + 2 > self.buffer.len() {
            return;
        }
        self.buffer[self.at..self.at + 2].copy_from_slice(&v.to_be_bytes());
        self.at += 2;
        if self.at < self.buffer.len() {
            return;
        }
        let u = self.unit();
        let data = std::mem::take(&mut self.buffer);
        for b in data.chunks(512) {
            self.discs[u].as_mut().unwrap().write(self.lba, b);
            self.lba += 1;
        }
        self.left -= data.len() as u32 / 512;
        if self.left > 0 {
            self.soon(Then::Write, NEXT);
        } else {
            self.soon(Then::Ready, NEXT);
        }
    }

    fn register(&mut self, r: u32, alternative: bool) -> u8 {
        if self.discs[self.unit()].is_none() {
            // Nobody home: but if the other's there it answers for it.
            return if self.discs[self.unit() ^ 1].is_some() && r != 7 { 0 } else if self.discs.iter().any(|d| d.is_some()) { 0 } else { 0x7F };
        }
        match r {
            1 => self.error,
            2 => self.count,
            3 => self.sector,
            4 => self.cylinder as u8,
            5 => (self.cylinder >> 8) as u8,
            6 => self.select | 0xA0,
            _ => {
                if !alternative {
                    self.irq = false;
                }
                self.status
            }
        }
    }
    fn set_register(&mut self, r: u32, v: u8, control: bool) {
        if control {
            if self.control & 4 != 0 && v & 4 == 0 {
                self.signature();
            }
            self.control = v;
            return;
        }
        match r {
            1 => self.features = v,
            2 => self.count = v,
            3 => self.sector = v,
            4 => self.cylinder = self.cylinder & 0xFF00 | v as u16,
            5 => self.cylinder = self.cylinder & 0xFF | (v as u16) << 8,
            6 => self.select = v,
            _ => self.command(v),
        }
    }
}

impl Board {
    pub(crate) fn ide_read(&mut self, a: u32, size: u32) -> u32 {
        let Some(i) = &mut self.ide else { return if size == 2 { 0xFFFF } else { 0xFF } };
        let r = a >> 2 & 7;
        let control = a & 0x1000 != 0;
        if r == 0 && !control {
            let v = i.data_in() as u32;
            self.ide_wait();
            return if size == 2 { v } else { v >> 8 };
        }
        let v = i.register(r, control) as u32;
        if size == 2 { v << 8 | v } else { v }
    }
    pub(crate) fn ide_write(&mut self, a: u32, size: u32, v: u32) {
        let Some(i) = &mut self.ide else { return };
        let r = a >> 2 & 7;
        let control = a & 0x1000 != 0;
        if r == 0 && !control {
            i.data_out(if size == 2 { v } else { v << 8 } as u16);
        } else {
            i.set_register(r, if size == 2 { v >> 8 } else { v } as u8, control);
        }
        self.ide_wait();
        self.other_lines();
    }
    fn ide_wait(&mut self) {
        let now = self.now;
        if let Some(i) = &mut self.ide {
            if i.wait > 0 {
                i.due = now + std::mem::take(&mut i.wait) as u64;
            }
        }
    }
    #[inline]
    pub(crate) fn ide_tick(&mut self) {
        if self.ide.as_ref().is_some_and(|i| i.due > 0 && self.now >= i.due) {
            let i = self.ide.as_mut().unwrap();
            i.due = 0;
            i.carry_on();
            self.other_lines();
        }
    }
    pub(crate) fn ide_4000_read(&mut self, a: u32, size: u32) -> u32 {
        if a & 0x3000 == 0x3000 && a & 0x1F < 4 {
            // Its interrupt, which looking at turns off.
            let on = self.ide.as_ref().is_some_and(|i| i.irq);
            let v = if on { 0x8000 } else { 0 };
            return if size == 2 { v } else { v >> 8 };
        }
        if a & 0x2000 == 0 {
            return if size == 2 { 0xFFFF } else { 0xFF };
        }
        self.ide_read(a, size)
    }
    pub(crate) fn ide_4000_write(&mut self, a: u32, size: u32, v: u32) {
        if a & 0x2000 != 0 {
            self.ide_write(a, size, v);
        }
    }
}
