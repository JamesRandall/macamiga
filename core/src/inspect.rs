//! What's inside the machine, for the debugger's windows and for agents: as JSON, and as the text on the screen.

use crate::agnus::OWNERS;
use crate::cpu;
use crate::floppy::Disc;
use crate::hd::HardDisc;
use crate::machine::{Amiga, MODELS};
use crate::symbols::Symbols;
use crate::{fs, names};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

pub fn registers(c: &Amiga) -> Value {
    let z = &c.cpu;
    let mut v = Map::new();
    for i in 0..8 {
        v.insert(format!("d{i}"), json!(z.d[i]));
        v.insert(format!("a{i}"), json!(z.a[i]));
    }
    let (usp, isp, msp) = z.stacks();
    let flags: String = [(z.x, 'X'), (z.n, 'N'), (z.z, 'Z'), (z.v, 'V'), (z.c, 'C')].iter().map(|(b, n)| if *b { *n } else { '·' }).collect();
    for (n, x) in [("pc", json!(z.pc)), ("sr", json!(z.sr())), ("usp", json!(usp)), ("ssp", json!(isp)), ("flags", json!(flags)), ("supervisor", json!(z.s)), ("interruptMask", json!(z.mask)), ("stopped", json!(z.stopped)), ("halted", json!(z.halted)), ("model", json!(cpu::MODELS[z.model as usize].0))] {
        v.insert(n.into(), x);
    }
    if z.model >= cpu::Model::M68010 {
        v.insert("vbr".into(), json!(z.vbr));
    }
    if z.is_020() {
        v.insert("cacr".into(), json!(z.cacr));
        v.insert("msp".into(), json!(msp));
    }
    if let Some(f) = &z.fpu {
        v.insert("fp".into(), f.fp.iter().map(|x| json!(format!("{:?}", x.to_f64()))).collect());
        v.insert("fpcr".into(), json!(f.control));
        v.insert("fpsr".into(), json!(f.status));
    }
    Value::Object(v)
}

/// One of the chips' registers: as it reads, or if it can't be read, as it was last written.
pub fn custom_value(c: &Amiga, r: u16) -> u16 {
    match r {
        0x002..=0x01E if !matches!(r, 0x008) => c.board.custom_peek(r),
        0x07C => c.board.custom_peek(r),
        0x096 => c.board.agnus.dmacon,
        0x09A => c.board.paula.intena,
        0x09C => c.board.paula.intreq,
        0x09E => c.board.paula.adkcon,
        _ => {
            let a = &c.board.agnus;
            let half = |v: u32| if r & 2 == 0 { (v >> 16) as u16 } else { v as u16 };
            match r {
                0x080..=0x082 => half(a.cop1lc),
                0x084..=0x086 => half(a.cop2lc),
                0x0E0..=0x0FE => half(a.bplpt[(r as usize - 0xE0) / 4]),
                0x120..=0x13E => half(a.sprpt[(r as usize - 0x120) / 4]),
                0x180..=0x1BE => c.board.denise.colour((r as usize - 0x180) / 2),
                _ => c.board.written[r as usize / 2 & 255],
            }
        }
    }
}
pub fn customs(c: &Amiga) -> Value {
    names::custom_names().iter().enumerate().filter(|(_, n)| **n != "-").map(|(i, n)| json!({"name": n, "address": 0xDF_F000 + i * 2, "value": custom_value(c, i as u16 * 2)})).collect()
}

const INTERRUPTS: [&str; 14] = ["TBE", "DSKBLK", "SOFT", "PORTS", "COPER", "VERTB", "BLIT", "AUD0", "AUD1", "AUD2", "AUD3", "RBF", "DSKSYN", "EXTER"];
const DMA: [&str; 11] = ["AUD0", "AUD1", "AUD2", "AUD3", "DISK", "SPRITE", "BLITTER", "COPPER", "BITPLANE", "ALL", "BLTPRI"];
fn bits(v: u16, n: &[&str]) -> Vec<String> {
    n.iter().enumerate().filter(|(i, _)| v >> i & 1 != 0).map(|(_, n)| n.to_string()).collect()
}

