//! An Amiga: the processor, the board, and which model it is.

use crate::agnus::Chipset;
use crate::akiko::Akiko;
use crate::board::{Board, Ram};
use crate::cpu::{self, Cpu};
use crate::expansion::{Card, Clock, Gayle};
use crate::floppy::Disc;
use crate::hd::HardDisc;
use crate::ide::Ide;
use crate::state::{State, Sync};
use std::sync::Arc;

/// Colour clocks a second.
pub const PAL: f64 = 3_546_895.0;
pub const NTSC: f64 = 3_579_545.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub model: &'static str,
    pub chipset: Chipset,
    pub cpu: cpu::Model,
    pub mhz: f64,
    pub fpu: bool,
    pub ntsc: bool,
    /// Kilobytes of each sort of memory: chip, the A500's trapdoor, Zorro II, and what only 32-bit processors can get to.
    pub chip: usize,
    pub slow: usize,
    pub fast: usize,
    /// On an accelerator or the motherboard, and in Zorro III slots.
    pub fast32: usize,
    pub zorro3: usize,
    /// For each floppy drive: 0 not there, 1 double density, 2 high.
    pub floppies: [u8; 4],
    pub clock: bool,
    /// Where hard discs go: the machine's own IDE, or a card.
    pub ide: Bus,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bus {
    /// On a card.
    Card,
    Gayle,
    A4000,
}

pub struct Model {
    pub name: &'static str,
    pub title: &'static str,
    pub year: u16,
    pub about: &'static str,
    /// The Kickstarts it was sold with, by their major versions.
    pub kickstarts: &'static [u16],
}
pub const MODELS: [Model; 10] = [
    Model { name: "a1000", title: "Amiga 1000", year: 1985, about: "The first. Its Kickstart came on a disk.", kickstarts: &[33, 34, 31] },
    Model { name: "a500", title: "Amiga 500", year: 1987, about: "The one everybody had, and what most games want.", kickstarts: &[34, 33, 37, 40] },
    Model { name: "a2000", title: "Amiga 2000", year: 1987, about: "An A500 with room for cards.", kickstarts: &[34, 37, 40, 33] },
    Model { name: "a3000", title: "Amiga 3000", year: 1990, about: "A 68030, and 32 bits throughout.", kickstarts: &[37, 40, 39, 36] },
    Model { name: "cdtv", title: "CDTV", year: 1991, about: "An A500 for under the television.", kickstarts: &[34] },
    Model { name: "a500plus", title: "Amiga 500 Plus", year: 1991, about: "The A500 with the new chips and Workbench 2.", kickstarts: &[37, 40, 34] },
    Model { name: "a600", title: "Amiga 600", year: 1992, about: "The smallest, with a hard disc inside.", kickstarts: &[37, 40] },
    Model { name: "a4000", title: "Amiga 4000", year: 1992, about: "A 68040 and AGA: the most powerful Commodore made.", kickstarts: &[40, 39] },
    Model { name: "a1200", title: "Amiga 1200", year: 1992, about: "AGA for everyone: 256 colours from 16.8 million.", kickstarts: &[40, 39] },
    Model { name: "cd32", title: "Amiga CD32", year: 1993, about: "An A1200 as a console.", kickstarts: &[40] },
];

