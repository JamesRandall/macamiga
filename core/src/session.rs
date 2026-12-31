//! An Amiga with its debugger, its last minute, and its symbols: what an
//! app, an agent or the command line drives. Anything that isn't needed
//! every frame is a named command, in and out as JSON.

use crate::agnus::Chipset;
use crate::board::Region;
use crate::cpu;
use crate::debug::{self, Breakpoint, Debugger, Goal, Kind, Pending, Reason, View, KINDS};
use crate::floppy::Disc;
use crate::fs::{self, Place, Volume};
use crate::hd::{Block, HardDisc};
use crate::machine::{Amiga, Bus, Config, Stop, MODELS};
use crate::media::{self, Media};
use crate::rewind::{Act, Rewinder};
use crate::state::{State, Sync};
use crate::symbols::Symbols;
use crate::{archive, asm, disasm, expr, hunk, inspect, keys, names, rom};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::Path;
use std::sync::Arc;

/// What saved states start with.
pub const STATE: &[u8] = b"MACAMIGA";

pub struct Session {
    pub amiga: Amiga,
    pub debug: Debugger,
    pub rewind: Rewinder,
    pub symbols: Symbols,
    snapshots: BTreeMap<String, (Vec<u8>, f64)>,
    rom: rom::Info,
    typing: VecDeque<(u8, bool)>,
    /// The frame that was last given its keys and mouse.
    fed: u64,
    held: Vec<u8>,
    mouse: (f64, f64),
    pointer: Pointer,
    /// Discs that didn't fit in the drives there are.
    pub spare: Vec<Arc<Disc>>,
    hard_was: u32,
    /// What's in the files floppies are kept in, as sums: going back in time can make them out of date.
    kept: HashMap<String, u32>,
}

/// Making the Amiga's pointer follow the Mac's.
#[derive(Default)]
struct Pointer {
    target: Option<(f64, f64)>,
    at: (f64, f64),
    was: (i32, i32),
    still: u32,
    /// Where it was when it was last still, and what's been sent since.
    from: (i32, i32),
    sent: (f64, f64),
    /// How far it goes for each count.
    gain: (f64, f64),
}

type Answer = Result<Value, String>;

// MARK: What sort of machine

const CHIPSETS: [(&str, Chipset); 4] = [("ocs", Chipset::Ocs), ("ecs-agnus", Chipset::EcsAgnus), ("ecs", Chipset::Ecs), ("aga", Chipset::Aga)];
const BUSES: [(&str, Bus); 3] = [("card", Bus::Card), ("gayle", Bus::Gayle), ("a4000", Bus::A4000)];

pub fn describe_config(c: &Config) -> Value {
    json!({
        "model": c.model, "chipset": CHIPSETS.iter().find(|x| x.1 == c.chipset).unwrap().0, "cpu": cpu::MODELS[c.cpu as usize].0, "mhz": c.mhz, "fpu": c.fpu, "ntsc": c.ntsc, "chip": c.chip, "slow": c.slow, "fast": c.fast,
        "fast32": c.fast32, "zorro3": c.zorro3, "floppies": c.floppies, "clock": c.clock, "ide": BUSES.iter().find(|x| x.1 == c.ide).unwrap().0,
    })
}
/// A model as it was sold, but for anything that's said.
pub fn config(a: &Value) -> Result<Config, String> {
    let model = a["model"].as_str().unwrap_or("a500");
    let mut c = Config::model(model).ok_or(format!("There’s no “{model}”. They’re: {}.", MODELS.iter().map(|m| m.name).collect::<Vec<_>>().join(", ")))?;
    if let Some(s) = a["chipset"].as_str() {
        c.chipset = CHIPSETS.iter().find(|x| x.0 == s).ok_or("A chipset is ocs, ecs-agnus, ecs or aga.")?.1;
    }
    if let Some(s) = a["cpu"].as_str() {
        c.cpu = cpu::MODELS.iter().find(|x| x.0.eq_ignore_ascii_case(s)).ok_or(format!("A processor is one of {}.", cpu::MODELS.map(|m| m.0).join(", ")))?.1;
        c.fpu = matches!(c.cpu, cpu::Model::M68040 | cpu::Model::M68060);
    }
    if let Some(v) = a["mhz"].as_f64() {
        c.mhz = v.clamp(3.5, 200.0);
    }
    for (k, x) in [("fpu", &mut c.fpu), ("ntsc", &mut c.ntsc), ("clock", &mut c.clock)] {
        if let Some(v) = a[k].as_bool() {
            *x = v;
        }
    }
    for (k, x, most) in [("chip", &mut c.chip, 2048), ("slow", &mut c.slow, 1792), ("fast", &mut c.fast, 8192), ("fast32", &mut c.fast32, 256 << 10), ("zorro3", &mut c.zorro3, 512 << 10)] {
        if let Some(v) = a[k].as_u64() {
            *x = (v as usize).min(most);
        }
    }
    if let Some(l) = a["floppies"].as_array() {
        c.floppies = std::array::from_fn(|i| l.get(i).and_then(|v| v.as_u64()).unwrap_or(0).min(2) as u8);
    }
    if let Some(s) = a["ide"].as_str() {
        c.ide = BUSES.iter().find(|x| x.0 == s).ok_or("Hard discs are on a card, gayle or a4000.")?.1;
    }
    // (The newer chips only came with enough to need them.)
    c.chip = c.chip.max(256);
    if c.chipset == Chipset::Aga {
        c.chip = c.chip.max(1024);
    }
    Ok(c)
}

fn read_rom(path: &str) -> Result<Vec<u8>, String> {
    let b = std::fs::read(path).map_err(|e| format!("“{path}” can’t be read: {e}."))?;
    let b = if b.starts_with(&[0x1F, 0x8B]) { archive::gunzip(&b)? } else { b };
    let key = Path::new(path).with_file_name("rom.key");
    rom::unwrap(&b, std::fs::read(key).ok().as_deref())
}

/// The machine a description asks for: a configuration, with paths for `rom`, `extended` and `hardDiscs`.
fn build(a: &Value) -> Result<(Amiga, rom::Info), String> {
    let c = config(a)?;
    let r = read_rom(text(a, "rom")?)?;
    let info = rom::identify(&r);
    let extended = match a["extended"].as_str() {
        Some(p) => {
            let e = read_rom(p).or_else(|_| std::fs::read(p).map_err(|e| e.to_string()))?;
            // (The CDTV's own is 256K, at F00000. AROS's other half is always at E00000.)
            let at = if c.model == "cdtv" && e.len() <= 256 << 10 { 0xF0_0000 } else { 0xE0_0000 };
            Some((Arc::new(e), at))
        }
        None => None,
    };
    let mut hard = vec![];
    for h in a["hardDiscs"].as_array().unwrap_or(&vec![]) {
        let (p, only) = match h {
            Value::String(s) => (s.as_str(), false),
            h => (text(h, "path")?, flag(h, "readOnly")),
        };
        let mut d = HardDisc::open(p)?;
        d.read_only |= only;
        hard.push(d);
    }
    let mut m = Amiga::new(c, Arc::new(r), extended, hard);
    m.board.ports[0].kind = 0;
    m.board.ports[1].kind = if m.config.model == "cd32" { 2 } else { 1 };
    m.set_epoch(fs::now() + offset());
    Ok((m, info))
}
/// How far the time on the wall is from UTC. (The app says; it's nothing otherwise.)
fn offset() -> i64 {
    std::env::var("AMIGA_UTC_OFFSET").ok().and_then(|v| v.parse().ok()).unwrap_or(0)
}

impl Session {
    pub fn new(a: &Value) -> Result<Session, String> {
        let (amiga, rom) = build(a)?;
        Ok(Session {
            amiga, debug: Debugger::default(), rewind: Rewinder::default(), symbols: Symbols::default(), snapshots: BTreeMap::new(), rom, typing: VecDeque::new(), fed: u64::MAX, held: vec![], mouse: (0.0, 0.0), pointer: Pointer::default(), spare: vec![], hard_was: 0, kept: HashMap::new(),
        })
    }

    /// Runs for up to so many colour clocks, or until a frame ends or the debugger stops it.
    pub fn run(&mut self, clocks: u64) -> Stop {
        let c = &mut self.amiga;
        self.rewind.truncate(c.board.now);
        self.rewind.capture_if_due(c);
        if c.board.agnus.frame != self.fed {
            self.fed = c.board.agnus.frame;
            self.feed();
        }
        let c = &mut self.amiga;
        let target = c.board.now + clocks;
        if self.debug.active(&c.board) {
            let stop = self.debug.run(c, target, true, &mut self.symbols);
            if stop == Stop::Debugger {
                // Going on from here doesn't stop here again.
                self.debug.pass = c.board.now;
            }
            stop
        } else {
            c.run(target, true)
        }
    }

    /// Once a frame: what's being typed, and how far the mouse has moved.
    fn feed(&mut self) {
        if self.amiga.board.keyboard.pending() == 0 {
            if let Some((k, down)) = self.typing.pop_front() {
                self.rewind.input(&mut self.amiga, Act::Key(k, down));
            }
        }
        self.follow();
        // The Amiga looks once a frame, and can't tell more than 127 from going the other way.
        let step = |v: &mut f64| {
            let n = v.trunc().clamp(-100.0, 100.0);
            *v -= n;
            n as i8
        };
        let (x, y) = (step(&mut self.mouse.0), step(&mut self.mouse.1));
        if (x, y) != (0, 0) {
            self.rewind.input(&mut self.amiga, Act::Mouse(0, x, y));
        }
    }
    /// The pointer's the first sprite: moves the mouse so it goes where it should. How far it goes for a movement
    /// depends on the system's settings, so that's learnt: and whenever it's still, where it is is looked at.
    fn follow(&mut self) {
        let p = &mut self.pointer;
        let Some(want) = p.target else { return };
        let b = &self.amiga.board;
        let now = (b.agnus.shown[0][0] as i32, b.agnus.shown[0][1] as i32);
        if p.gain.0 == 0.0 {
            p.gain = (0.5, 0.5);
            p.from = now;
        }
        p.still = if now == p.was { p.still + 1 } else { 0 };
        p.was = now;
        if p.still > 3 {
            let learn = |g: &mut f64, moved: i32, sent: f64| {
                // (Not if it met an edge, or something else moved it.)
                let r = moved as f64 / sent;
                if sent.abs() > 12.0 && (0.2..4.0).contains(&r) {
                    *g = r;
                }
            };
            learn(&mut p.gain.0, now.0 - p.from.0, p.sent.0);
            learn(&mut p.gain.1, now.1 - p.from.1, p.sent.1);
            (p.from, p.sent) = (now, (0.0, 0.0));
            p.at = (now.0 as f64, now.1 as f64);
        }
        let d = (want.0 - p.at.0, want.1 - p.at.1);
        if d.0.abs() < 1.0 && d.1.abs() < 1.0 {
            return;
        }
        let n = ((d.0 / p.gain.0).trunc().clamp(-90.0, 90.0), (d.1 / p.gain.1).trunc().clamp(-90.0, 90.0));
        if n != (0.0, 0.0) {
            p.at = (p.at.0 + n.0 * p.gain.0, p.at.1 + n.1 * p.gain.1);
            p.sent = (p.sent.0 + n.0, p.sent.1 + n.1);
            p.still = 0;
            self.mouse.0 += n.0;
            self.mouse.1 += n.1;
        }
    }