pub fn hardware(c: &Amiga) -> Value {
    let b = &c.board;
    let a = &b.agnus;
    let p = &b.paula;
    let d = &b.denise;
    let z = &b.blitter;
    let clock = c.config.cck();
    let con = a.bplcon0;
    let aga = c.config.chipset == crate::agnus::Chipset::Aga;
    let planes = a.planes();
    let resolution = ["lores", "hires", "superhires"][a.resolution().min(2)];
    let mode = if con & 0x800 != 0 && planes >= 5 { if planes == 8 { "HAM8" } else { "HAM" } } else if con & 0x400 != 0 { "dual playfield" } else if planes == 6 && con & 0x40 == 0 && !aga { "half-brite" } else { "" };
    let cia = |i: usize| {
        let x = &b.cia[i];
        json!({"pra": x.pra, "prb": x.prb, "ddra": x.ddra, "ddrb": x.ddrb, "timerA": x.ta, "timerB": x.tb, "latchA": x.la, "latchB": x.lb, "cra": x.cra, "crb": x.crb, "tod": x.tod, "alarm": x.alarm, "icr": x.icr, "mask": x.imr, "sdr": x.sdr})
    };
    let mut use_of = [0u32; 9];
    let lines = a.lines() as usize;
    for o in &b.owners[..crate::agnus::LINE * lines.min(crate::agnus::LINES)] {
        use_of[*o as usize % 9] += 1;
    }
    let total: u32 = use_of.iter().sum::<u32>().max(1);
    json!({
        "beam": {"v": a.v, "h": a.h, "frame": a.frame, "lines": lines, "clocks": a.line_length(), "longFrame": a.lof},
        "dma": {"value": a.dmacon, "on": bits(a.dmacon, &DMA), "use": OWNERS.iter().zip(use_of).map(|(n, k)| (n.to_string(), json!(k as f64 / total as f64))).collect::<Map<_, _>>()},
        "interrupts": {"enabled": bits(p.intena, &INTERRUPTS), "requested": bits(p.intreq, &INTERRUPTS), "master": p.intena & 0x4000 != 0, "level": p.interrupt_level()},
        "display": {
            "planes": planes, "resolution": resolution, "mode": mode, "interlaced": con & 4 != 0, "bplcon0": con, "bplcon1": d.bplcon1, "bplcon2": d.bplcon2, "bplcon3": d.bplcon3, "bplcon4": d.bplcon4, "fmode": a.fmode,
            "pointers": a.bplpt[..planes.max(6) as usize], "modulo1": a.bplmod[0], "modulo2": a.bplmod[1], "fetchStart": a.ddfstrt, "fetchStop": a.ddfstop, "windowStart": a.diwstrt, "windowStop": a.diwstop,
            "colours": (0..if aga { 256 } else { 32 }).map(|i| d.colours[i]).collect::<Vec<_>>(),
        },
        "sprites": (0..8).map(|i| {
            let (_, attached, data, armed) = d.sprite(i);
            let [x, top, height, at] = a.shown[i];
            let width = [16, 32, 32, 64][(a.fmode >> 2 & 3) as usize];
            json!({"x": x, "top": top, "bottom": top + height, "width": width, "attached": attached, "armed": armed, "pointer": a.sprpt[i], "picture": at, "dataA": data[0], "dataB": data[1]})
        }).collect::<Vec<_>>(),
        "copper": {"list1": a.cop1lc, "list2": a.cop2lc, "at": a.cop_at, "state": format!("{:?}", a.cop), "danger": a.copcon},
        "blitter": {"busy": z.busy, "zero": z.zero, "bltcon0": b.written[0x20], "bltcon1": b.written[0x21], "a": z.pt[0], "b": z.pt[1], "c": z.pt[2], "d": z.pt[3], "modulos": z.modulo, "firstMask": z.first_mask, "lastMask": z.last_mask, "width": z.width, "height": z.height, "blits": z.blits, "words": z.words},
        "audio": (0..4).map(|i| {
            let x = &p.channels[i];
            json!({"on": a.dmacon >> i & 1 != 0 && a.dmacon & 0x200 != 0, "location": x.location, "pointer": x.pointer, "length": x.length, "period": x.period, "volume": x.volume.min(64), "hertz": if x.period > 0 { clock / x.period as f64 } else { 0.0 }, "muted": p.muted >> i & 1 != 0})
        }).collect::<Vec<_>>(),
        "filter": !b.led, "adkcon": p.adkcon,
        "ciaA": cia(0), "ciaB": cia(1),
        "floppies": b.floppies.drives.iter().map(|d| json!({"fitted": d.present, "cylinder": d.cylinder, "motor": d.motor, "disc": d.disc.is_some()})).collect::<Vec<_>>(),
    })
}