impl Default for Config {
    fn default() -> Self {
        Config::model("a500").unwrap()
    }
}
impl Config {
    /// A machine as it came, more or less.
    pub fn model(name: &str) -> Option<Config> {
        let m = MODELS.iter().find(|m| m.name == name)?;
        let base = Config { model: m.name, chipset: Chipset::Ocs, cpu: cpu::Model::M68000, mhz: 7.09, fpu: false, ntsc: false, chip: 512, slow: 0, fast: 0, fast32: 0, zorro3: 0, floppies: [1, 0, 0, 0], clock: false, ide: Bus::Card };
        Some(match m.name {
            "a1000" => base,
            "a500" => Config { slow: 512, clock: true, ..base },
            "a2000" => Config { chipset: Chipset::EcsAgnus, chip: 1024, clock: true, ..base },
            "a500plus" => Config { chipset: Chipset::Ecs, chip: 1024, clock: true, ..base },
            "a600" => Config { chipset: Chipset::Ecs, chip: 1024, ide: Bus::Gayle, ..base },
            "a1200" => Config { chipset: Chipset::Aga, cpu: cpu::Model::M68EC020, mhz: 14.18, chip: 2048, ide: Bus::Gayle, ..base },
            "a3000" => Config { chipset: Chipset::Ecs, cpu: cpu::Model::M68030, mhz: 25.0, fpu: true, chip: 2048, fast32: 8192, clock: true, floppies: [2, 0, 0, 0], ..base },
            "a4000" => Config { chipset: Chipset::Aga, cpu: cpu::Model::M68040, mhz: 25.0, fpu: true, chip: 2048, fast32: 16384, clock: true, floppies: [2, 0, 0, 0], ide: Bus::A4000, ..base },
            "cdtv" => Config { chipset: Chipset::EcsAgnus, chip: 1024, clock: true, floppies: [1, 0, 0, 0], ..base },
            _ => Config { chipset: Chipset::Aga, cpu: cpu::Model::M68EC020, mhz: 14.18, chip: 2048, floppies: [0; 4], ..base },
        })
    }
    pub fn cck(&self) -> f64 {
        if self.ntsc { NTSC } else { PAL }
    }
    /// Whether its processor sees more than 16 megabytes.
    pub fn wide(&self) -> bool {
        matches!(self.cpu, cpu::Model::M68020 | cpu::Model::M68030 | cpu::Model::M68040 | cpu::Model::M68060)
    }
}

/// Why it stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stop {
    Time,
    Frame,
    Debugger,
}

pub struct Amiga {
    pub cpu: Cpu,
    pub board: Board,
    pub config: Config,
}

impl Amiga {
    pub fn new(config: Config, rom: Arc<Vec<u8>>, extended: Option<(Arc<Vec<u8>>, u32)>, hard: Vec<HardDisc>) -> Amiga {
        let c = &config;
        let mut b = Board::new(c.chipset);
        b.agnus.ntsc = c.ntsc;
        b.chip = Ram::new(c.chip.next_power_of_two().clamp(256, 2048) << 10);
        b.chip_mask = b.chip.len() as u32 - 1;
        b.slow = Ram::new(c.slow.min(1792) << 10);
        b.wide_address = c.wide();
        // A big machine's 32-bit memory's on the motherboard, up to 16M; an accelerator's is its own.
        if c.wide() {
            let big = matches!(c.model, "a3000" | "a4000");
            let on_board = if big { c.fast32.min(16384) } else { 0 };
            b.board_ram = Ram::new(on_board << 10);
            b.cpu_ram = Ram::new((c.fast32 - on_board).min(256 << 10) << 10);
            if big {
                b.ramsey = Some(if c.model == "a4000" { 0x0F } else { 0x0D });
            }
        }
        b.rom = rom;
        if let Some((e, at)) = extended {
            (b.extended, b.extended_at) = (e, at);
        }
        if c.fast > 0 {
            b.cards.push(Card::memory((c.fast.next_power_of_two().clamp(64, 8192) << 10) as u32, false));
        }
        if c.zorro3 > 0 && c.wide() {
            b.cards.push(Card::memory((c.zorro3.next_power_of_two().clamp(16384, 512 << 10) << 10) as u32, true));
        }
        if c.clock {
            b.clock = Some(Clock { rate: c.cck() as u32, ricoh: matches!(c.model, "a3000" | "a4000"), ..Default::default() });
        }
        match c.ide {
            Bus::Gayle => {
                b.gayle = Some(Gayle { id: if c.model == "a600" { 0xD0 } else { 0xD1 }, ..Default::default() });
                b.ide = Some(Ide::default());
            }
            Bus::A4000 => {
                b.ide_4000 = true;
                b.ide = Some(Ide::default());
            }
            Bus::Card => {}
        }
        let mut hard = hard.into_iter();
        if let Some(i) = &mut b.ide {
            for (slot, d) in i.discs.iter_mut().zip(hard.by_ref()) {
                *slot = Some(d);
            }
        }
        // Any more, or any at all without a port for them, go on a card.
        let rest: Vec<HardDisc> = hard.collect();
        if !rest.is_empty() {
            b.cards.push(Card::controller(crate::controller::rom()));
            b.controller = Some(crate::controller::Controller { discs: rest, ..Default::default() });
        }
        if c.model == "cd32" {
            b.akiko = Some(Akiko::default());
        }
        for (d, k) in b.floppies.drives.iter_mut().zip(c.floppies) {
            d.present = k > 0;
            d.high = k == 2;
        }
        // A stock 68000 goes at just twice the colour clock.
        let cck = c.cck();
        let clock = if (c.mhz - 7.09).abs() < 0.1 { cck * 2.0 } else if (c.mhz - 14.18).abs() < 0.1 { cck * 4.0 } else { c.mhz * 1e6 };
        b.set_speed(c.cpu, clock, cck);
        b.paula.set_rate(48000.0, cck);
        b.paula.fixed_filter = c.chipset != Chipset::Aga;
        let cpu = Cpu::new(c.cpu, c.fpu);
        let mut a = Amiga { cpu, board: b, config };
        a.power_cycle();
        a
    }

