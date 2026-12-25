//! What goes in the slots and round the edges: memory cards and the hard
//! disc controller, which configure themselves, the battery-backed clock,
//! and Gayle, which looks after the A600's and A1200's IDE and card slot.

use crate::board::{Board, Ram};
use crate::state::{State, Sync};
use crate::sync_fields;
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct Card {
    pub name: &'static str,
    pub maker: u16,
    pub product: u8,
    pub serial: u32,
    pub zorro3: bool,
    pub size: u32,
    pub base: Option<u32>,
    /// It's been told to go away.
    pub shut_up: bool,
    low: u8,
    pub ram: Ram,
    /// For the hard disc controller: its ROM, and it reads as itself.
    pub rom: Arc<Vec<u8>>,
    pub(crate) reply: bool,
}
impl Sync for Card {
    fn sync(&mut self, s: &mut State) {
        let mut base = self.base.map_or(0, |b| b as u64 + 1);
        base.sync(s);
        self.base = base.checked_sub(1).map(|b| b as u32);
        self.shut_up.sync(s);
        self.low.sync(s);
        self.reply.sync(s);
    }
}

pub const CONTROLLER_ROM: u32 = 0x1000;

impl Card {
    pub fn memory(size: u32, zorro3: bool) -> Card {
        Card { name: if zorro3 { "Zorro III memory" } else { "Zorro II memory" }, maker: 2011, product: if zorro3 { 0x53 } else { 0x51 }, serial: 1, zorro3, size, ram: Ram::new(size as usize), ..Default::default() }
    }
    pub fn controller(rom: Arc<Vec<u8>>) -> Card {
        Card { name: "Hard disc controller", maker: 2011, product: 0x68, serial: 1, size: 0x10000, rom, ..Default::default() }
    }
    pub fn is_controller(&self) -> bool {
        !self.rom.is_empty()
    }
    pub(crate) fn interrupting(&self) -> bool {
        false
    }

    /// The bytes a card describes itself with.
    fn describe(&self, i: u32) -> u8 {
        let k = self.size >> 16;
        let (size, extended) = if self.zorro3 && k >= 256 { ((k / 256).trailing_zeros() as u8, true) } else { (if k >= 128 { 0 } else { k.trailing_zeros() as u8 + 1 }, false) };
        match i {
            0 => (if self.zorro3 { 0x80 } else { 0xC0 }) | if self.ram.is_empty() { 0 } else { 0x20 } | if self.rom.is_empty() { 0 } else { 0x10 } | size,
            1 => self.product,
            2 => (if self.ram.is_empty() { 0 } else { 0x80 }) | if self.zorro3 { 0x10 | if extended { 0x20 } else { 0 } } else { 0 },
            4 => (self.maker >> 8) as u8,
            5 => self.maker as u8,
            6..=9 => (self.serial >> (8 * (9 - i))) as u8,
            10 if !self.rom.is_empty() => (CONTROLLER_ROM >> 8) as u8,
            11 if !self.rom.is_empty() => CONTROLLER_ROM as u8,
            _ => 0,
        }
    }
    pub fn peek(&self, a: u32) -> u8 {
        let o = (a - self.base.unwrap_or(a)) as usize;
        if !self.ram.is_empty() {
            return self.ram.data[o];
        }
        if o < 0x80 {
            // (Still as it was before it was configured.)
            return self.nibble(o as u32, false);
        }
        if o == 0x109 {
            return self.reply as u8;
        }
        o.checked_sub(CONTROLLER_ROM as usize).and_then(|o| self.rom.get(o)).copied().unwrap_or(0)
    }
    pub(crate) fn read(&self, a: u32, size: u32) -> u32 {
        let o = (a - self.base.unwrap_or(a)) as usize;
        if !self.ram.is_empty() {
            return match size {
                1 => self.ram.r8(o) as u32,
                2 => self.ram.r16(o) as u32,
                _ => self.ram.r32(o),
            };
        }
        (0..size).fold(0, |v, i| v << 8 | self.peek(a + i) as u32)
    }
    /// A register of the configuration space: half a byte in each, most of them upside down.
    fn nibble(&self, o: u32, wide: bool) -> u8 {
        if o & 1 != 0 {
            return 0xFF;
        }
        let (i, low) = if wide { ((o & 0xFF) / 4, o & 0x100 != 0) } else { (o / 4, o & 2 != 0) };
        if i == 16 {
            return 0;
        }
        let v = self.describe(i);
        let v = if i == 0 { v } else { !v };
        (if low { v << 4 } else { v & 0xF0 }) | 0xF
    }
}