    pub fn act(&mut self, a: Act) {
        self.rewind.input(&mut self.amiga, a);
    }
    pub fn key(&mut self, code: u8, down: bool) {
        if self.amiga.board.keyboard.is_down(code & 0x7F) != down {
            self.act(Act::Key(code & 0x7F, down));
        }
    }
    pub fn mouse(&mut self, x: f64, y: f64) {
        self.pointer.target = None;
        self.mouse.0 += x;
        self.mouse.1 += y;
    }
    /// Where the pointer should go: in lores dots and lines, from the corner of the whole frame.
    pub fn point(&mut self, x: f64, y: f64) {
        // (Sprites count from three pixels on.)
        self.pointer.target = Some((x + 3.0, y));
    }
    pub fn port(&mut self, port: u8, bits: u16, x: u8, y: u8) {
        let p = self.amiga.board.ports[port as usize & 1];
        if p.bits != bits || p.kind == 4 && (p.x, p.y) != (x, y) {
            self.act(Act::Port(port & 1, bits, x, y));
        }
    }
    /// Whether a hard disc's been used since this was last asked.
    pub fn hard_light(&mut self) -> bool {
        let b = &self.amiga.board;
        let n = b.ide.as_ref().map_or(0, |i| i.activity).wrapping_add(b.controller.as_ref().map_or(0, |c| c.activity));
        std::mem::replace(&mut self.hard_was, n) != n
    }
    pub fn is_typing(&self) -> bool {
        !self.typing.is_empty()
    }
    fn type_text(&mut self, t: &str) {
        for c in t.chars() {
            if let Some((k, shift)) = keys::for_character(c) {
                if shift {
                    self.typing.push_back((keys::SHIFT, true));
                }
                self.typing.extend([(k, true), (k, false)]);
                if shift {
                    self.typing.push_back((keys::SHIFT, false));
                }
            }
        }
    }
    fn let_go(&mut self) {
        self.typing.clear();
        self.held.clear();
        self.mouse = (0.0, 0.0);
        self.pointer = Pointer::default();
    }

    /// Something from outside changed the machine: the past before it still leads up to it, but doesn't lead past it.
    fn changed(&mut self) {
        self.rewind.truncate(self.amiga.board.now);
        self.rewind.capture(&mut self.amiga);
        self.debug.refresh(&mut self.amiga.board);
    }
    /// It's a different machine now: there's no past.
    fn restarted(&mut self) {
        self.rewind.reset();
        self.debug.goal = None;
        self.debug.pass = u64::MAX;
        self.debug.trace.clear();
        self.debug.refresh(&mut self.amiga.board);
        self.let_go();
        self.fed = u64::MAX;
    }

    // MARK: Saved states

