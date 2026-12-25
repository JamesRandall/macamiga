//! The two 8520s: timers, the time of day, the keyboard's serial line and
//! a lot of loose wires. They count at a tenth of the 68000's speed: every
//! five colour clocks.

use crate::board::Board;
use crate::sync_fields;

#[derive(Default, Clone)]
pub struct Cia {
    pub pra: u8,
    pub prb: u8,
    pub ddra: u8,
    pub ddrb: u8,
    pub ta: u16,
    pub tb: u16,
    pub la: u16,
    pub lb: u16,
    pub cra: u8,
    pub crb: u8,
    /// Ticks before a timer that's been started gets going.
    wait: [u8; 2],
    pub tod: u32,
    pub alarm: u32,
    tod_latch: u32,
    latched: bool,
    tod_stopped: bool,
    /// The time's the alarm's.
    ringing: bool,
    pub icr: u8,
    pub imr: u8,
    /// Asking for an interrupt.
    pub irq: bool,
    pub sdr: u8,
    /// Bits left to send, two for each.
    sending: u8,
    sdr_full: bool,
    /// What timers are putting on port B: levels, and pulses.
    toggle: u8,
    pulse: u8,
    /// The CNT line's low; and what's come in on the serial line so far, and how many bits.
    cnt_low: bool,
    shift: u8,
    shifted: u8,
}

sync_fields!(Cia { pra, prb, ddra, ddrb, ta, tb, la, lb, cra, crb, wait, tod, alarm, tod_latch, latched, tod_stopped, ringing, icr, imr, irq, sdr, sending, sdr_full, toggle, pulse, cnt_low, shift, shifted });

impl Cia {
    fn flag(&mut self, bits: u8) {
        self.icr |= bits;
        if self.icr & self.imr != 0 {
            self.irq = true;
        }
    }
    /// The FLAG line's fallen.
    pub fn flag_line(&mut self) {
        self.flag(16);
    }
    /// A byte's come in on the serial line.
    pub fn serial_in(&mut self, v: u8) {
        if self.cra & 0x40 == 0 {
            self.sdr = v;
            self.flag(8);
        }
    }

    /// The lines something outside works: a bit's taken, and a timer that counts them counts, as CNT goes up.
    fn lines(&mut self, cnt: bool, sp: bool) {
        let up = cnt && self.cnt_low;
        self.cnt_low = !cnt;
        if !up {
            return;
        }
        if self.cra & 0x40 == 0 {
            self.shift = self.shift << 1 | sp as u8;
            self.shifted += 1;
            if self.shifted == 8 {
                self.shifted = 0;
                self.serial_in(self.shift);
            }
        }
        let a_out = self.cra & 0x21 == 0x21 && {
            let out = self.ta == 0;
            if out {
                self.ta = self.la;
                self.underflow_a();
            } else {
                self.ta -= 1;
            }
            out
        };
        if self.crb & 0x61 == 0x21 || a_out && self.crb & 0x41 == 0x41 {
            self.count_b();
        }
    }

    #[inline]
    pub fn tick(&mut self) {
        self.pulse = 0;
        let mut a_out = false;
        if self.cra & 0x21 == 1 {
            if self.wait[0] > 0 {
                self.wait[0] -= 1;
            } else if self.ta == 0 {
                self.ta = self.la;
                a_out = true;
                self.underflow_a();
            } else {
                self.ta -= 1;
            }
        }
        if self.crb & 1 != 0 {
            let count = match self.crb >> 5 & 3 {
                0 => {
                    if self.wait[1] > 0 {
                        self.wait[1] -= 1;
                        false
                    } else {
                        true
                    }
                }
                // (These are for CNT's pulses, which are counted as they come.)
                1 => false,
                2 => a_out,
                _ => a_out && !self.cnt_low,
            };
            if count {
                self.count_b();
            }
        }
    }
    fn count_b(&mut self) {
        if self.tb > 0 {
            self.tb -= 1;
            return;
        }
        self.tb = self.lb;
        self.toggle ^= 2;
        self.pulse |= 2;
        if self.crb & 8 != 0 {
            self.crb &= !1;
        }
        self.flag(2);
    }
    fn underflow_a(&mut self) {
        self.toggle ^= 1;
        self.pulse |= 1;
        if self.cra & 8 != 0 {
            self.cra &= !1;
        }
        if self.cra & 0x40 != 0 && self.sending > 0 {
            self.sending -= 1;
            if self.sending == 0 {
                self.flag(8);
                if self.sdr_full {
                    self.sdr_full = false;
                    self.sending = 16;
                }
            }
        }
        self.flag(1);
    }