/// A copper list as text: from an address, until it ends.
pub fn copper_list(c: &Amiga, from: u32, symbols: &Symbols, max: usize) -> Vec<Value> {
    let b = &c.board;
    let mut out = vec![];
    let mut at = from & b.chip_mask & !1;
    while out.len() < max {
        let (w1, w2) = (b.chip16(at), b.chip16(at + 2));
        let mut end = false;
        let mut colour = None;
        let text = if w1 & 1 == 0 {
            let r = w1 & 0x1FE;
            colour = (0x180..=0x1BE).contains(&r).then_some(w2);
            let n = names::custom(r).map_or(format!("${r:03X}"), String::from);
            format!("move #${w2:04X},{n}")
        } else {
            let (v, h) = (w1 >> 8, w1 & 0xFE);
            let (mv, mh) = (w2 >> 8 & 0x7F, w2 & 0xFE);
            let place = format!("line {v}{}, clock ${h:02X}{}", if mv == 0x7F { String::new() } else { format!(" (mask ${mv:02X})") }, if mh == 0xFE { String::new() } else { format!(" (mask ${mh:02X})") });
            let blit = if w2 & 0x8000 == 0 { ", and the blitter" } else { "" };
            if w2 & 1 == 0 {
                end = w1 == 0xFFFF && w2 == 0xFFFE;
                if end { "end".into() } else { format!("wait {place}{blit}") }
            } else {
                format!("skip if past {place}{blit}")
            }
        };
        let mut v = json!({"address": at, "hex": format!("{w1:04X} {w2:04X}"), "text": text, "current": at == b.agnus.cop_at});
        if let Some(c) = colour {
            v["colour"] = json!(c);
        }
        if let Some(s) = symbols.exact(at) {
            v["symbol"] = json!(s);
        }
        out.push(v);
        at = (at + 4) & b.chip_mask;
        if end {
            break;
        }
    }
    out
}

pub fn machine(c: &Amiga) -> Value {
    let k = &c.config;
    let m = MODELS.iter().find(|m| m.name == k.model);
    let mut v = crate::session::describe_config(k);
    v["title"] = json!(m.map_or("Amiga", |m| m.title));
    v["hardDiscs"] = c.hard_discs().iter().map(|d| hard_disc(d, false)).collect();
    v["memory"] = json!(memory_map(c));
    v
}

pub fn memory_map(c: &Amiga) -> Vec<Value> {
    let b = &c.board;
    let mut out = vec![];
    let mut put = |name: &str, at: u32, n: usize| {
        if n > 0 {
            out.push(json!({"name": name, "address": at, "size": n}));
        }
    };
    put("Chip memory", 0, b.chip.len());
    for x in &b.cards {
        if let Some(at) = x.base {
            put(x.name, at, x.size as usize);
        }
    }
    put("Slow memory", 0xC0_0000, b.slow.len());
    put("CIA B", 0xBF_D000, 0x1000);
    put("CIA A", 0xBF_E001, 0x1000);
    put("Custom chips", 0xDF_F000, 0x200);
    put("Extended ROM", b.extended_at, b.extended.len());
    put("Kickstart ROM", if b.rom.len() > 0x40000 { 0xF8_0000 } else { 0xFC_0000 }, b.rom.len().min(0x80000));
    put("32-bit memory", 0x0800_0000 - b.board_ram.len() as u32, b.board_ram.len());
    put("Processor card memory", 0x0800_0000, b.cpu_ram.len());
    out
}