    pub fn save_state(&mut self) -> Vec<u8> {
        let c = &mut self.amiga;
        let crc = |b: &[u8]| rom::identify(b).crc;
        let head = json!({
            "version": 1, "config": describe_config(&c.config), "rom": self.rom.crc, "romName": self.rom.name, "extended": if c.board.extended.is_empty() { Value::Null } else { json!(crc(&c.board.extended)) },
            "hardDiscs": c.hard_discs().iter().map(|d| json!({"name": d.name, "path": d.path})).collect::<Vec<_>>(), "seconds": c.seconds(),
            "discs": c.board.floppies.drives.iter().map(|d| d.disc.as_ref().map(|d| d.name.clone())).collect::<Vec<_>>(), "spare": self.spare.len(),
        }).to_string();
        let mut s = State::saver();
        let mut chips = State::saver();
        c.sync_chips(&mut chips);
        s.vec(&mut chips.finish(), usize::MAX);
        for r in c.board.memories() {
            s.vec(&mut r.data, usize::MAX);
        }
        for d in &c.board.floppies.drives {
            sync_disc(&mut d.disc.clone(), &mut s);
        }
        for d in &self.spare {
            sync_disc(&mut Some(d.clone()), &mut s);
        }
        for d in self.amiga.hard_discs() {
            let mut n = d.changes.len();
            n.sync(&mut s);
            let mut l: Vec<_> = d.changes.iter().collect();
            l.sort_by_key(|x| *x.0);
            for (at, b) in l {
                (*at).clone().sync(&mut s);
                s.bytes(&mut b.to_vec());
            }
        }
        let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::fast());
        let _ = std::io::Write::write_all(&mut z, &s.finish());
        let mut out = STATE.to_vec();
        out.extend((head.len() as u32).to_le_bytes());
        out.extend(head.as_bytes());
        out.extend(z.finish().unwrap_or_default());
        out
    }
    /// Loads one, if it's for a machine like this. (`state_info` says what's wanted.)
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        let (head, body) = state_parts(data)?;
        let c = config(&head["config"])?;
        if head["rom"].as_u64() != Some(self.rom.crc as u64) {
            return Err(format!("It was saved with {}, and this machine has {}.", head["romName"].as_str().unwrap_or("another ROM"), self.rom.name));
        }
        let discs = head["hardDiscs"].as_array().map_or(0, |a| a.len());
        if c != self.amiga.config || discs != self.amiga.hard_discs().len() {
            return Err("It was saved on a machine that’s fitted out differently.".into());
        }
        let mut plain = vec![];
        std::io::Read::read_to_end(&mut std::io::Read::take(flate2::read::ZlibDecoder::new(body), 2 << 30), &mut plain).map_err(|_| "The saved state’s damaged.")?;
        let before = self.save_state();
        let r = self.load_body(&plain, head["spare"].as_u64().unwrap_or(0) as usize);
        if r.is_err() {
            // Back to how it was.
            if let Ok((h, b)) = state_parts(&before) {
                let mut p = vec![];
                let _ = std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(b), &mut p);
                let _ = self.load_body(&p, h["spare"].as_u64().unwrap_or(0) as usize);
            }
        }
        self.restarted();
        if r.is_ok() {
            self.debug.jumped(&mut self.amiga, &mut self.symbols);
        }
        self.check_discs();
        r
    }
    fn load_body(&mut self, plain: &[u8], spare: usize) -> Result<(), String> {
        let bad = || "The saved state’s damaged, or from another version.".to_string();
        let mut s = State::loader(plain);
        let mut chips = vec![];
        s.vec(&mut chips, 64 << 20);
        for r in self.amiga.board.memories() {
            let n = r.data.len();
            s.vec(&mut r.data, n);
            r.data.resize(n, 0);
            r.dirty.fill(true);
        }
        for i in 0..4 {
            let mut d = None;
            sync_disc(&mut d, &mut s);
            self.amiga.board.floppies.drives[i].disc = d;
        }
        self.spare.clear();
        for _ in 0..spare.min(100) {
            let mut d = None;
            sync_disc(&mut d, &mut s);
            self.spare.extend(d);
        }
        for d in self.amiga.hard_discs_mut() {
            let mut n = 0usize;
            n.sync(&mut s);
            let mut m: HashMap<u64, Block> = HashMap::new();
            for _ in 0..n.min(1 << 24) {
                let mut at = 0u64;
                let mut b = [0u8; 512];
                at.sync(&mut s);
                s.bytes(&mut b);
                m.insert(at, b.as_slice().into());
            }
            d.changes = Arc::new(m);
        }
        if !s.complete() {
            return Err(bad());
        }
        let mut s = State::loader(&chips);
        self.amiga.sync_chips(&mut s);
        let now = self.amiga.board.now;
        self.amiga.board.paula.resume(now);
        if s.complete() { Ok(()) } else { Err(bad()) }
    }

    pub fn peek(&self, a: u32, out: &mut [u8]) {
        for (i, b) in out.iter_mut().enumerate() {
            *b = self.byte(a.wrapping_add(i as u32));
        }
    }
    fn byte(&self, a: u32) -> u8 {
        if a & 0xFF_F000 == 0xDF_F000 && self.amiga.board.region(a) == Region::Custom {
            let v = inspect::custom_value(&self.amiga, a as u16 & 0x1FE);
            return if a & 1 == 0 { (v >> 8) as u8 } else { v as u8 };
        }
        self.amiga.board.peek8(a)
    }

    // MARK: Going back

    /// Steps back one instruction.
    fn back(&mut self) -> bool {
        let now = self.amiga.board.now;
        let Some(from) = self.rewind.before(now) else { return false };
        let mut last = None;
        self.rewind.replay(&mut self.amiga, from, |c| {
            let there = c.board.now >= now;
            if !there {
                last = Some(c.board.now);
            }
            there
        });
        match last {
            Some(at) => self.go_to(at),
            None => {
                self.go_to(now);
                false
            }
        }
    }

    fn go_to(&mut self, at: u64) -> bool {
        let ok = self.rewind.go_to(&mut self.amiga, at);
        if ok {
            self.debug.pass = self.amiga.board.now;
            self.debug.goal = None;
            self.debug.refresh(&mut self.amiga.board);
            self.let_go();
            self.fed = self.amiga.board.agnus.frame;
            self.check_discs();
        }
        ok
    }

    /// Runs backwards to the last time a breakpoint would have stopped it.
    fn reverse_continue(&mut self) -> Option<Reason> {
        let now = self.amiga.board.now;
        let mut end = now;
        while let Some(from) = self.rewind.before(end) {
            let mut found = None;
            let (debug, symbols) = (&self.debug, &self.symbols);
            let mut was = 0;
            self.rewind.replay(&mut self.amiga, from, |c| {
                if c.board.now >= end {
                    return true;
                }
                if let Some(hit) = debug.would_stop(c, symbols, was) {
                    found = Some((c.board.now, hit));
                }
                was = c.cpu.pc;
                false
            });
            if let Some((at, (id, text))) = found {
                self.go_to(at);
                return Some(Reason { kind: "breakpoint".into(), text, breakpoint: Some(id) });
            }
            end = self.rewind.snapshots[from].at;
        }
        self.go_to(now);
        None
    }

    // MARK: Starting things

    fn power_cycle(&mut self) {
        self.amiga.power_cycle();
        self.amiga.set_epoch(fs::now() + offset() - self.amiga.seconds() as i64);
    }

    /// Puts discs in the drives there are, in order, and keeps the rest to be swapped.
    fn insert(&mut self, first: usize, discs: Vec<Disc>, all: bool) {
        let mut discs = discs.into_iter().map(Arc::new).collect::<VecDeque<_>>();
        let set: Vec<_> = discs.iter().cloned().collect();
        for i in first..4 {
            if self.amiga.config.floppies[i] == 0 {
                continue;
            }
            let d = discs.pop_front();
            if d.is_none() && !all {
                break;
            }
            self.amiga.insert(i, d);
        }
        self.spare = if set.len() > 1 { set } else { vec![] };
    }

    /// Works out where the discs from a file are kept: in it, if it's a plain one that can be written to, or
    /// otherwise a copy in the `copies` folder, which is used from then on.
    fn house(&mut self, discs: &mut [Disc], path: &str, data: &[u8], a: &Value) {
        let plain = !flag(a, "copy") && discs.len() == 1 && discs[0].to_adf() == data && std::fs::metadata(path).is_ok_and(|m| !m.permissions().readonly()) && std::fs::OpenOptions::new().append(true).open(path).is_ok();
        let several = discs.len() > 1;
        for d in discs {
            if plain {
                d.file = Some(path.into());
            } else if let Some(folder) = a["copies"].as_str() {
                let name = if several { format!("{} - {}", media::stem(path), d.name) } else { media::stem(path) };
                let p = Path::new(folder).join(name.replace('/', "-") + ".adf");
                // (Unless what it was made from has been made again since.)
                let when = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
                let current = when(&p) >= when(Path::new(path));
                if let Some(Ok(mut k)) = std::fs::read(&p).ok().filter(|_| current).map(|b| Disc::from_adf(&b)) {
                    k.name = std::mem::take(&mut d.name);
                    *d = k;
                }
                d.file = Some(p.to_string_lossy().into());
            }
            d.protected = flag(a, "protected");
            if let Some(f) = &d.file {
                self.kept.insert(f.clone(), sum(d));
            }
        }
    }
    /// Which drives' discs aren't as their files are.
    pub fn unsaved(&self) -> u32 {
        self.amiga.board.floppies.drives.iter().enumerate().fold(0, |v, (i, d)| v | (d.disc.as_ref().is_some_and(|d| d.changed && d.file.is_some()) as u32) << i)
    }
    /// Writes floppies that have changed to their files. Says which.
    pub fn save_floppies(&mut self) -> Result<Vec<String>, String> {
        let mut out = vec![];
        for i in 0..4 {
            let d = &mut self.amiga.board.floppies.drives[i];
            if !d.disc.as_ref().is_some_and(|d| d.changed && d.file.is_some()) {
                continue;
            }
            d.flush();
            let Some(disc) = &mut d.disc else { continue };
            let f = disc.file.clone().unwrap();
            let s = sum(disc);
            if self.kept.get(&f) != Some(&s) {
                // (Beside it first, so that it's never half written.)
                let part = f.clone() + ".part";
                std::fs::write(&part, disc.to_adf()).and_then(|_| std::fs::rename(&part, &f)).map_err(|e| format!("“{}” couldn’t be saved: {e}.", f.rsplit('/').next().unwrap()))?;
                self.kept.insert(f.clone(), s);
                out.push(f);
            }
            Arc::make_mut(disc).changed = false;
            let done = disc.clone();
            for s in self.spare.iter_mut().filter(|s| s.file == done.file) {
                *s = done.clone();
            }
        }
        Ok(out)
    }
    /// After going back in time: discs that aren't what their files have need saving again.
    fn check_discs(&mut self) {
        for d in &mut self.amiga.board.floppies.drives {
            if let Some(disc) = &mut d.disc {
                let stale = disc.file.as_ref().and_then(|f| self.kept.get(f)).is_some_and(|k| *k != sum(disc));
                if stale && !disc.changed {
                    Arc::make_mut(disc).changed = true;
                }
            }
        }
    }

    /// Works out what a file is, and puts it in: starting it if asked.
    fn open(&mut self, a: &Value) -> Answer {
        let path = text(a, "path")?;
        let start = a["start"].as_bool().unwrap_or(true);
        let drive = drive(a);
        if self.amiga.config.floppies[drive] == 0 {
            return Err(if self.amiga.config.floppies == [0; 4] { "This machine hasn’t got a floppy drive.".into() } else { format!("There’s no drive DF{drive}: it can be fitted in Configure Machine.") });
        }
        self.save_floppies()?;
        let (name, data) = media::read(path)?;
        let mut answer = json!({"name": name, "started": start});
        let mut goal = None;
        let discs = match media::recognise(&name, &data, a["member"].as_str())? {
            Media::Discs(mut d) => {
                self.house(&mut d, path, &data, a);
                answer = merge(inspect::disc(&d[0]), answer);
                answer["discs"] = d.iter().map(|d| json!(d.name)).collect();
                d
            }
            Media::HardDisc => return Err("That’s a hard disc image: it’s fitted in Configure Machine.".into()),
            Media::Rom => return Err("That’s a Kickstart ROM: it’s added in the ROMs window.".into()),
            Media::State => {
                self.load_state(&data)?;
                answer["kind"] = json!("state");
                return Ok(answer);
            }
            Media::Files(f) => {
                let run = media::main_program(&f);
                answer["kind"] = json!("files");
                answer["files"] = json!(f.len());
                answer["runs"] = json!(run);
                if let Some(p) = run.as_ref().and_then(|r| f.iter().find(|f| f.name == *r)).and_then(|f| hunk::read(&f.data).ok()) {
                    self.debug.pending = Pending::new(p);
                }
                vec![media::files_disc(&media::stem(&name), &f, run.as_deref()).map_err(|e| format!("{e} Those files need a hard disc: New Hard Disc can make one from them."))?]
            }
            Media::Program(b) => {
                let p = hunk::read(&b)?;
                answer = merge(json!({"kind": "program", "symbols": p.labels.len(), "bytes": p.sections.iter().map(|s| s.size.max(s.data.len() as u32)).sum::<u32>()}), answer);
                self.symbols.clear();
                self.debug.pending = Pending::new(p);
                if flag(a, "stopAtStart") {
                    goal = Some(Goal::Program);
                }
                vec![media::program_disc(&name, &b)?]
            }
            Media::Source => {
                let mut p = asm::assemble_file(Path::new(path), &View { c: &self.amiga, symbols: &Symbols::default() })?;
                answer = merge(json!({"kind": "source", "symbols": p.labels.len(), "bytes": p.sections.iter().map(|s| s.size.max(s.data.len() as u32)).sum::<u32>()}), answer);
                self.symbols.clear();
                self.debug.pending = None;
                match p.fixed().filter(|_| p.sections.iter().any(|s| s.org.is_some())) {
                    Some(bases) => {
                        let (mut d, entry) = media::loader_disc(&p, &bases, &expr::Nothing)?;
                        d.name = media::stem(&name);
                        self.symbols.take(&p, &bases);
                        self.resolve();
                        answer["entry"] = json!(entry);
                        if flag(a, "stopAtStart") {
                            goal = Some(Goal::At { pc: entry, sp: 0 });
                        }
                        vec![d]
                    }
                    None => {
                        for s in p.sections.iter_mut() {
                            s.org = None;
                        }
                        let b = hunk::write(&p, true);
                        let d = media::program_disc(&name, &b)?;
                        self.debug.pending = Pending::new(p);
                        if flag(a, "stopAtStart") {
                            goal = Some(Goal::Program);
                        }
                        vec![d]
                    }
                }
            }
        };
        if start {
            self.insert(drive, discs, true);
            self.power_cycle();
            self.restarted();
            self.debug.goal = goal;
        } else {
            self.insert(drive, discs, false);
            self.changed();
        }
        Ok(answer)
    }
    /// Breakpoints on lines get addresses, now there are some.
    fn resolve(&mut self) {
        for b in self.debug.breakpoints.iter_mut() {
            if let Some((at, _)) = b.line.as_ref().and_then(|(f, l)| if *l == 0 { self.symbols.address(f).map(|a| (a, 0)) } else { self.symbols.line_address(f, *l) }) {
                (b.address, b.line) = (at, None);
            }
        }
    }

    // MARK: Commands

    pub fn command(&mut self, name: &str, a: &Value) -> Answer {
        let c = &mut self.amiga;
        match name {
            "status" => Ok(self.status()),
            "registers" => Ok(inspect::registers(c)),
            "hardware" => Ok(inspect::hardware(c)),
            "custom_registers" => Ok(inspect::customs(c)),
            "system" => Ok(inspect::system(c)),
            "copper" => {
                let from = match a["list"].as_u64() {
                    Some(2) => c.board.agnus.cop2lc,
                    _ => c.board.agnus.cop1lc,
                };
                let from = self.number_or(a, "address", from)?;
                let max = self.number_or(a, "max", 500)?.min(5000) as usize;
                Ok(json!({"address": from, "at": self.amiga.board.agnus.cop_at, "lines": inspect::copper_list(&self.amiga, from, &self.symbols, max)}))
            }
            "set_register" => {
                let v = self.number(a, "value")?;
                let n = text(a, "name")?;
                if !debug::set_register(&mut self.amiga, n, v) {
                    return Err(format!("There’s no register called “{n}”."));
                }
                self.changed();
                Ok(json!({"name": n, "value": v}))
            }
            "peek" => {
                let at = self.number(a, "address")?;
                let n = (self.number_or(a, "length", 256)? as usize).min(1 << 20);
                let mut b = vec![0; n];
                self.peek(at, &mut b);
                Ok(json!({"address": at, "hex": hex(&b)}))
            }
            "poke" => {
                let at = self.number(a, "address")?;
                let b = self.bytes(a)?;
                self.write(at, &b)?;
                Ok(json!({"address": at, "written": b.len()}))
            }
            "search" => self.search(a),
            "disassemble" => self.disassemble(a),
            "assemble" => {
                let at = self.number(a, "address")?;
                let p = asm::assemble(text(a, "source")?, Some(at), &View { c: &self.amiga, symbols: &self.symbols })?;
                let Some(bases) = p.fixed() else { return Err("Sections don’t mean anything here: it all goes where it’s told.".into()) };
                let placed = p.place(&bases);
                let out: Vec<Value> = p.lines.iter().map(|l| {
                    let b = &placed[l.section].1[l.offset as usize..(l.offset + l.length) as usize];
                    json!({"address": bases[l.section] + l.offset, "hex": hex(b), "source": l.source})
                }).collect();
                let write = flag(a, "write");
                if write {
                    for (at, b) in &placed {
                        self.write(*at, b)?;
                    }
                    for (n, _, v) in &p.labels {
                        self.symbols.add(n, *v);
                    }
                }
                Ok(json!({"lines": out, "labels": p.labels.iter().map(|l| (l.0.clone(), json!(l.2))).collect::<serde_json::Map<_, _>>(), "bytes": placed.iter().map(|x| x.1.len()).sum::<usize>(), "written": write}))
            }
            "evaluate" => {
                let v = expr::eval(text(a, "expression")?, &View { c, symbols: &self.symbols })? as u32;
                Ok(json!({"value": v, "signed": v as i32, "symbol": self.symbols.describe(v)}))
            }
            "call_stack" => {
                let frames = debug::call_stack(c);
                Ok(frames.iter().map(|f| {
                    let l = self.symbols.line(f.pc);
                    json!({"pc": f.pc, "sp": f.sp, "function": f.function, "called": if f.function > 0 { self.symbols.name(f.function) } else { String::new() }, "name": self.symbols.describe(f.pc), "file": l.map(|l| l.0), "line": l.map(|l| l.1)})
                }).collect())
            }
            "breakpoints" => Ok(self.debug.breakpoints.iter().map(|b| self.describe(b)).collect()),
            "add_breakpoint" => self.add_breakpoint(a),
            "update_breakpoint" => {
                let id = a["id"].as_u64().ok_or("Which one? It needs an “id”.")? as u32;
                self.check(a)?;
                let b = self.debug.breakpoints.iter_mut().find(|b| b.id == id).ok_or(format!("There’s no breakpoint {id}."))?;
                set(b, a);
                self.debug.refresh(&mut self.amiga.board);
                let b = self.debug.breakpoints.iter().find(|b| b.id == id).unwrap();
                Ok(self.describe(b))
            }
            "delete_breakpoint" => {
                let before = self.debug.breakpoints.len();
                match a["id"].as_u64() {
                    Some(id) => self.debug.breakpoints.retain(|b| b.id != id as u32),
                    None if flag(a, "all") => self.debug.breakpoints.clear(),
                    None => return Err("Which one? It needs an “id”, or “all”.".into()),
                }
                self.debug.refresh(&mut self.amiga.board);
                Ok(json!({"deleted": before - self.debug.breakpoints.len()}))
            }
            "step" => self.step(a),
            "cancel_step" => {
                self.debug.goal = None;
                Ok(Value::Null)
            }
            "stop_reason" => Ok(self.debug.reason.as_ref().map_or(Value::Null, reason)),
            "back" => {
                let n = self.number_or(a, "count", 1)?.clamp(1, 1000);
                let mut done = 0;
                while done < n && self.back() {
                    done += 1;
                }
                if done == 0 {
                    return Err("There’s nothing further back.".into());
                }
                Ok(self.place())
            }
            "reverse_continue" => match self.reverse_continue() {
                Some(r) => {
                    let mut p = self.place();
                    p["reason"] = reason(&r);
                    Ok(p)
                }
                None => Err("None of the breakpoints was met in the time there is to go back over.".into()),
            },
            "rewind" => {
                let s = a["seconds"].as_f64().unwrap_or(1.0).max(0.0);
                let at = c.board.now.saturating_sub((s * c.config.cck()) as u64);
                let at = at.max(self.rewind.oldest().ok_or("There’s nothing to go back to.")?);
                self.go_to(at);
                Ok(self.place())
            }
            "go_to" => {
                let at = a["at"].as_u64().ok_or("It needs a time, “at”.")?;
                if !self.go_to(at) {
                    return Err("That’s too long ago.".into());
                }
                Ok(self.place())
            }
            "timeline" => {
                let s: Vec<u64> = self.rewind.snapshots.iter().map(|s| s.at).collect();
                Ok(json!({"now": c.board.now, "snapshots": s, "bytes": self.rewind.bytes(), "hz": c.config.cck()}))
            }
            "trace" => self.trace(a),
            "profile" => self.profile(a),
            "log" => {
                let since = a["since"].as_u64().unwrap_or(0);
                let hz = c.config.cck();
                let lines: Vec<Value> = self.debug.log.iter().filter(|l| l.number > since).map(|l| json!({"number": l.number, "seconds": l.at as f64 / hz, "text": l.text})).collect();
                Ok(json!({"lines": lines, "last": self.debug.log_total}))
            }
            "clear_log" => {
                self.debug.log.clear();
                Ok(Value::Null)
            }
            "printer" => {
                let from = a["since"].as_u64().unwrap_or(0);
                let b = &c.board;
                let kept = b.printed_total - b.printed.len() as u64;
                let p = &b.printed[(from.clamp(kept, b.printed_total) - kept) as usize..];
                Ok(json!({"hex": hex(p), "text": fs::latin(p).replace('\r', ""), "total": b.printed_total}))
            }
            "serial" => {
                if let Some(t) = a["send"].as_str() {
                    c.board.paula.serial_in.extend(fs::to_latin(t));
                }
                Ok(json!({"text": fs::latin(&c.board.paula.serial_out)}))
            }
            "screen_text" => {
                let l = inspect::screen_text(c);
                Ok(json!({"text": l.join("\n").trim_end()}))
            }

            // MARK: Keys and mouse
            "type" => {
                self.type_text(text(a, "text")?);
                Ok(json!({"seconds": self.typing.len() as f64 / 50.0}))
            }
            "stop_typing" => {
                self.typing.clear();
                Ok(Value::Null)
            }
            "keys" => {
                // Held until this is next called.
                let mut k = vec![];
                for n in a["keys"].as_array().unwrap_or(&vec![]) {
                    let n = n.as_str().unwrap_or("");
                    k.push(keys::named(n).ok_or(format!("There’s no “{n}” key. They’re: {}.", keys::KEYS.map(|k| k.0).join(", ")))?);
                }
                for code in std::mem::take(&mut self.held) {
                    if !k.contains(&code) {
                        self.key(code, false);
                    }
                }
                for code in &k {
                    self.key(*code, true);
                }
                self.held = k;
                Ok(Value::Null)
            }
            "mouse" => {
                if a["x"].is_number() || a["y"].is_number() {
                    // Where it is in the picture that's shown, in hires dots and lines.
                    let (x0, y0, ..) = crate::rewind::VIEW;
                    let (x, y) = (a["x"].as_f64().unwrap_or(0.0), a["y"].as_f64().unwrap_or(0.0));
                    self.point((x0 as f64 + x) / 2.0, y0 as f64 + y);
                } else if a["dx"].is_number() || a["dy"].is_number() {
                    self.mouse(a["dx"].as_f64().unwrap_or(0.0), a["dy"].as_f64().unwrap_or(0.0));
                }
                if let Some(l) = a["buttons"].as_array() {
                    let bits = l.iter().filter_map(|b| b.as_str()).fold(0, |v, b| v | match b { "left" => 16, "right" => 32, "middle" => 64, _ => 0 });
                    self.port(0, bits, 0, 0);
                }
                Ok(Value::Null)
            }
            "joystick" => {
                let port = a["port"].as_u64().unwrap_or(2).clamp(1, 2) as u8 - 1;
                let mut bits = 0;
                for n in a["hold"].as_array().unwrap_or(&vec![]) {
                    let n = n.as_str().unwrap_or("");
                    let i = STICK.iter().position(|x| *x == n).ok_or(format!("A joystick has: {}.", STICK.join(", ")))?;
                    bits |= 1 << i;
                }
                self.port(port, bits, 128, 128);
                Ok(Value::Null)
            }
            "ports" => {
                for (i, k) in ["port1", "port2"].iter().enumerate() {
                    if let Some(n) = a[*k].as_str() {
                        let kind = PORTS.iter().position(|p| *p == n).ok_or(format!("A port can have: {}.", PORTS.join(", ")))? as u8;
                        if self.amiga.board.ports[i].kind != kind {
                            self.act(Act::Plug(i as u8, kind));
                        }
                    }
                }
                let p = &self.amiga.board.ports;
                Ok(json!({"port1": PORTS[p[0].kind as usize % 5], "port2": PORTS[p[1].kind as usize % 5]}))
            }

            // MARK: Symbols
            "load_symbols" => {
                if flag(a, "replace") {
                    self.symbols.clear();
                }
                let n = self.symbols.load(Path::new(text(a, "path")?))?;
                Ok(json!({"symbols": n, "total": self.symbols.len()}))
            }
            "clear_symbols" => {
                self.symbols.clear();
                Ok(Value::Null)
            }
            "add_symbol" => {
                let at = self.number(a, "address")?;
                self.symbols.add(text(a, "name")?, at);
                Ok(json!({"address": at}))
            }
            "find_symbols" => {
                let max = self.number_or(a, "max", 100)? as usize;
                Ok(self.symbols.search(a["text"].as_str().unwrap_or(""), max).iter().map(|s| json!({"name": s.0, "address": s.1})).collect())
            }
            "source_line" => {
                let at = self.number(a, "address")?;
                Ok(self.symbols.line(at).map_or(Value::Null, |(f, l)| json!({"file": f, "line": l})))
            }
            "line_address" => {
                let l = self.symbols.line_address(text(a, "file")?, self.number(a, "line")?);
                Ok(l.map_or(Value::Null, |(at, line)| json!({"address": at, "line": line})))
            }
            "source_files" => Ok(json!(self.symbols.files)),

            // MARK: The machine
            "power_cycle" => {
                self.power_cycle();
                self.restarted();
                Ok(self.place())
            }
            "reset" => {
                c.reset();
                self.restarted();
                Ok(self.place())
            }
            "machine" => Ok(self.machine()),
            "set_machine" => {
                // Everything that isn't said stays, but for what goes with a different model.
                let (mut m, info) = build(a)?;
                let old = &mut self.amiga.board;
                for i in 0..4 {
                    let d = old.floppies.drives[i].disc.take();
                    if m.config.floppies[i] > 0 {
                        m.insert(i, d);
                    }
                }
                (m.board.floppies.fast, m.board.paula.separation, m.board.paula.filter, m.board.paula.muted) = (old.floppies.fast, old.paula.separation, old.paula.filter, old.paula.muted);
                for d in self.amiga.hard_discs() {
                    d.save()?;
                }
                self.amiga = m;
                self.rom = info;
                self.debug.pending = None;
                self.restarted();
                Ok(self.machine())
            }
            "open" => self.open(a),
            "disc" => self.disc(a),
            "hard_disc" => {
                let n = a["number"].as_u64().unwrap_or(0) as usize;
                let discs = c.hard_discs();
                let d = discs.get(n).ok_or("There’s no such hard disc.")?;
                match a["do"].as_str() {
                    Some("extract") => {
                        let mut d = (*d).clone();
                        let blocks = d.blocks();
                        let p = fs::places(&d, blocks).into_iter().nth(a["partition"].as_u64().unwrap_or(0) as usize).ok_or("There’s no such partition.")?;
                        extract(&Volume::open(&mut d, &p)?, a)
                    }
                    Some(x) => Err(format!("A hard disc that’s in use can’t “{x}”.")),
                    None => Ok(inspect::hard_disc(d, a["files"].as_bool().unwrap_or(true))),
                }
            }
            "save_floppies" => Ok(json!({"files": self.save_floppies()?})),
            "save_hard_discs" => {
                let mut n = 0;
                for d in c.hard_discs() {
                    n += d.save()?;
                }
                Ok(json!({"blocks": n}))
            }
            "options" => {
                let b = &mut c.board;
                if let Some(v) = a["fastFloppies"].as_bool() {
                    b.floppies.fast = v;
                }
                if let Some(v) = a["separation"].as_f64() {
                    b.paula.separation = v.clamp(0.0, 1.0) as f32;
                }
                if let Some(v) = a["filter"].as_u64() {
                    b.paula.filter = v.min(2) as u8;
                }
                if let Some(v) = a["mutedChannels"].as_u64() {
                    b.paula.muted = v as u8;
                }
                if let Some(v) = a["hiddenPlanes"].as_u64() {
                    b.denise.show_planes = !(v as u8);
                }
                if let Some(v) = a["hiddenSprites"].as_u64() {
                    b.denise.show_sprites = !(v as u8);
                }
                if let Some(v) = a["printer"].as_bool() {
                    b.printer_on = v;
                }
                if let Some(v) = a["rewind"].as_bool() {
                    self.rewind.enabled = v;
                    if !v {
                        self.rewind.reset();
                    }
                }
                if let Some(v) = a["rewindSeconds"].as_f64() {
                    self.rewind.keep = (v.clamp(5.0, 600.0) * 2.0) as usize;
                }
                let b = &self.amiga.board;
                Ok(json!({"fastFloppies": b.floppies.fast, "separation": b.paula.separation, "filter": b.paula.filter, "mutedChannels": b.paula.muted, "hiddenPlanes": !b.denise.show_planes, "hiddenSprites": !b.denise.show_sprites, "printer": b.printer_on, "rewind": self.rewind.enabled}))
            }
            "keep" => {
                let n = a["name"].as_str().unwrap_or("snapshot").to_string();
                let s = c.seconds();
                let state = self.save_state();
                self.snapshots.insert(n.clone(), (state, s));
                Ok(json!({"name": n, "seconds": s}))
            }
            "restore" => {
                let n = a["name"].as_str().unwrap_or("snapshot");
                let k = self.snapshots.get(n).ok_or(format!("There’s no snapshot called “{n}”."))?.0.clone();
                self.load_state(&k)?;
                Ok(self.place())
            }
            "snapshots" => Ok(self.snapshots.iter().map(|(n, k)| json!({"name": n, "seconds": k.1})).collect()),
            _ => Err(format!("There’s no “{name}” command.")),
        }
    }

    fn machine(&self) -> Value {
        let mut m = inspect::machine(&self.amiga);
        m["rom"] = describe_rom(&self.rom);
        m
    }

    /// Things to do with the floppy in a drive.
    fn disc(&mut self, a: &Value) -> Answer {
        let n = drive(a);
        if self.amiga.config.floppies[n] == 0 {
            return Err(format!("There’s no drive DF{n}."));
        }
        // (What's under the head hasn't necessarily been put back.)
        self.amiga.board.floppies.drives[n].flush();
        let there = self.amiga.board.floppies.drives[n].disc.clone();
        let none = "There’s no disc in the drive.";
        match a["do"].as_str() {
            Some("eject") => {
                self.save_floppies()?;
                self.amiga.insert(n, None);
            }
            Some("insert") => {
                let (name, data) = media::read(text(a, "path")?)?;
                let Media::Discs(mut d) = media::recognise(&name, &data, a["member"].as_str())? else { return Err("That isn’t a floppy disc.".into()) };
                self.house(&mut d, &text(a, "path")?.to_string(), &data, a);
                self.save_floppies()?;
                self.amiga.insert(n, Some(Arc::new(d.remove(0))));
            }
            Some("swap") => {
                let i = a["number"].as_u64().ok_or("Which one?")? as usize;
                let d = self.spare.get(i).ok_or("There’s no such disc.")?.clone();
                // (Keeping what's been done to the one that's in.)
                self.save_floppies()?;
                if let Some(t) = &self.amiga.board.floppies.drives[n].disc.clone() {
                    if let Some(s) = self.spare.iter_mut().find(|s| s.name == t.name) {
                        *s = t.clone();
                    }
                }
                self.amiga.insert(n, Some(d));
            }
            Some("blank") => {
                let mut d = blank(a, self.amiga.config.floppies[n] == 2 && flag(a, "highDensity"))?;
                d.name = a["label"].as_str().unwrap_or("Blank").into();
                self.save_floppies()?;
                self.amiga.insert(n, Some(Arc::new(d)));
            }
            Some("protect") => {
                let mut d = there.ok_or(none)?;
                Arc::make_mut(&mut d).protected = a["on"].as_bool().unwrap_or(true);
                self.amiga.board.floppies.drives[n].disc = Some(d);
            }
            Some("save") => {
                let d = there.ok_or(none)?;
                std::fs::write(text(a, "path")?, d.to_adf()).map_err(|e| e.to_string())?;
                let mut d = d;
                Arc::make_mut(&mut d).changed = false;
                self.amiga.board.floppies.drives[n].disc = Some(d);
                return Ok(Value::Null);
            }
            Some("extract") => {
                let mut b = there.ok_or(none)?.to_adf();
                let p = floppy_place(&b)?;
                return extract(&Volume::open(&mut b, &p)?, a);
            }
            Some(x @ ("add" | "delete" | "rename" | "folder" | "write")) => {
                let mut d = (*there.ok_or(none)?).clone();
                let mut b = d.to_adf();
                let p = floppy_place(&b)?;
                edit(&mut Volume::open(&mut b, &p)?, x, a)?;
                let (name, protected, file) = (std::mem::take(&mut d.name), d.protected, d.file.take());
                d = Disc::from_adf(&b)?;
                (d.name, d.protected, d.changed, d.file) = (name, protected, true, file);
                self.amiga.insert(n, Some(Arc::new(d)));
            }
            Some(x) => return Err(format!("A disc can’t “{x}”.")),
            None => {}
        }
        if a["do"].is_string() {
            self.changed();
        }
        let mut v = self.amiga.board.floppies.drives[n].disc.as_ref().map_or(json!({"kind": "none"}), |d| inspect::disc(d));
        v["set"] = self.spare.iter().map(|d| json!(d.name)).collect();
        Ok(v)
    }

    fn status(&self) -> Value {
        let c = &self.amiga;
        let b = &c.board;
        json!({
            "seconds": c.seconds(), "cycles": b.now, "frame": b.agnus.frame, "pc": c.cpu.pc, "place": self.symbols.describe(c.cpu.pc), "scanline": b.agnus.v, "typing": self.is_typing(), "printed": b.printed_total,
            "machine": self.machine(), "hz": c.config.cck(), "halted": c.cpu.halted,
            "discs": b.floppies.drives.iter().map(|d| if d.present { d.disc.as_ref().map_or(Value::Null, |d| json!({"name": d.name, "changed": d.changed, "protected": d.protected, "file": d.file})) } else { json!(false) }).collect::<Vec<_>>(),
            "set": self.spare.iter().map(|d| d.name.clone()).collect::<Vec<_>>(),
            "breakpoints": self.debug.breakpoints.len(), "symbols": self.symbols.len(), "waitingForProgram": self.debug.pending.is_some(),
            "canRewindSeconds": self.rewind.oldest().map_or(0.0, |o| (b.now.saturating_sub(o)) as f64 / c.config.cck()),
        })
    }

    fn instruction(&self, at: u32) -> disasm::Instruction {
        disasm::disassemble(at, &|a| self.amiga.board.peek16(a), &|a| self.symbols.label(a))
    }

    /// Where it's stopped, for the ends of steps.
    fn place(&self) -> Value {
        let c = &self.amiga;
        let pc = c.cpu.pc;
        let l = self.symbols.line(pc);
        json!({"pc": pc, "place": self.symbols.describe(pc), "instruction": self.instruction(pc).text, "seconds": c.seconds(), "cycles": c.board.now, "frame": c.board.agnus.frame, "scanline": c.board.agnus.v, "file": l.map(|l| l.0), "line": l.map(|l| l.1)})
    }

    /// A number, or an expression that makes one.
    fn number(&self, a: &Value, key: &str) -> Result<u32, String> {
        match &a[key] {
            Value::Number(n) => n.as_i64().map(|v| v as u32).ok_or(format!("“{key}” should be a whole number.")),
            Value::String(s) => Ok(expr::eval(s, &View { c: &self.amiga, symbols: &self.symbols })? as u32),
            _ => Err(format!("It needs “{key}”.")),
        }
    }
    fn number_or(&self, a: &Value, key: &str, or: u32) -> Result<u32, String> {
        if a[key].is_null() { Ok(or) } else { self.number(a, key) }
    }

    /// Bytes as `hex`, `text`, or a `value` of a `size`.
    fn bytes(&self, a: &Value) -> Result<Vec<u8>, String> {
        if let Some(h) = a["hex"].as_str() {
            return unhex(h).ok_or("That isn’t hex bytes.".into());
        }
        if let Some(t) = a["text"].as_str() {
            return Ok(fs::to_latin(t));
        }
        let v = self.number(a, "value").map_err(|_| "It needs “hex”, “text” or a “value”.")?;
        let n = self.number_or(a, "size", if v > 0xFFFF { 4 } else if v > 255 { 2 } else { 1 })?;
        if !matches!(n, 1 | 2 | 4) {
            return Err("The size can be 1, 2 or 4 bytes.".into());
        }
        Ok(v.to_be_bytes()[4 - n as usize..].to_vec())
    }

    pub fn write(&mut self, at: u32, b: &[u8]) -> Result<(), String> {
        let board = &mut self.amiga.board;
        if board.region(at) == Region::Custom && at & 0xFF_F000 == 0xDF_F000 {
            for (i, w) in b.chunks(2).enumerate() {
                if let [h, l] = w {
                    board.custom_write((at + i as u32 * 2) as u16 & 0x1FE, u16::from_be_bytes([*h, *l]));
                }
            }
        } else {
            if !board.is_memory(at) && board.region(at) != Region::Cia {
                return Err("There’s no memory there that can be changed.".into());
            }
            for (i, v) in b.iter().enumerate() {
                board.poke8(at.wrapping_add(i as u32), *v);
            }
        }
        // (What the processor's read ahead may have changed.)
        let pc = self.amiga.cpu.pc;
        if at.wrapping_sub(pc) < 4 || pc.wrapping_sub(at) < b.len() as u32 {
            self.amiga.cpu.set_pc(&mut self.amiga.board, pc);
        }
        self.changed();
        Ok(())
    }

    /// Looks through all the RAM.
    fn search(&mut self, a: &Value) -> Answer {
        let want = self.bytes(a)?;
        if want.is_empty() {
            return Err("What for?".into());
        }
        let max = self.number_or(a, "max", 100)? as usize;
        let mut found: Vec<u32> = Vec::new();
        if let Some(l) = a["within"].as_array() {
            // Narrowing down an earlier search.
            for x in l.iter().filter_map(|x| x.as_u64()) {
                if want.iter().enumerate().all(|(i, b)| self.amiga.board.peek8(x as u32 + i as u32) == *b) {
                    found.push(x as u32);
                }
            }
        } else {
            let map = inspect::memory_map(&self.amiga);
            for m in map.iter().filter(|m| m["name"].as_str().is_some_and(|n| n.contains("emory"))) {
                let (at, n) = (m["address"].as_u64().unwrap() as u32, m["size"].as_u64().unwrap() as usize);
                let b = &self.amiga.board;
                let all: Vec<u8> = (0..n as u32).map(|i| b.peek8(at + i)).collect();
                found.extend(all.windows(want.len()).enumerate().filter(|(_, w)| w[0] == want[0] && **w == want[..]).map(|(i, _)| at + i as u32));
            }
        }
        let total = found.len();
        found.truncate(max);
        Ok(json!({"addresses": found, "total": total}))
    }

    fn disassemble(&self, a: &Value) -> Answer {
        let c = &self.amiga;
        let target = self.number_or(a, "address", c.cpu.pc)? & !1;
        let mut at = target;
        let before = self.number_or(a, "before", 0)?.min(4096) as usize;
        let count = self.number_or(a, "count", 32)?.min(4096) as usize;
        if before > 0 {
            // Instructions are of any length: start well before, and it falls into step.
            let mut starts = vec![];
            let mut p = at.saturating_sub(before as u32 * 4 + 32);
            while p < at {
                starts.push(p);
                p += self.instruction(p).length();
            }
            at = starts[starts.len().saturating_sub(before)..].first().copied().unwrap_or(at);
        }
        let mut last = None;
        let mut out: Vec<Value> = vec![];
        for _ in 0..count {
            let i = self.instruction(at);
            let mut n = i.length();
            // (If it never fell into step, make it.)
            let short = target.wrapping_sub(at);
            let mut v = json!({"address": at, "hex": i.words.iter().map(|w| format!("{w:04X}")).collect::<Vec<_>>().join(" "), "current": at == c.cpu.pc, "text": i.text});
            if before > 0 && short > 0 && short < n {
                n = short;
                let w = &i.words[..n as usize / 2];
                v["text"] = json!(format!("dc.w    {}", w.iter().map(|b| format!("${b:04x}")).collect::<Vec<_>>().join(",")));
                v["hex"] = json!(w.iter().map(|w| format!("{w:04X}")).collect::<Vec<_>>().join(" "));
            }
            if let Some(s) = self.symbols.exact(at) {
                v["symbol"] = json!(s);
            }
            if let Some(l) = self.symbols.line(at) {
                if last != Some(l) {
                    v["file"] = json!(l.0);
                    v["line"] = json!(l.1);
                }
                last = Some(l);
            }
            if let Some(t) = i.target {
                v["target"] = json!(t);
            }
            if let Some(b) = self.debug.breakpoints.iter().find(|b| b.kind == Kind::Execute && b.line.is_none() && at.wrapping_sub(b.address) < b.length) {
                v["breakpoint"] = json!(b.id);
                v["breakpointEnabled"] = json!(b.enabled);
            }
            if let Some(p) = self.debug.profile.get(&at) {
                v["count"] = json!(p.1);
                v["cycles"] = json!(p.0);
            }
            if at == c.cpu.pc {
                if let Some(n) = self.note(&i) {
                    v["note"] = json!(n);
                }
            }
            out.push(v);
            at = at.wrapping_add(n);
        }
        Ok(json!(out))
    }

    /// What's in the memory an instruction's about to use, or what it's about to call.
    fn note(&self, i: &disasm::Instruction) -> Option<String> {
        let c = &self.amiga;
        let t = &i.text;
        let size = match t.split_whitespace().next()?.rsplit_once('.').map(|x| x.1) {
            Some("b") => 1,
            Some("w") => 2,
            _ => 4,
        };
        let jump = t.starts_with("jsr") || t.starts_with("jmp");
        let a = match i.address {
            Some((a, _)) => a,
            None => {
                // `(8,a0)`, `(a0)+`, `(4,a0,d0.w)`: what's in the brackets, added up.
                let (from, to) = (t.find('(')?, t.find(')')?);
                let inner = &t[from + 1..to];
                if inner.contains(['[', '*']) {
                    return None;
                }
                let mut sum = 0u32;
                for p in inner.split(',') {
                    let v = match p.rsplit_once('.') {
                        Some((r, "w")) if debug::register(c, r).is_some() => debug::register(c, r)? as i16 as u32,
                        Some((r, "l")) if debug::register(c, r).is_some() => debug::register(c, r)?,
                        _ => expr::eval(p, &View { c, symbols: &self.symbols }).ok()? as u32,
                    };
                    sum = sum.wrapping_add(v);
                }
                if t[..from].ends_with('-') { sum.wrapping_sub(size) } else { sum }
            }
        };
        if jump {
            if let Some(o) = t.split_once("(-$").and_then(|x| x.1.strip_suffix(",a6)")).and_then(|h| i32::from_str_radix(h, 16).ok()) {
                if let Some(l) = inspect::library(c, c.cpu.a[6]) {
                    return Some(match names::call(&l, -o) {
                        Some(n) => format!("{n} ({l})"),
                        None => l,
                    });
                }
            }
            return Some(self.symbols.name(a));
        }
        if t.starts_with("lea") || t.starts_with("pea") {
            return Some(self.symbols.name(a));
        }
        let v = debug::read(c, a, size);
        Some(format!("{} = ${v:0n$X}", self.symbols.name(a), n = size as usize * 2))
    }

    /// Conditions are tried once, so mistakes show now and not later.
    fn check(&self, a: &Value) -> Result<(), String> {
        match a["condition"].as_str() {
            Some(s) if !s.is_empty() => {
                let r = expr::eval(s, &View { c: &self.amiga, symbols: &self.symbols });
                r.map(|_| ()).or_else(|e| if e.contains("zero") { Ok(()) } else { Err(e) })
            }
            _ => Ok(()),
        }
    }

    fn add_breakpoint(&mut self, a: &Value) -> Answer {
        let k = a["kind"].as_str().unwrap_or("execute");
        let kind = KINDS.iter().find(|x| x.0 == k).map(|x| x.1).ok_or(format!("“{k}” isn’t a kind of breakpoint: {}.", KINDS.map(|k| k.0).join(", ")))?;
        self.check(a)?;
        let mut line = None;
        let address = match kind {
            // A level, or a vector: any, if it isn't said.
            Kind::Interrupt | Kind::Exception => self.number_or(a, "address", 0)?,
            _ => match (a["file"].as_str(), a["line"].as_u64()) {
                (Some(f), Some(l)) => match self.symbols.line_address(f, l as u32) {
                    Some((at, _)) => at,
                    // (It'll have an address when it's been loaded.)
                    None if self.debug.pending.is_some() || self.symbols.is_empty() => {
                        line = Some((f.to_string(), l as u32));
                        0
                    }
                    None => return Err(format!("No code came from line {l} of {f}.")),
                },
                _ => match (self.number(a, "address"), a["address"].as_str(), &self.debug.pending) {
                    // (Nor does a label.)
                    (Err(_), Some(n), Some(p)) if p.program.labels.iter().any(|l| l.0.eq_ignore_ascii_case(n.trim())) => {
                        line = Some((n.trim().to_string(), 0));
                        0
                    }
                    (r, ..) => r?,
                },
            },
        };
        let length = self.number_or(a, "length", 1)?;
        let id = {
            let b = self.debug.add(kind, address, length);
            b.line = line;
            set(b, a);
            b.id
        };
        self.debug.refresh(&mut self.amiga.board);
        let b = self.debug.breakpoints.iter().find(|b| b.id == id).unwrap();
        Ok(self.describe(b))
    }

    fn describe(&self, b: &Breakpoint) -> Value {
        let kind = KINDS.iter().find(|k| k.1 == b.kind).unwrap().0;
        let place = match (b.kind, &b.line) {
            (Kind::Interrupt, _) if b.address == 0 => "any interrupt".into(),
            (Kind::Interrupt, _) => format!("a level {} interrupt", b.address),
            (Kind::Exception, _) if b.address == 0 => "anything going wrong".into(),
            (Kind::Exception, _) => names::vector(b.address as u8),
            (_, Some((label, 0))) => format!("{label}, when it’s loaded"),
            (_, Some((f, l))) => format!("line {l} of {}, when it’s loaded", f.rsplit('/').next().unwrap()),
            _ => self.symbols.name(b.address),
        };
        let l = if b.kind == Kind::Execute && b.line.is_none() { self.symbols.line(b.address).map(|(f, l)| (f.to_string(), l)) } else { b.line.clone().filter(|l| l.1 > 0) };
        json!({
            "id": b.id, "kind": kind, "address": b.address, "length": b.length, "place": place, "condition": b.condition, "log": b.log, "ignore": b.ignore,
            "hits": b.hits, "enabled": b.enabled, "waiting": b.line.is_some(), "file": l.as_ref().map(|l| &l.0), "line": l.as_ref().map(|l| l.1),
        })
    }

    /// Sets what to run to. The machine then has to be run: it stops when it's there.
    fn step(&mut self, a: &Value) -> Answer {
        let c = &self.amiga;
        let (pc, sp) = (c.cpu.pc, c.cpu.a[7]);
        let n = self.number_or(a, "count", 1)?.max(1) as u64;
        let line = self.symbols.line(pc).map(|(f, l)| (f.to_string(), l));
        let i = self.instruction(pc);
        let goal = match a["kind"].as_str().unwrap_or("into") {
            "into" => Goal::Instructions(n),
            // (And a DBcc goes round until it's done.)
            "over" if i.is_call || i.text.starts_with("trap ") || i.text.starts_with("db") && i.target.is_some_and(|t| t <= pc) => Goal::At { pc: pc.wrapping_add(i.length()), sp },
            "over" => Goal::Instructions(1),
            "out" => {
                let stack = debug::call_stack(c);
                let f = stack.get(1).ok_or("It’s not clear where this returns to.")?;
                Goal::Out(f.sp)
            }
            "frame" => Goal::Frame(c.board.agnus.frame + n),
            "scanline" => {
                let line = match a["line"].as_u64() {
                    Some(l) => l as u16,
                    None => c.board.agnus.v + n as u16,
                };
                Goal::Scanline(line % c.board.agnus.lines(), c.board.now)
            }
            "interrupt" => Goal::Interrupt(c.cpu.interrupts),
            "copper" => Goal::Copper(c.board.agnus.cop_at),
            "to" => Goal::At { pc: self.number(a, "address")?, sp: 0 },
            k @ ("line" | "line_over") => match line {
                Some((file, line)) => Goal::Line { file, line, over: k == "line_over", away: None },
                None => return self.step(&json!({"kind": if k == "line" { "into" } else { "over" }})),
            },
            k => return Err(format!("“{k}” isn’t a kind of step.")),
        };
        self.debug.goal = Some(goal);
        self.debug.pass = self.amiga.board.now;
        Ok(Value::Null)
    }

    fn trace(&mut self, a: &Value) -> Answer {
        if let Some(on) = a["on"].as_bool() {
            if on && !self.debug.trace_on {
                self.debug.trace.clear();
            }
            self.debug.trace_on = on;
        }
        let n = self.number_or(a, "count", 100)? as usize;
        let d = &self.debug;
        let lines: Vec<Value> = d.trace.iter().skip(d.trace.len().saturating_sub(n)).map(|t| {
            let i = disasm::disassemble(t.pc, &|a| t.op[(a.wrapping_sub(t.pc) / 2) as usize % 5], &|a| self.symbols.label(a));
            let r = |r: &[u32; 8]| r.iter().map(|v| format!("{v:08X}")).collect::<Vec<_>>().join(" ");
            json!({"address": t.pc, "hex": i.words.iter().map(|w| format!("{w:04X}")).collect::<Vec<_>>().join(" "), "cycle": t.at, "text": i.text, "place": self.symbols.describe(t.pc), "registers": format!("D {}  A {}  SR {:04X}", r(&t.d), r(&t.a), t.sr)})
        }).collect();
        Ok(json!({"on": d.trace_on, "lines": lines, "kept": d.trace.len()}))
    }

    fn profile(&mut self, a: &Value) -> Answer {
        if flag(a, "clear") {
            self.debug.profile.clear();
        }
        if let Some(on) = a["on"].as_bool() {
            self.debug.profile_on = on;
        }
        let d = &self.debug;
        let total: u64 = d.profile.values().map(|p| p.0).sum();
        let max = self.number_or(a, "max", 40)? as usize;
        // By routine: each symbol's, or without symbols, each 256 bytes.
        let mut by: BTreeMap<u32, (u64, u64, String)> = BTreeMap::new();
        for (&at, &(n, count)) in &d.profile {
            let (key, name) = match self.symbols.at(at) {
                Some((s, off)) => (at - off, s.to_string()),
                None => (at & !0xFF, format!("${:06X}", at & !0xFF)),
            };
            let e = by.entry(key).or_insert((0, 0, name));
            e.0 += n;
            e.1 += count as u64;
        }
        let mut v: Vec<_> = by.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1 .0));
        let functions: Vec<Value> = v.iter().take(max).map(|(at, (n, count, name))| json!({
            "address": at, "name": name, "cycles": n, "instructions": count, "percent": *n as f64 * 100.0 / total.max(1) as f64,
        })).collect();
        Ok(json!({"on": d.profile_on, "cycles": total, "functions": functions}))
    }
}