impl Board {
    fn configuring(&self) -> Option<usize> {
        self.cards.iter().position(|c| c.base.is_none() && !c.shut_up)
    }
    pub(crate) fn config_read(&mut self, a: u32, size: u32, wide: bool) -> u32 {
        // (Zorro III cards that aren't configured yet are at the top of the big machines' memory; the rest at E80000.)
        let Some(i) = self.configuring().filter(|i| !wide || self.cards[*i].zorro3) else {
            // Nothing there: it reads as a card of no sort.
            return if size == 4 { u32::MAX } else { (1u32 << (8 * size)) - 1 };
        };
        let o = a & 0xFFFF;
        (0..size).fold(0, |v, k| v << 8 | if o + k < 0x200 { self.cards[i].nibble(o + k, wide) } else { 0xFF } as u32)
    }
    pub(crate) fn config_write(&mut self, a: u32, size: u32, v: u32, wide: bool) {
        let Some(i) = self.configuring().filter(|i| !wide || self.cards[*i].zorro3) else { return };
        let c = &mut self.cards[i];
        match (a & 0xFFFF, size) {
            (0x48, 1 | 2) if !c.zorro3 => {
                let v = if size == 2 { v >> 8 } else { v } as u8;
                // (Not rounded to its size: 4M and 8M go at 200000, where the space for them begins.)
                c.base = Some(((v & 0xF0 | c.low >> 4) as u32) << 16);
            }
            (0x4A, 1 | 2) => c.low = if size == 2 { v >> 8 } else { v } as u8,
            (0x48, _) => c.low = if size == 2 { v >> 8 } else { v } as u8,
            (0x44, _) if c.zorro3 => {
                let base = match size {
                    1 => v << 24 | (c.low as u32) << 16,
                    2 => v << 16,
                    _ => v,
                };
                c.base = Some(base & !(c.size - 1));
            }
            (0x4C | 0x4E, _) => c.shut_up = true,
            _ => return,
        }
        self.remap();
    }
    pub(crate) fn card_write(&mut self, i: usize, a: u32, size: u32, v: u32) {
        let c = &mut self.cards[i];
        let Some(base) = c.base else { return };
        let o = (a - base) as usize;
        if !c.ram.is_empty() {
            match size {
                1 => c.ram.w8(o, v as u8),
                2 => c.ram.w16(o, v as u16),
                _ => c.ram.w32(o, v),
            }
        } else if c.is_controller() {
            self.controller_write(o as u32, size, v);
        }
    }
}

// MARK: The clock

/// An OKI MSM6242, or the Ricoh RF5C01 of the big machines.
#[derive(Clone, Default)]
pub struct Clock {
    pub ricoh: bool,
    /// Seconds since 1970, by the clock on the wall, when the machine was switched on; and colour clocks to a second.
    pub epoch: i64,
    pub rate: u32,
    pub(crate) control: [u8; 3],
    /// The Ricoh's alarm and memory.
    pub(crate) banks: [[u8; 13]; 4],
}
sync_fields!(Clock { ricoh, epoch, rate, control, banks });

/// Year, month, day, and the day of the week, from days since 1970.
pub fn civil(days: i64) -> (i64, u32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m as u32, (doy - (153 * mp + 2) / 5 + 1) as u32, (days + 4).rem_euclid(7) as u32)
}