fn string(c: &Amiga, a: u32) -> String {
    let b = &c.board;
    let mut s = String::new();
    if a == 0 || !b.is_memory(a) {
        return s;
    }
    for i in 0..60 {
        match b.peek8(a.wrapping_add(i)) {
            0 => break,
            v => s.push(v as char),
        }
    }
    s.trim_end().into()
}
/// Exec's base, if there seems to be one.
pub fn exec_base(c: &Amiga) -> Option<u32> {
    let e = c.board.peek32(4);
    // (It keeps its complement, to be checked.)
    (e & 1 == 0 && c.board.is_memory(e) && c.board.peek32(e + 38) == !e).then_some(e)
}
fn list(c: &Amiga, head: u32) -> Vec<u32> {
    let mut out = vec![];
    let mut n = c.board.peek32(head);
    while out.len() < 500 && c.board.is_memory(n) {
        let next = c.board.peek32(n);
        if next == 0 {
            break;
        }
        out.push(n);
        n = next;
    }
    out
}
/// What library an address is the base of.
pub fn library(c: &Amiga, a: u32) -> Option<String> {
    if a & 1 != 0 || !c.board.is_memory(a) {
        return None;
    }
    let n = string(c, c.board.peek32(a + 10));
    (n.ends_with(".library") || n.ends_with(".device") || n.ends_with(".resource")).then_some(n)
}
/// What the operating system has: tasks, libraries and memory.
pub fn system(c: &Amiga) -> Value {
    let Some(e) = exec_base(c) else { return Value::Null };
    let b = &c.board;
    let current = b.peek32(e + 276);
    let task = |t: u32, state: &str| {
        // (A process may be running a command, which has a better name.)
        let mut name = string(c, b.peek32(t + 10));
        if b.peek8(t + 8) == 13 {
            let cli = b.peek32(t + 172) << 2;
            if cli != 0 && b.is_memory(cli) {
                let n = b.peek32(cli + 16) << 2;
                let k = b.peek8(n) as u32;
                let command: String = (1..=k.min(60)).map(|i| b.peek8(n + i) as char).collect();
                if k > 0 && b.is_memory(n) {
                    name = format!("{name} ({command})");
                }
            }
        }
        json!({"address": t, "name": name, "state": state, "priority": b.peek8(t + 9) as i8, "process": b.peek8(t + 8) == 13, "stack": b.peek32(t + 54), "stackLower": b.peek32(t + 58), "stackUpper": b.peek32(t + 62), "waiting": b.peek32(t + 22)})
    };
    let mut tasks = vec![];
    if b.is_memory(current) {
        tasks.push(task(current, "running"));
    }
    tasks.extend(list(c, e + 406).into_iter().map(|t| task(t, "ready")));
    tasks.extend(list(c, e + 420).into_iter().map(|t| task(t, "waiting")));
    let nodes = |head: u32| list(c, e + head).into_iter().map(|n| json!({"address": n, "name": string(c, b.peek32(n + 10)), "version": b.peek16(n + 20), "revision": b.peek16(n + 22), "users": b.peek16(n + 32)})).collect::<Vec<_>>();
    let memory: Vec<Value> = list(c, e + 322).into_iter().map(|m| json!({"name": string(c, b.peek32(m + 10)), "from": b.peek32(m + 20), "to": b.peek32(m + 24), "free": b.peek32(m + 28), "chip": b.peek16(m + 14) & 2 != 0})).collect();
    json!({"execBase": e, "version": b.peek16(e + 20), "revision": b.peek16(e + 34), "tasks": tasks, "libraries": nodes(378), "devices": nodes(350), "resources": nodes(336), "memory": memory})
}