/// What a joystick (or CD32 pad) has on it, in the order of its bits.
pub const STICK: [&str; 12] = ["up", "down", "left", "right", "fire", "fire2", "fire3", "green", "yellow", "play", "back", "forward"];
pub const PORTS: [&str; 5] = ["mouse", "joystick", "cd32", "nothing", "analogue"];

fn state_parts(data: &[u8]) -> Result<(Value, &[u8]), String> {
    let bad = || "That isn’t one of MacAmiga’s saved states.".to_string();
    let r = data.strip_prefix(STATE).ok_or_else(bad)?;
    let n = u32::from_le_bytes(r.get(..4).ok_or_else(bad)?.try_into().unwrap()) as usize;
    let head = serde_json::from_slice(r.get(4..4 + n).ok_or_else(bad)?).map_err(|_| bad())?;
    Ok((head, &r[4 + n..]))
}
fn sync_disc(d: &mut Option<Arc<Disc>>, s: &mut State) {
    let mut there = d.is_some();
    there.sync(s);
    if !there {
        *d = None;
        return;
    }
    let mut x = d.as_ref().map_or_else(Disc::default, |d| (**d).clone());
    let mut adf = if s.loading() { vec![] } else { x.to_adf() };
    s.vec(&mut adf, 1 << 26);
    let mut name = x.name.into_bytes();
    s.vec(&mut name, 10_000);
    x.protected.sync(s);
    x.changed.sync(s);
    let mut file = x.file.unwrap_or_default().into_bytes();
    s.vec(&mut file, 10_000);
    let (protected, changed) = (x.protected, x.changed);
    *d = Disc::from_adf(&adf).ok().map(|mut y| {
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (y.protected, y.changed, y.name, y.file) = (protected, changed, text(&name), Some(text(&file)).filter(|f| !f.is_empty()));
        Arc::new(y)
    });
}

