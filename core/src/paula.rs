//! Paula: four channels of sound, the disk controller, interrupts, the
//! serial port and the potentiometers.

use crate::agnus::DMA_DSK;
use crate::board::Board;
use crate::state::{State, Sync};
use crate::sync_fields;
use std::collections::VecDeque;

#[derive(Clone, Copy, Default)]
pub struct Channel {
    pub location: u32,
    pub pointer: u32,
    pub length: u16,
    pub period: u16,
    pub volume: u16,
    left: u16,
    data: u16,
    buffer: u16,
    /// 0 idle, 1 waiting for the first word, 5 for the second, 2 and 3 playing the two bytes.
    pub state: u8,
    /// When the byte that's playing ends.
    ends: u64,
    /// Wants a word; wants one from the beginning.
    asking: bool,
    /// And that's the last: after it, the pointer goes back to the start.
    reload: bool,
    interrupt_next: bool,
    pub output: i32,
    odd: bool,
}
sync_fields!(Channel { location, pointer, length, period, volume, left, data, buffer, state, ends, asking, reload, interrupt_next, output, odd });

pub struct Paula {
    pub intena: u16,
    pub intreq: u16,
    /// Levels on their way to the processor, the newest at the bottom.
    pub ipl: u32,
    level: u8,
    pub adkcon: u16,
    pub channels: [Channel; 4],
    next_audio: u64,

    // Sound out.
    pub rate: f64,
    step: u64,
    next_sample: u64,
    last: u64,
    sum: [i64; 4],
    pub output: Vec<f32>,
    pub wanted: bool,
    /// How far apart left and right are, from 0 to 1.
    pub separation: f32,
    /// The A1200 has less of a filter than those before it.
    pub fixed_filter: bool,
    /// 0 as the machine says, 1 never, 2 always.
    pub filter: u8,
    pub muted: u8,
    rc: [f32; 2],
    led: [[f32; 4]; 2],
    /// Each channel's recent output, for showing.
    pub scope: [VecDeque<i8>; 4],

    // Disk.
    pub dskpt: u32,
    pub dsklen: u16,
    pub dsksync: u16,
    dskbytr: u8,
    pub(crate) byte_ready: bool,
    synced_at: u64,
    pub disk: DiskDma,
    fifo: VecDeque<u16>,
    shift: u32,
    bits: u8,
    next_byte: u64,
    finish_at: u64,