    pub fn tod_tick(&mut self) {
        if self.tod_stopped {
            return;
        }
        // (It carries a digit at a time, and the alarm sees it half way: with the bottom three digits 0 already,
        // and the top three as they were.)
        if self.tod & 0xFFF == 0xFFF {
            self.tod &= 0xFF_F000;
            self.check_alarm();
            self.tod |= 0xFFF;
        }
        self.tod = self.tod + 1 & 0xFF_FFFF;
        self.check_alarm();
    }
    /// It goes off when it becomes the time, not all the while it is.
    fn check_alarm(&mut self) {
        let now = self.tod == self.alarm;
        if now && !self.ringing {
            self.flag(4);
        }
        self.ringing = now;
    }

    pub fn read(&mut self, r: u32) -> u8 {
        match r {
            8 => {
                let v = if self.latched { self.tod_latch } else { self.tod };
                self.latched = false;
                v as u8
            }
            0xA => {
                if !self.latched {
                    self.latched = true;
                    self.tod_latch = self.tod;
                }
                (self.tod_latch >> 16) as u8
            }
            0xD => {
                let v = self.icr | (self.irq as u8) << 7;
                self.icr = 0;
                self.irq = false;
                v
            }
            _ => self.peek(r),
        }
    }
    /// As it'd be read, without the reading changing anything.
    pub fn peek(&self, r: u32) -> u8 {
        let tod = if self.latched { self.tod_latch } else { self.tod };
        match r {
            0 => self.pra,
            1 => self.prb,
            2 => self.ddra,
            3 => self.ddrb,
            4 => self.ta as u8,
            5 => (self.ta >> 8) as u8,
            6 => self.tb as u8,
            7 => (self.tb >> 8) as u8,
            8 => tod as u8,
            9 => (tod >> 8) as u8,
            0xA => (tod >> 16) as u8,
            0xC => self.sdr,
            0xD => self.icr | (self.irq as u8) << 7,
            0xE => self.cra,
            0xF => self.crb,
            _ => 0xFF,
        }
    }
    /// Port B with the timers' outputs on it, if they're wanted.
    pub fn port_b_out(&self) -> u8 {
        let mut v = self.prb;
        for (cr, bit, i) in [(self.cra, 0x40u8, 1u8), (self.crb, 0x80, 2)] {
            if cr & 2 != 0 {
                let on = if cr & 4 != 0 { self.toggle & i != 0 } else { self.pulse & i != 0 };
                v = v & !bit | if on { bit } else { 0 };
            }
        }
        v
    }

    pub fn write(&mut self, r: u32, v: u8) {
        match r {
            0 => self.pra = v,
            1 => self.prb = v,
            2 => self.ddra = v,
            3 => self.ddrb = v,
            4 => self.la = self.la & 0xFF00 | v as u16,
            5 => {
                self.la = self.la & 0xFF | (v as u16) << 8;
                if self.cra & 1 == 0 || self.cra & 8 != 0 {
                    self.ta = self.la;
                }
                // One-shot: this starts it.
                if self.cra & 8 != 0 {
                    self.cra |= 1;
                    self.wait[0] = 2;
                    self.toggle |= 1;
                }
            }
            6 => self.lb = self.lb & 0xFF00 | v as u16,
            7 => {
                self.lb = self.lb & 0xFF | (v as u16) << 8;
                if self.crb & 1 == 0 || self.crb & 8 != 0 {
                    self.tb = self.lb;
                }
                if self.crb & 8 != 0 {
                    self.crb |= 1;
                    self.wait[1] = 2;
                    self.toggle |= 2;
                }
            }
            8..=0xA => {
                let sh = (r - 8) * 8;
                let which = if self.crb & 0x80 != 0 { &mut self.alarm } else { &mut self.tod };
                *which = *which & !(0xFF << sh) | (v as u32) << sh;
                if self.crb & 0x80 == 0 {
                    // Writing the top stops it, until the bottom's written.
                    match r {
                        0xA => self.tod_stopped = true,
                        8 => self.tod_stopped = false,
                        _ => {}
                    }
                }
                self.check_alarm();
            }
            0xC => {
                self.sdr = v;
                if self.cra & 0x40 != 0 {
                    if self.sending == 0 { self.sending = 16 } else { self.sdr_full = true }
                }
            }
            0xD => {
                if v & 0x80 != 0 { self.imr |= v & 0x1F } else { self.imr &= !v }
                if self.icr & self.imr != 0 {
                    self.irq = true;
                }
            }
            0xE => {
                if v & 1 != 0 && self.cra & 1 == 0 {
                    self.wait[0] = 2;
                    self.toggle |= 1;
                }
                if v & 0x10 != 0 {
                    self.ta = self.la;
                    self.wait[0] = 2;
                }
                if (v ^ self.cra) & 0x40 != 0 {
                    (self.sending, self.shifted) = (0, 0);
                    self.sdr_full = false;
                }
                self.cra = v & !0x10;
            }
            0xF => {
                if v & 1 != 0 && self.crb & 1 == 0 {
                    self.wait[1] = 2;
                    self.toggle |= 2;
                }
                if v & 0x10 != 0 {
                    self.tb = self.lb;
                    self.wait[1] = 2;
                }
                self.crb = v & !0x10;
            }
            _ => {}
        }
    }
    pub fn reset(&mut self) {
        let tod = self.tod;
        *self = Cia { la: 0xFFFF, lb: 0xFFFF, ta: 0xFFFF, tb: 0xFFFF, pra: 0xFF, prb: 0xFF, alarm: 0xFF_FFFF, tod, ..Default::default() };
        // (With nothing driving them, the lines are high.)
    }
}