// MARK: Discs

pub fn entries(v: &fs::Volume) -> Value {
    v.tree().unwrap_or_default().iter().take(20_000).map(|e| json!({"path": e.path, "directory": e.directory, "size": e.length, "date": e.date, "flags": e.flags(), "comment": e.comment})).collect()
}
pub fn volume(dev: &mut dyn fs::Device, p: &fs::Place, files: bool) -> Value {
    let mut out = json!({"device": p.name, "format": p.kind_name(), "bytes": p.blocks as u64 * p.sectors as u64 * 512, "boots": p.boot, "readable": false});
    match fs::Volume::open(dev, p) {
        Ok(mut v) => {
            out["readable"] = json!(true);
            out["name"] = json!(v.name().unwrap_or_default());
            if let Ok((free, all)) = v.space() {
                out["free"] = json!(free);
                out["capacity"] = json!(all);
            }
            if files {
                out["files"] = entries(&v);
            }
        }
        Err(e) => out["why"] = json!(e),
    }
    out
}
pub fn disc(d: &Disc) -> Value {
    let mut data = d.to_adf();
    let blocks = data.len() as u64 / 512;
    let boots = crate::media::boots(&data);
    let mut v = match fs::places(&data, blocks).first().cloned() {
        Some(p) => volume(&mut data, &p, true),
        None => json!({"readable": false, "format": "Its own", "why": "It isn’t an AmigaDOS disc: whatever’s on it looks after itself."}),
    };
    v["kind"] = json!("disc");
    v["label"] = json!(d.name);
    v["boots"] = json!(boots);
    v["highDensity"] = json!(d.high_density());
    v["protected"] = json!(d.protected);
    v["changed"] = json!(d.changed);
    v
}
pub fn hard_disc(d: &HardDisc, files: bool) -> Value {
    let mut d = d.clone();
    let blocks = d.blocks();
    let places = fs::places(&d, blocks);
    let partitions: Vec<Value> = places.iter().map(|p| volume(&mut d, p, files)).collect();
    json!({"kind": "hardDisc", "name": d.name, "path": d.path, "bytes": blocks * 512, "readOnly": d.read_only, "unsaved": d.unsaved(), "partitions": partitions})
}

// MARK: The text on the screen

type Font = HashMap<u64, char>;
/// Topaz, or whatever the machine's using, as shapes eight dots square.
fn font(c: &Amiga) -> Option<Font> {
    let b = &c.board;
    let e = exec_base(c)?;
    let graphics = list(c, e + 378).into_iter().find(|l| string(c, b.peek32(l + 10)) == "graphics.library")?;
    let mut fonts = vec![b.peek32(graphics + 154)];
    fonts.extend(list(c, graphics + 140));
    let mut out = Font::new();
    for f in fonts {
        let (height, wide) = (b.peek16(f + 20) as u32, b.peek16(f + 24));
        if !b.is_memory(f) || wide != 8 || !(8..=9).contains(&height) {
            continue;
        }
        let (low, high) = (b.peek8(f + 32), b.peek8(f + 33));
        let (data, modulo, at) = (b.peek32(f + 34), b.peek16(f + 38) as u32, b.peek32(f + 40));
        if !b.is_memory(data) || !b.is_memory(at) {
            continue;
        }
        for ch in (low..=high).rev() {
            let l = b.peek32(at + (ch - low) as u32 * 4);
            let (from, n) = (l >> 16, l & 0xFFFF);
            if n == 0 || n > 8 {
                continue;
            }
            let mut g = 0u64;
            for y in 0..8 {
                let a = data + y * modulo + from / 8;
                let w = (b.peek8(a) as u16) << 8 | b.peek8(a + 1) as u16;
                g = g << 8 | (w << (from % 8) >> 8 & (0xFF00 >> n & 0xFF)) as u64;
            }
            if g != 0 && (ch as char).is_ascii_graphic() || ch > 0xA0 {
                out.insert(g, ch as char);
            }
        }
    }
    out.remove(&0);
    (!out.is_empty()).then_some(out)
}