    // Serial.
    pub serper: u16,
    pub serial_out: Vec<u8>,
    pub serial_in: VecDeque<u8>,
    serdat: u16,
    serial_done: u64,
    received: u16,
    pub potgo: u16,
    pot_from: u64,
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum DiskDma {
    #[default]
    Off,
    /// Told once: it has to be twice.
    Primed,
    Waiting,
    Reading,
    Writing,
}
const DISK_DMAS: [DiskDma; 5] = [DiskDma::Off, DiskDma::Primed, DiskDma::Waiting, DiskDma::Reading, DiskDma::Writing];
impl Sync for DiskDma {
    fn sync(&mut self, s: &mut State) {
        let mut v = *self as u8;
        v.sync(s);
        *self = DISK_DMAS[v as usize % 5];
    }
}

/// Colour clocks for a byte to go under the head.
pub const DISK_BYTE: u64 = 56;

impl Default for Paula {
    fn default() -> Self {
        let mut p = Paula {
            intena: 0, intreq: 0, ipl: 0, level: 0, adkcon: 0, channels: Default::default(), next_audio: u64::MAX, rate: 48000.0, step: 0, next_sample: 0, last: 0, sum: [0; 4], output: vec![], wanted: true, separation: 0.7,
            fixed_filter: true, filter: 0, muted: 0, rc: [0.0; 2], led: [[0.0; 4]; 2], scope: Default::default(), dskpt: 0, dsklen: 0, dsksync: 0x4489, dskbytr: 0, byte_ready: false, synced_at: 0, disk: DiskDma::Off, fifo: VecDeque::new(),
            shift: 0, bits: 0, next_byte: 0, finish_at: u64::MAX, serper: 0, serial_out: vec![], serial_in: VecDeque::new(), serdat: 0, serial_done: u64::MAX, received: 0x3000, potgo: 0, pot_from: 0,
        };
        p.set_rate(48000.0, 3_546_895.0);
        p
    }
}

impl Sync for Paula {
    fn sync(&mut self, s: &mut State) {
        self.intena.sync(s);
        self.intreq.sync(s);
        self.ipl.sync(s);
        self.level.sync(s);
        self.adkcon.sync(s);
        self.channels.sync(s);
        self.next_audio.sync(s);
        self.dskpt.sync(s);
        self.dsklen.sync(s);
        self.dsksync.sync(s);
        self.dskbytr.sync(s);
        self.byte_ready.sync(s);
        self.synced_at.sync(s);
        self.disk.sync(s);
        s.deque(&mut self.fifo, 16);
        self.shift.sync(s);
        self.bits.sync(s);
        self.next_byte.sync(s);
        self.finish_at.sync(s);
        self.serper.sync(s);
        s.deque(&mut self.serial_in, 1 << 20);
        self.serdat.sync(s);
        self.serial_done.sync(s);
        self.received.sync(s);
        self.potgo.sync(s);
        self.pot_from.sync(s);
    }
}

impl Paula {
    pub fn set_rate(&mut self, rate: f64, clock: f64) {
        self.rate = rate;
        self.step = (clock / rate * 65536.0) as u64;
    }
    pub fn reset(&mut self) {
        let keep = std::mem::take(self);
        *self = Paula {
            rate: keep.rate, step: keep.step, next_sample: keep.next_sample, last: keep.last, output: keep.output, wanted: keep.wanted, separation: keep.separation, fixed_filter: keep.fixed_filter, filter: keep.filter, muted: keep.muted,
            next_byte: keep.next_byte, serial_out: keep.serial_out, ..Default::default()
        };
    }
    /// After time's jumped: the sound picks up from here.
    pub fn resume(&mut self, now: u64) {
        self.last = now;
        self.next_sample = now << 16;
        self.sum = [0; 4];
        self.output.clear();
    }
    fn update_level(&mut self) {
        let p = if self.intena & 0x4000 != 0 { self.intena & self.intreq & 0x3FFF } else { 0 };
        self.level = match p {
            0 => 0,
            p if p & 0x2000 != 0 => 6,
            p if p & 0x1800 != 0 => 5,
            p if p & 0x780 != 0 => 4,
            p if p & 0x70 != 0 => 3,
            p if p & 8 != 0 => 2,
            _ => 1,
        };
    }
    #[inline]
    pub fn interrupt_level(&self) -> u8 {
        (self.ipl >> 24) as u8
    }
    fn replan(&mut self) {
        self.next_audio = self.channels.iter().filter(|c| c.state & 2 != 0).map(|c| c.ends).min().unwrap_or(u64::MAX);
    }
    /// Adds up what's been playing until now.
    #[inline]
    fn gather(&mut self, now: u64) {
        let n = now.saturating_sub(self.last) as i64;
        self.last = now;
        for i in 0..4 {
            self.sum[i] += self.channels[i].output as i64 * n;
        }
    }