impl Board {
    /// One pulse of the E clock.
    #[inline]
    pub(crate) fn cia_tick(&mut self) {
        self.cia[0].tick();
        self.cia[1].tick();
        self.cia_lines();
        if self.keyboard.busy() {
            self.keyboard_tick();
        }
        self.ide_tick();
    }
    #[inline]
    pub(crate) fn cia_lines(&mut self) {
        if self.cia[0].irq {
            self.request(3);
        }
        if self.cia[1].irq {
            self.request(13);
        }
    }
    /// The end of a line: one of them counts those.
    pub(crate) fn cia_line(&mut self) {
        self.cia[1].tod_tick();
    }

    pub(crate) fn cia_read(&mut self, n: usize, r: u32) -> u8 {
        match (n, r) {
            (0, 0) => {
                let c = &self.cia[0];
                let input = self.drives_status() | self.fire_buttons();
                c.pra & c.ddra | input & !c.ddra
            }
            (0, 1) => {
                let c = &self.cia[0];
                c.prb & c.ddrb | !c.ddrb
            }
            (1, 0) => {
                let c = &self.cia[1];
                // The printer's on, has paper, and isn't busy. Nobody's on the serial line.
                let input = 0xF8 | if self.printer_on { 4 } else { 7 };
                c.pra & c.ddra | input & !c.ddra
            }
            (1, 1) => {
                let c = &self.cia[1];
                c.port_b_out() & c.ddrb | !c.ddrb
            }
            _ => {
                let v = self.cia[n].read(r);
                if r == 13 {
                    self.cia_acknowledged();
                }
                v
            }
        }
    }
    pub(crate) fn cia_write(&mut self, n: usize, r: u32, v: u8) {
        let before = self.cia[0].cra;
        self.cia[n].write(r, v);
        match (n, r) {
            (0, 0 | 2) => {
                let c = &self.cia[0];
                let out = c.pra | !c.ddra;
                self.set_overlay(out & 1 != 0);
                self.led = out & 2 == 0;
                self.pad_clock(out);
            }
            (0, 1) => self.print(v),
            (1, 0 | 2) => {
                // (Two of the printer's lines are also this one's serial line.)
                let c = &mut self.cia[1];
                let out = c.pra | !c.ddra;
                c.lines(out & 2 != 0, out & 1 != 0);
                self.cia_lines();
            }
            (0, 0xE) => {
                // The keyboard's told that its byte's been taken by its line being held down.
                if (before ^ v) & 0x40 != 0 {
                    self.keyboard.handshake(v & 0x40 != 0, self.now);
                }
            }
            (1, 1 | 3) => {
                let c = &self.cia[1];
                self.drives_control(c.prb | !c.ddrb);
            }
            _ => {}
        }
        self.cia_lines();
    }

    /// Something on the printer port, with its strobe.
    fn print(&mut self, v: u8) {
        if self.printer_on {
            self.printed.push(v);
            self.printed_total += 1;
            // And the printer says thank you.
            self.cia[0].flag_line();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reading a register gives what looking at it does, whatever else it does.
    #[test]
    fn reads_what_is_there() {
        let mut c = Cia::default();
        for r in [0, 1, 2, 3, 0xC] {
            c.write(r, 0x51 + r as u8);
        }
        (c.ta, c.tb, c.tod) = (0x1234, 0x5678, 0x9A_BCDE);
        for r in (0..16).filter(|r| *r != 0xB) {
            let want = c.peek(r);
            assert_eq!(c.read(r), want, "register {r}");
        }
        assert_eq!((c.read(5), c.read(7)), (0x12, 0x56));
    }

    /// Both timers count down, all sixteen bits of them.
    #[test]
    fn timers_count() {
        let mut c = Cia::default();
        for (lo, hi, cr) in [(4, 5, 0xE), (6, 7, 0xF)] {
            c.write(lo, 0);
            c.write(hi, 3);
            c.write(cr, 1);
        }
        for _ in 0..0x190 {
            c.tick();
        }
        for hi in [5, 7] {
            assert_eq!(c.read(hi), 1);
        }
    }
}