fn sum(d: &Disc) -> u32 {
    let mut c = flate2::Crc::new();
    c.update(&d.data);
    for (t, r) in &d.raw {
        c.update(&t.to_le_bytes());
        c.update(&r.data);
    }
    c.sum()
}

// MARK: Discs

/// An empty floppy: formatted, and bootable, unless it's asked not to be.
fn blank(a: &Value, high: bool) -> Result<Disc, String> {
    let label = a["label"].as_str().unwrap_or("Empty");
    let kind = match a["format"].as_str().unwrap_or("ofs") {
        "ofs" => fs::OFS,
        "ffs" => fs::FFS,
        "none" => return Ok(Disc::blank(high)),
        x => return Err(format!("A disc’s format can be ofs, ffs or none, not {x}.")),
    };
    let blocks = if high { 3520 } else { 1760 };
    let mut b = vec![0u8; blocks as usize * 512];
    Volume::format(&mut b, &Place::floppy(blocks, kind), label)?;
    if a["bootable"].as_bool().unwrap_or(true) {
        fs::install(&mut b);
        b[3] = kind as u8;
        fs::seal_boot(&mut b);
    }
    Disc::from_adf(&b)
}
fn floppy_place(b: &[u8]) -> Result<Place, String> {
    if b.starts_with(b"UAE") {
        return Err("Its format’s its own, so there are no files to get at.".into());
    }
    fs::places(&b.to_vec(), b.len() as u64 / 512).into_iter().next().ok_or("It isn’t an AmigaDOS disc.".into())
}
/// Adds, deletes, renames, or makes a drawer.
fn edit(v: &mut Volume, what: &str, a: &Value) -> Result<(), String> {
    match what {
        "add" => {
            let paths: Vec<String> = match &a["from"] {
                Value::String(s) => vec![s.clone()],
                Value::Array(l) => l.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
                _ => return Err("It needs “from”: a file on the Mac, or several.".into()),
            };
            let mut files = media::gather(&paths)?;
            if let (Some(n), [f]) = (a["file"].as_str(), &mut files[..]) {
                f.name = n.into();
            }
            media::put(v, &files, a["within"].as_str().unwrap_or(""))?;
        }
        "write" => v.write_file(text(a, "file")?, &fs::to_latin(text(a, "text")?), None, 0)?,
        "delete" => v.delete(text(a, "file")?)?,
        "rename" => v.rename(a["file"].as_str().unwrap_or(""), text(a, "name")?)?,
        "folder" => {
            v.make_directory(text(a, "file")?)?;
        }
        x => return Err(format!("A disc can’t “{x}”.")),
    }
    Ok(())
}
/// A file, or a drawer and all that's in it, from a disc to the Mac.
fn extract(v: &Volume, a: &Value) -> Answer {
    let name = text(a, "file")?.trim_matches('/');
    let all = v.tree()?;
    let inside: Vec<_> = all.iter().filter(|e| name.is_empty() || e.path.len() > name.len() && e.path.as_bytes()[name.len()] == b'/' && e.path[..name.len()].eq_ignore_ascii_case(name)).collect();
    let is_drawer = name.is_empty() || all.iter().any(|e| e.directory && e.path.eq_ignore_ascii_case(name));
    let Some(to) = a["to"].as_str() else {
        let b = v.read_file(name)?;
        return Ok(json!({"size": b.len(), "text": fs::latin(&b)}));
    };
    let bad = |e: std::io::Error| e.to_string();
    if !is_drawer {
        let b = v.read_file(name)?;
        std::fs::write(to, &b).map_err(bad)?;
        return Ok(json!({"size": b.len(), "files": 1}));
    }
    let to = Path::new(to);
    std::fs::create_dir_all(to).map_err(bad)?;
    let mut n = 0;
    for e in inside {
        // (A name on a disc mustn't lead anywhere else.)
        let rest = e.path[name.len()..].trim_start_matches('/');
        let safe: std::path::PathBuf = rest.split('/').map(|p| if p == ".." || p == "." { "_".into() } else { p.replace('\0', "_") }).collect();
        let out = to.join(safe);
        if e.directory {
            std::fs::create_dir_all(&out).map_err(bad)?;
        } else {
            std::fs::write(&out, v.read_file(&e.path)?).map_err(bad)?;
            n += 1;
        }
    }
    Ok(json!({"files": n}))
}