    #[inline(never)]
    fn sample(&mut self, now: u64, led: bool) {
        self.gather(now);
        let n = self.step as f32 / 65536.0;
        let mut v = [0.0f32; 4];
        for i in 0..4 {
            v[i] = if self.muted >> i & 1 != 0 { 0.0 } else { self.sum[i] as f32 / n / (128.0 * 64.0) };
            self.sum[i] = 0;
            if self.scope[i].len() >= 1024 {
                self.scope[i].pop_front();
            }
            self.scope[i].push_back((self.channels[i].output / 64) as i8);
        }
        let (l, r) = (v[0] + v[3], v[1] + v[2]);
        let k = (1.0 - self.separation) / 2.0;
        let mut out = [l * (1.0 - k) + r * k, r * (1.0 - k) + l * k];
        let dt = 1.0 / self.rate as f32;
        if self.fixed_filter {
            // 360 ohms and a tenth of a microfarad.
            let a = dt / (dt + 1.0 / (std::f32::consts::TAU * 4420.0));
            for i in 0..2 {
                self.rc[i] += a * (out[i] - self.rc[i]);
                out[i] = self.rc[i];
            }
        }
        if self.filter == 2 || self.filter == 0 && led {
            // The power light's filter: 12 dB an octave from 3.3 kHz.
            let w = std::f32::consts::TAU * 3091.0 * dt;
            let (sin, cos) = w.sin_cos();
            let alpha = sin / (2.0 * 0.66);
            let a0 = 1.0 + alpha;
            let b1 = (1.0 - cos) / a0;
            let (b0, a1, a2) = (b1 / 2.0, -2.0 * cos / a0, (1.0 - alpha) / a0);
            for i in 0..2 {
                let [x1, x2, y1, y2] = self.led[i];
                let y = b0 * out[i] + b1 * x1 + b0 * x2 - a1 * y1 - a2 * y2;
                self.led[i] = [out[i], x1, y, y1];
                out[i] = y;
            }
        } else {
            self.led = [[out[0]; 4], [out[1]; 4]];
        }
        if self.wanted && self.output.len() < 1 << 18 {
            self.output.extend(out.map(|v| v * 0.5));
        }
    }
}

impl Board {
    /// Sets a bit of INTREQ.
    #[inline]
    pub fn request(&mut self, bit: u8) {
        if self.paula.intreq & 1 << bit == 0 {
            self.paula.intreq |= 1 << bit;
            self.paula.update_level();
        }
    }
    pub(crate) fn intreq_write(&mut self, v: u16) {
        let p = &mut self.paula;
        if v & 0x8000 != 0 { p.intreq |= v & 0x7FFF } else { p.intreq &= !v }
        // Lines that are still down set theirs again.
        self.cia_lines();
        self.other_lines();
        self.paula.update_level();
    }
    pub(crate) fn intena_write(&mut self, v: u16) {
        let p = &mut self.paula;
        if v & 0x8000 != 0 { p.intena |= v & 0x7FFF } else { p.intena &= !v }
        p.update_level();
    }

    #[inline]
    pub(crate) fn paula_tick(&mut self) {
        let p = &mut self.paula;
        p.ipl = p.ipl << 8 | p.level as u32;
        if self.now >= self.next_e {
            self.next_e += 5;
            self.cia_tick();
        }
        let p = &mut self.paula;
        if self.now >= p.next_audio {
            self.audio_events();
        }
        let p = &mut self.paula;
        if self.now << 16 >= p.next_sample {
            p.next_sample += p.step;
            let led = self.led;
            p.sample(self.now, led);
        }
        if self.now >= p.next_byte {
            p.next_byte += DISK_BYTE;
            self.disk_byte();
        }
    }

    // MARK: Sound

    fn audio_events(&mut self) {
        self.paula.gather(self.now);
        for i in 0..4 {
            let c = &self.paula.channels[i];
            if c.state & 2 != 0 && self.now >= c.ends {
                self.audio_period(i);
            }
        }
        self.paula.replan();
    }
    fn period_of(&self, i: usize) -> u64 {
        match self.paula.channels[i].period {
            0 => 65536,
            // (It can't go faster than this and not trip over itself.)
            p => p.max(16) as u64,
        }
    }
    /// Whether a channel's only there to change the next one: its volume, its period.
    fn attached(&self, i: usize) -> (bool, bool) {
        (self.paula.adkcon >> i & 1 != 0, self.paula.adkcon >> (i + 4) & 1 != 0)
    }