    pub fn power_cycle(&mut self) {
        for r in self.board.memories() {
            r.data.fill(0);
            r.dirty.fill(true);
        }
        for d in 0..8 {
            (self.cpu.d[d], self.cpu.a[d]) = (0, 0);
        }
        let k = &mut self.board.keyboard;
        k.reset();
        self.reset();
    }
    /// Ctrl and both Amiga keys.
    pub fn reset(&mut self) {
        self.board.reset_chips();
        self.cpu.reset(&mut self.board);
    }
    /// What the time was, in seconds since 1970, when it was switched on.
    pub fn set_epoch(&mut self, t: i64) {
        if let Some(c) = &mut self.board.clock {
            c.epoch = t;
        }
    }

    #[inline]
    pub fn step(&mut self) {
        self.cpu.step(&mut self.board);
        if self.board.reset_line {
            self.board.reset_line = false;
            self.board.reset_chips();
        }
    }
    /// Runs until a time, or a frame's been finished.
    pub fn run(&mut self, target: u64, frame: bool) -> Stop {
        let n = self.board.agnus.frame;
        while self.board.now < target {
            self.step();
            if self.board.agnus.frame != n && frame {
                return Stop::Frame;
            }
        }
        Stop::Time
    }
    pub fn seconds(&self) -> f64 {
        self.board.now as f64 / self.config.cck()
    }

    pub fn insert(&mut self, drive: usize, d: Option<Arc<Disc>>) {
        if let Some(x) = self.board.floppies.drives.get_mut(drive) {
            x.insert(d);
        }
    }
    pub fn hard_discs(&self) -> Vec<&HardDisc> {
        self.board.ide.iter().flat_map(|i| i.discs.iter().flatten()).chain(self.board.controller.iter().flat_map(|c| &c.discs)).collect()
    }
    pub fn hard_discs_mut(&mut self) -> Vec<&mut HardDisc> {
        self.board.ide.iter_mut().flat_map(|i| i.discs.iter_mut().flatten()).chain(self.board.controller.iter_mut().flat_map(|c| &mut c.discs)).collect()
    }

    /// Everything but memory and discs.
    pub fn sync_chips(&mut self, s: &mut State) {
        self.cpu.sync(s);
        self.board.sync_chips(s);
        self.board.denise.sync_latch(s);
    }
}