pub fn screen_text(c: &Amiga) -> Vec<String> {
    let Some(font) = font(c) else { return vec![] };
    let f = &c.board.denise.finished;
    let k = f.width / 912;
    let mut found: HashMap<(usize, usize), char> = HashMap::new();
    let (rows, step) = if f.interlaced { (f.lines * 2, 1) } else { (f.lines, 2) };
    // In hires, and then lores, dots.
    for dot in [1usize, 2] {
        let w = 912 / dot;
        let at = |x: usize, y: usize| f.pixels[y * step * f.width + x * dot * k];
        // Text is all of one colour, so look for shapes in each of those there are.
        let mut colours: HashMap<u32, usize> = HashMap::new();
        for y in 0..rows {
            for x in (0..w).step_by(3) {
                *colours.entry(at(x, y)).or_default() += 1;
            }
        }
        let mut common: Vec<_> = colours.into_iter().collect();
        common.sort_by_key(|c| std::cmp::Reverse(c.1));
        for (colour, _) in common.into_iter().take(12) {
            let mut lines: Vec<Vec<u8>> = vec![vec![0; w]; 8];
            for y in 0..rows {
                // Each row as the eight dots from every place along it.
                let mut l = std::mem::take(&mut lines[y % 8]);
                let mut v = 0u8;
                for x in (0..w).rev() {
                    v = v >> 1 | if at(x, y) == colour { 0x80 } else { 0 };
                    l[x] = v;
                }
                lines[y % 8] = l;
                if y < 7 {
                    continue;
                }
                let top = y - 7;
                let r: [&[u8]; 8] = std::array::from_fn(|i| &lines[(top + i) % 8][..]);
                for x in 0..w - 8 {
                    let g = r.iter().fold(0u64, |g, r| g << 8 | r[x] as u64);
                    if g != 0 {
                        if let Some(ch) = font.get(&g) {
                            found.entry((top, x * dot)).or_insert(*ch);
                        }
                    }
                }
            }
        }
        if found.len() > 3 {
            // Into lines: characters that are eight dots apart.
            let mut keys: Vec<_> = found.keys().copied().collect();
            keys.sort();
            let wide = 8 * dot;
            let plain = |c: char| !c.is_ascii_alphanumeric();
            // (Dots and dashes on their own are more likely part of a picture.)
            let near = |y: usize, x: usize| (1..4).any(|n| [x.wrapping_sub(n * wide), x + n * wide].iter().any(|x| found.get(&(y, *x)).is_some_and(|c| !plain(*c))));
            let mut out: Vec<(usize, String, usize)> = vec![];
            for (y, x) in keys {
                let ch = found[&(y, x)];
                if plain(ch) && !near(y, x) || !plain(ch) && !(1..12).any(|n| found.contains_key(&(y, x + n * wide)) || x >= n * wide && found.contains_key(&(y, x - n * wide))) {
                    continue;
                }
                if out.last().is_some_and(|l| l.0 == y && x < l.2) {
                    continue;
                }
                match out.last_mut().filter(|l| l.0 == y && (x - l.2) % wide == 0) {
                    Some(l) => {
                        l.1.extend(std::iter::repeat_n(' ', (x - l.2) / wide));
                        l.1.push(ch);
                        l.2 = x + wide;
                    }
                    None => {
                        // (Keeping the margin.)
                        let margin = x.saturating_sub(252) / wide;
                        out.push((y, " ".repeat(margin) + &ch.to_string(), x + wide));
                    }
                }
            }
            return out.into_iter().map(|l| l.1).collect();
        }
        found.clear();
    }
    vec![]
}