impl Clock {
    pub fn read(&mut self, r: u32, now: u64) -> u8 {
        let time = self.epoch + (now / self.rate.max(1) as u64) as i64;
        let (y, m, d, w) = civil(time.div_euclid(86400));
        let t = time.rem_euclid(86400) as u32;
        let (h, min, s) = (t / 3600, t / 60 % 60, t % 60);
        let y = (y % 100) as u32;
        let v = if self.ricoh {
            let bank = self.control[0] & 3;
            match r {
                13 => return self.control[0],
                14 | 15 => return 0,
                _ if bank > 0 => return self.banks[bank as usize][r as usize] & 15,
                0 => s % 10,
                1 => s / 10,
                2 => min % 10,
                3 => min / 10,
                4 => h % 10,
                5 => h / 10,
                6 => w,
                7 => d % 10,
                8 => d / 10,
                9 => m % 10,
                10 => m / 10,
                11 => y % 10,
                _ => y / 10,
            }
        } else {
            match r {
                0 => s % 10,
                1 => s / 10,
                2 => min % 10,
                3 => min / 10,
                4 => h % 10,
                5 => h / 10,
                6 => d % 10,
                7 => d / 10,
                8 => m % 10,
                9 => m / 10,
                10 => y % 10,
                11 => y / 10,
                12 => w,
                13 => 0,
                14 => return self.control[1],
                _ => return self.control[2] | 4,
            }
        };
        v as u8
    }
    pub fn write(&mut self, r: u32, v: u8) {
        // (The time's the Mac's: setting it does nothing.)
        if self.ricoh {
            let bank = (self.control[0] & 3) as usize;
            match r {
                13 => self.control[0] = v,
                0..=12 if bank > 0 => self.banks[bank][r as usize] = v,
                _ => {}
            }
        } else if r >= 13 {
            self.control[r as usize - 13] = v;
        }
    }
}

// MARK: Gayle

#[derive(Clone, Default)]
pub struct Gayle {
    /// D0 for the A600's, D1 for the A1200's.
    pub id: u8,
    pub(crate) bit: u8,
    pub(crate) card: u8,
    pub status: u8,
    pub enable: u8,
    pub(crate) config: u8,
}
sync_fields!(Gayle { id, bit, card, status, enable, config });

impl Gayle {
    pub fn reset(&mut self) {
        *self = Gayle { id: self.id, ..Default::default() };
    }
}

impl Board {
    pub(crate) fn gayle_read(&mut self, a: u32, size: u32) -> u32 {
        if a & 0xF0000 == 0xE0000 {
            let g = self.gayle.as_mut().unwrap();
            if a & 0xF000 == 0x1000 {
                // One bit of what it is, each time.
                let v = (g.id << g.bit & 0x80) as u32 | 0x7F;
                g.bit = (g.bit + 1) & 7;
                return if size == 2 { v << 8 | v } else { v };
            }
            return if size == 2 { 0x7F7F } else { 0x7F };
        }
        if a & 0x8000 == 0 {
            return self.ide_read(a, size);
        }
        let ide = self.ide.as_ref().is_some_and(|i| i.irq);
        let g = self.gayle.as_mut().unwrap();
        let v = match a >> 12 & 3 {
            0 => g.card & !0x80 | (ide as u8) << 7,
            1 => g.status | (ide as u8) << 7,
            2 => g.enable,
            _ => g.config,
        } as u32;
        if size == 2 { v << 8 | v } else { v }
    }
    pub(crate) fn gayle_write(&mut self, a: u32, size: u32, v: u32) {
        let g = self.gayle.as_mut().unwrap();
        if a & 0xF0000 == 0xE0000 {
            g.bit = 0;
            return;
        }
        if a & 0x8000 == 0 {
            return self.ide_write(a, size, v);
        }
        let v = if size == 2 { v >> 8 } else { v } as u8;
        match a >> 12 & 3 {
            0 => g.card = v,
            // Writing noughts clears them.
            1 => g.status &= v | 0x80 & v | 3,
            2 => g.enable = v,
            _ => g.config = v & 15,
        }
        self.other_lines();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(super::civil(0), (1970, 1, 1, 4));
        assert_eq!(super::civil(11016), (2000, 2, 29, 2));
        assert_eq!(super::civil(20812), (2026, 12, 25, 5));
    }
}