fn describe_rom(r: &rom::Info) -> Value {
    json!({"name": r.name, "version": r.version, "revision": r.revision, "models": r.models, "crc": r.crc, "extended": r.extended, "sound": r.sound, "size": r.size, "known": rom::is_known(r)})
}

/// Commands that don't need a machine.
pub fn lone_command(name: &str, a: &Value) -> Answer {
    match name {
        // What a file is, and what's in it.
        "look" => {
            let p = text(a, "path")?;
            let big = std::fs::metadata(p).map_err(|e| e.to_string())?.len() > 64 << 20;
            if big {
                return Ok(inspect::hard_disc(&HardDisc::open(p)?, true));
            }
            let (n, d) = media::read(p)?;
            let v = match media::recognise(&n, &d, a["member"].as_str())? {
                Media::Discs(d) => {
                    let mut v = inspect::disc(&d[0]);
                    v["discs"] = d.iter().map(|d| json!(d.name)).collect();
                    v
                }
                Media::HardDisc => inspect::hard_disc(&HardDisc::open(p)?, true),
                Media::Program(b) => {
                    let h = hunk::read(&b)?;
                    json!({"kind": "program", "sections": h.sections.iter().map(|s| json!({"kind": format!("{:?}", s.kind).to_lowercase(), "chip": s.chip, "size": s.size})).collect::<Vec<_>>(), "symbols": h.labels.len()})
                }
                Media::Source => json!({"kind": "source"}),
                Media::Files(f) => json!({"kind": "files", "files": f.iter().map(|f| json!({"path": f.name, "size": f.data.len()})).collect::<Vec<_>>(), "runs": media::main_program(&f)}),
                Media::State => merge(state_parts(&d)?.0, json!({"kind": "state"})),
                Media::Rom => merge(lone_command("rom", a)?, json!({"kind": "rom"})),
            };
            Ok(merge(v, json!({"name": n})))
        }
        "new_disc" => {
            std::fs::write(text(a, "path")?, blank(a, flag(a, "highDensity"))?.to_adf()).map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        // A hard disc with one partition, and files on it if any are given (or an archive of them).
        "new_hard_disc" => {
            let p = text(a, "path")?;
            let mut files = vec![];
            if let Some(l) = a["files"].as_array() {
                let paths: Vec<String> = l.iter().filter_map(|x| x.as_str().map(String::from)).collect();
                for x in paths {
                    let archive = !Path::new(&x).is_dir() && media::read(&x).is_ok_and(|(_, d)| archive::is_archive(&d));
                    if archive {
                        files.extend(archive::files(&media::read(&x)?.1)?);
                    } else {
                        files.extend(media::gather(&[x])?);
                    }
                }
            }
            let needed: u64 = files.iter().map(|f| f.data.len() as u64 * 101 / 100 + 1536).sum::<u64>() / 1_000_000 + 2;
            let mb = a["megabytes"].as_u64().unwrap_or(20).clamp(1, 2000).max(needed);
            // 32 blocks to a cylinder, and a table in front.
            let blocks = (mb * 1_048_576 / 512 / 32 * 32) as u32;
            let kind = if a["format"].as_str() == Some("ofs") { fs::OFS } else { fs::FFS };
            let mut image = crate::rdb::table(blocks as u64, kind);
            let first = image.len() as u64 / 512;
            image.resize((first + blocks as u64) as usize * 512, 0);
            let place = Place { first, ..Place::floppy(blocks, kind) };
            let mut v = Volume::format(&mut image, &place, a["label"].as_str().unwrap_or("Hard Disc"))?;
            let n = media::put(&mut v, &files, "")?;
            std::fs::write(p, image).map_err(|e| e.to_string())?;
            Ok(json!({"megabytes": mb, "files": n}))
        }
        // Things to do with an image that isn't in a machine.
        "image" => {
            let p = text(a, "path")?;
            let what = a["do"].as_str().unwrap_or("look");
            let (n, d) = if std::fs::metadata(p).map_err(|e| e.to_string())?.len() > 64 << 20 { (String::new(), vec![]) } else { media::read(p)? };
            if d.is_empty() || matches!(media::recognise(&n, &d, None)?, Media::HardDisc) {
                let mut h = HardDisc::open(p)?;
                let blocks = h.blocks();
                let place = fs::places(&h, blocks).into_iter().nth(a["partition"].as_u64().unwrap_or(0) as usize);
                if what != "look" {
                    let place = place.ok_or("There’s no such partition.")?;
                    let mut v = Volume::open(&mut h, &place)?;
                    if what == "extract" {
                        return extract(&v, a);
                    }
                    edit(&mut v, what, a)?;
                    h.save()?;
                }
                return Ok(inspect::hard_disc(&h, true));
            }
            let Some(r) = media::disc(&n, &d) else { return Err("That isn’t a disc image.".into()) };
            let mut disc = r?;
            if what != "look" {
                let mut b = disc.to_adf();
                let place = floppy_place(&b)?;
                let mut v = Volume::open(&mut b, &place)?;
                if what == "extract" {
                    return extract(&v, a);
                }
                if media::extension(p) != "adf" {
                    return Err("Only plain ADFs can be changed: compressed ones can only be read.".into());
                }
                edit(&mut v, what, a)?;
                std::fs::write(p, &b).map_err(|e| e.to_string())?;
                disc = Disc::from_adf(&b)?;
                disc.name = media::stem(&n);
            }
            Ok(inspect::disc(&disc))
        }
        "rom" => {
            let p = text(a, "path")?;
            let b = read_rom(p)?;
            Ok(describe_rom(&rom::identify(&b)))
        }
        // Finds ROMs in files, folders and archives, and copies them into a folder.
        "add_roms" => {
            let paths: Vec<String> = a["paths"].as_array().map(|l| l.iter().filter_map(|p| p.as_str().map(String::from)).collect()).unwrap_or_default();
            let r = crate::roms::add(&paths, Path::new(text(a, "folder")?))?;
            Ok(json!({"found": r.found.iter().map(|f| merge(describe_rom(&f.info), json!({"origin": f.origin, "file": f.file, "had": f.had}))).collect::<Vec<_>>(),
                "rejected": r.rejected.iter().map(|(n, w)| json!({"name": n, "why": w})).collect::<Vec<_>>(), "key": r.key}))
        }
        "models" => Ok(MODELS.iter().map(|m| json!({"name": m.name, "title": m.title, "year": m.year, "about": m.about, "kickstarts": m.kickstarts, "config": describe_config(&Config::model(m.name).unwrap())})).collect()),
        "config" => Ok(describe_config(&config(a)?)),
        "state_info" => {
            let d = std::fs::read(text(a, "path")?).map_err(|e| e.to_string())?;
            Ok(state_parts(&d)?.0)
        }
        "keys" => Ok(keys::KEYS.iter().map(|k| json!({"name": k.0, "code": k.1})).collect::<Value>()),
        "character" => Ok(json!(text(a, "text")?.chars().map(|c| keys::for_character(c).map(|k| json!({"code": k.0, "shift": k.1}))).collect::<Vec<_>>())),
        _ => Err(format!("There’s no “{name}” command.")),
    }
}

fn drive(a: &Value) -> usize {
    match &a["drive"] {
        Value::String(s) => s.to_lowercase().trim_start_matches("df").trim_end_matches(':').parse().unwrap_or(0).min(3),
        v => v.as_u64().unwrap_or(0).min(3) as usize,
    }
}
fn merge(mut a: Value, b: Value) -> Value {
    if let (Some(a), Value::Object(b)) = (a.as_object_mut(), b) {
        a.extend(b);
    }
    a
}
fn set(b: &mut Breakpoint, a: &Value) {
    if let Some(s) = a["condition"].as_str() {
        b.condition = s.trim().into();
    }
    if let Some(s) = a["log"].as_str() {
        b.log = s.into();
    }
    if let Some(n) = a["ignore"].as_u64() {
        b.ignore = n as u32;
    }
    if let Some(v) = a["enabled"].as_bool() {
        b.enabled = v;
    }
    if let Some(v) = a["hits"].as_u64() {
        b.hits = v as u32;
    }
}
fn reason(r: &Reason) -> Value {
    json!({"kind": r.kind, "text": r.text, "breakpoint": r.breakpoint})
}
fn text<'a>(a: &'a Value, key: &str) -> Result<&'a str, String> {
    a[key].as_str().ok_or(format!("It needs “{key}”."))
}
fn flag(a: &Value, key: &str) -> bool {
    a[key].as_bool().unwrap_or(false)
}
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02X}")).collect()
}
pub fn unhex(s: &str) -> Option<Vec<u8>> {
    let d: Vec<u8> = s.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    (d.len() % 2 == 0).then(|| d.chunks(2).map(|p| p[0] << 4 | p[1]).collect())
}