    /// A byte's been played for long enough.
    fn audio_period(&mut self, i: usize) {
        let dma = self.agnus.on(1 << i);
        let period = self.period_of(i);
        let pending = self.paula.intreq >> (7 + i) & 1 != 0;
        let c = &mut self.paula.channels[i];
        c.ends += period;
        if c.state == 2 {
            c.state = 3;
            self.audio_output(i);
            return;
        }
        if !dma && pending {
            c.state = 0;
            // (The last byte stays on its output.)
            return;
        }
        c.state = 2;
        c.buffer = c.data;
        if dma {
            c.ask();
        }
        let tell = c.interrupt_next || !dma;
        c.interrupt_next = false;
        if tell {
            self.request(7 + i as u8);
        }
        self.audio_modulate(i);
        self.audio_output(i);
    }
    fn audio_modulate(&mut self, i: usize) {
        let (volume, period) = self.attached(i);
        if !volume && !period {
            return;
        }
        let c = &mut self.paula.channels[i];
        let v = c.buffer;
        let first = !c.odd;
        c.odd = !c.odd && volume && period;
        if i < 3 {
            let next = &mut self.paula.channels[i + 1];
            if volume && (first || !period) { next.volume = v & 0x7F } else { next.period = v }
        }
    }
    fn audio_output(&mut self, i: usize) {
        let (v, p) = self.attached(i);
        let c = &mut self.paula.channels[i];
        let byte = if c.state == 3 { c.buffer as i8 } else { (c.buffer >> 8) as i8 };
        c.output = if v || p { 0 } else { byte as i32 * (c.volume & 0x7F).min(64) as i32 };
    }

    /// Its turn on the bus.
    pub(crate) fn audio_slot(&mut self, i: usize) -> bool {
        if !self.agnus.on(1 << i) || !self.paula.channels[i].asking {
            return false;
        }
        let c = &mut self.paula.channels[i];
        c.asking = false;
        let at = c.pointer;
        c.pointer = if c.reload { c.location } else { at.wrapping_add(2) & self.chip_mask };
        let v = self.chip16(at);
        self.data_bus = v;
        self.audio_data(i, v);
        true
    }

    /// A word for a channel, from memory or from a program.
    pub(crate) fn audio_data(&mut self, i: usize, v: u16) {
        self.paula.gather(self.now);
        let dma = self.agnus.on(1 << i);
        let period = self.period_of(i);
        let pending = self.paula.intreq >> (7 + i) & 1 != 0;
        let now = self.now;
        let c = &mut self.paula.channels[i];
        c.data = v;
        match c.state {
            0 if !dma && !pending => {
                c.state = 2;
                c.buffer = v;
                c.ends = now + period;
                self.request(7 + i as u8);
                self.audio_modulate(i);
                self.audio_output(i);
            }
            1 if dma => {
                // The first word's only for show: now it starts from the beginning.
                c.state = 5;
                c.ask();
                if c.left != 1 {
                    c.left = c.left.wrapping_sub(1);
                }
                self.request(7 + i as u8);
            }
            5 if dma => {
                c.state = 2;
                c.ends = now + period;
                c.buffer = v;
                c.ask();
                self.audio_modulate(i);
                self.audio_output(i);
            }
            2 | 3 if dma => self.audio_count(i),
            _ => {}
        }
        self.paula.replan();
    }
    fn audio_count(&mut self, i: usize) {
        let c = &mut self.paula.channels[i];
        if c.left == 1 {
            c.left = c.length;
            c.interrupt_next = true;
        } else {
            c.left = c.left.wrapping_sub(1);
        }
    }
    /// DMA's been turned on or off for some channels.
    pub(crate) fn audio_dma(&mut self) {
        for i in 0..4 {
            let on = self.agnus.on(1 << i);
            let c = &mut self.paula.channels[i];
            match (on, c.state) {
                (true, 0) => {
                    c.state = 1;
                    c.left = c.length;
                    c.pointer = c.location;
                    c.asking = true;
                    c.reload = true;
                    c.interrupt_next = false;
                    c.odd = false;
                }
                (false, 1 | 5) => c.state = 0,
                (false, _) => c.asking = false,
                _ => {}
            }
        }
        self.paula.replan();
    }

    // MARK: Disk

    pub(crate) fn dsklen_write(&mut self, v: u16) {
        let p = &mut self.paula;
        let was = std::mem::replace(&mut p.dsklen, v);
        if v & 0x8000 == 0 {
            p.disk = DiskDma::Off;
            p.fifo.clear();
            p.finish_at = u64::MAX;
            return;
        }
        if was & 0x8000 == 0 {
            p.disk = DiskDma::Primed;
            return;
        }
        if matches!(p.disk, DiskDma::Primed) {
            p.fifo.clear();
            if v & 0x3FFF == 0 {
                p.disk = DiskDma::Off;
                self.request(1);
                return;
            }
            p.disk = if v & 0x4000 != 0 {
                DiskDma::Writing
            } else if p.adkcon & 0x400 != 0 {
                DiskDma::Waiting
            } else {
                DiskDma::Reading
            };
            p.finish_at = u64::MAX;
            self.disk_transfers += 1;
            if self.fast_floppies() {
                self.disk_at_once();
            }
        }
    }

    /// Whether the controller has a word to move now.
    pub(crate) fn disk_slot(&mut self) -> bool {
        let p = &mut self.paula;
        match p.disk {
            DiskDma::Reading if !p.fifo.is_empty() && p.dsklen & 0x3FFF != 0 => {
                let v = p.fifo.pop_front().unwrap();
                let at = p.dskpt;
                p.dskpt = at.wrapping_add(2) & self.chip_mask;
                p.dsklen -= 1;
                let done = p.dsklen & 0x3FFF == 0;
                if done {
                    p.disk = DiskDma::Off;
                    p.fifo.clear();
                }
                self.data_bus = v;
                self.dma_write(at, v);
                if done {
                    self.request(1);
                }
                true
            }
            DiskDma::Writing if p.fifo.len() < 3 && p.dsklen & 0x3FFF != 0 => {
                let at = p.dskpt;
                p.dskpt = at.wrapping_add(2) & self.chip_mask;
                p.dsklen -= 1;
                let v = self.chip16(at);
                self.data_bus = v;
                self.paula.fifo.push_back(v);
                true
            }
            _ => false,
        }
    }

    /// All of it now, for those who can't wait.
    fn disk_at_once(&mut self) {
        if self.paula.disk == DiskDma::Writing {
            while self.paula.dsklen & 0x3FFF != 0 || !self.paula.fifo.is_empty() {
                while self.disk_slot() {}
                self.disk_byte();
                if self.paula.disk == DiskDma::Off {
                    break;
                }
            }
            return;
        }
        let was = self.paula.intreq;
        for _ in 0..400_000 {
            self.disk_byte();
            while self.disk_slot() {}
            if self.paula.disk == DiskDma::Off {
                break;
            }
        }
        if self.paula.disk == DiskDma::Off {
            // The interrupt comes when a program could have got ready for it.
            self.paula.intreq = self.paula.intreq & !2 | was & 2;
            self.paula.update_level();
            self.paula.finish_at = self.now + 900;
        }
    }

    /// Eight more bits go under the head.
    #[inline]
    fn disk_byte(&mut self) {
        if self.now >= self.paula.finish_at {
            self.paula.finish_at = u64::MAX;
            self.request(1);
        }
        if self.now >= self.paula.serial_done {
            self.serial_sent();
        }
        if !self.floppies.any_turning() {
            return;
        }
        if self.paula.disk == DiskDma::Writing && self.agnus.on(DMA_DSK) {
            let p = &mut self.paula;
            if p.bits & 8 == 0 {
                match p.fifo.pop_front() {
                    Some(v) => p.shift = v as u32,
                    None => {
                        if p.dsklen & 0x3FFF == 0 {
                            p.disk = DiskDma::Off;
                            p.bits = 0;
                            self.request(1);
                        }
                        self.floppies.turn(1);
                        return;
                    }
                }
            }
            let v = if p.bits & 8 == 0 { (p.shift >> 8) as u8 } else { p.shift as u8 };
            p.bits ^= 8;
            self.floppies.write_byte(v);
            return;
        }
        let (v, index) = self.floppies.read_byte();
        if index {
            self.cia[1].flag_line();
            self.cia_lines();
        }
        let Some(v) = v else { return };
        let p = &mut self.paula;
        let word_sync = p.adkcon & 0x400 != 0;
        let mut found = false;
        for i in (0..8).rev() {
            p.shift = p.shift << 1 | (v >> i & 1) as u32;
            p.bits += 1;
            if p.bits & 7 == 0 {
                p.dskbytr = p.shift as u8;
                p.byte_ready = true;
            }
            let whole = p.bits == 16;
            if whole {
                p.bits = 0;
                if p.disk == DiskDma::Reading && self.agnus.dmacon & (DMA_DSK | 0x200) == DMA_DSK | 0x200 {
                    if p.fifo.len() >= 3 {
                        p.fifo.pop_front();
                    }
                    p.fifo.push_back(p.shift as u16);
                }
            }
            if p.shift as u16 == p.dsksync {
                found = true;
                p.synced_at = self.now;
                if word_sync {
                    p.bits = 0;
                    if p.disk == DiskDma::Waiting {
                        p.disk = DiskDma::Reading;
                    }
                }
            }
        }
        if found {
            self.request(12);
        }
    }
    pub fn disk_writing(&self) -> bool {
        self.agnus.on(DMA_DSK) && matches!(self.paula.disk, DiskDma::Writing)
    }
    pub(crate) fn dskbytr(&self) -> u16 {
        let on = self.agnus.on(DMA_DSK) && self.paula.disk != DiskDma::Off;
        let p = &self.paula;
        (p.byte_ready as u16) << 15 | (on as u16) << 14 | (p.dsklen >> 1 & 0x2000) | ((p.synced_at + DISK_BYTE > self.now && p.synced_at > 0) as u16) << 12 | p.dskbytr as u16
    }

    // MARK: The serial port

    pub(crate) fn serdat_write(&mut self, v: u16) {
        self.paula.serdat = v;
        let bits = 10 * ((self.paula.serper & 0x7FFF) as u64 + 1);
        self.paula.serial_done = self.now + bits;
        self.paula.intreq &= !1;
        self.paula.update_level();
    }
    fn serial_sent(&mut self) {
        let p = &mut self.paula;
        p.serial_done = u64::MAX;
        if p.serial_out.len() < 1 << 20 {
            p.serial_out.push(p.serdat as u8);
        }
        self.request(0);
    }
    pub(crate) fn serdatr(&self) -> u16 {
        let p = &self.paula;
        let empty = p.serial_done == u64::MAX;
        (p.intreq >> 11 & 1) << 14 | (empty as u16) << 13 | (empty as u16) << 12 | 1 << 11 | 0x100 | p.received & 0xFF
    }

    pub(crate) fn potgo_write(&mut self, v: u16) {
        self.paula.potgo = v;
        if v & 1 != 0 {
            self.paula.pot_from = self.now;
        }
    }
    /// How far a counter's got: one a line until the capacitor's charged.
    pub(crate) fn pot(&self, position: [u8; 2]) -> u16 {
        let lines = ((self.now - self.paula.pot_from) / 227).saturating_sub(7).min(255) as u8;
        (position[1].min(lines) as u16) << 8 | position[0].min(lines) as u16
    }
}

impl Channel {
    fn ask(&mut self) {
        self.asking = true;
        self.reload = self.left == 1;
    }
}
