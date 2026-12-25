//! vats FOLDER OUT [SUFFIX]: runs vAmigaTS's discs and compares each with its reference picture.
use amiga_core::*;
use std::sync::{Arc, Mutex, atomic::*};

/// A PackBits TIFF, as vAmiga writes them: width 716, two hires pixels... of RGB.
fn tiff(d: &[u8]) -> Option<(usize, usize, Vec<u32>)> {
    let be = &d[..2] == b"MM";
    let u16le = |a: usize| { let v = [d[a], d[a + 1]]; (if be { u16::from_be_bytes(v) } else { u16::from_le_bytes(v) }) as usize };
    let u32le = |a: usize| { let v = [d[a], d[a + 1], d[a + 2], d[a + 3]]; (if be { u32::from_be_bytes(v) } else { u32::from_le_bytes(v) }) as usize };
    let ifd = u32le(4);
    let (mut w, mut h, mut offs, mut counts, mut spp, mut comp) = (0, 0, vec![], vec![], 3, 1);
    for i in 0..u16le(ifd) {
        let e = ifd + 2 + i * 12;
        let (tag, ty, n) = (u16le(e), u16le(e + 2), u32le(e + 4));
        let sz = if ty == 3 { 2 } else { 4 };
        let at = if n * sz > 4 { u32le(e + 8) } else { e + 8 };
        let get = |k: usize| if ty == 3 { u16le(at + k * 2) } else { u32le(at + k * 4) };
        match tag { 256 => w = get(0), 257 => h = get(0), 259 => comp = get(0), 273 => offs = (0..n).map(get).collect(), 277 => spp = get(0), 279 => counts = (0..n).map(get).collect(), _ => {} }
    }
    let mut out = vec![];
    for (o, c) in offs.iter().zip(&counts) {
        let s = &d[*o..*o + *c];
        if comp == 1 { out.extend(s); continue }
        let mut i = 0;
        while i < s.len() {
            let n = s[i] as i8; i += 1; if i >= s.len() { break }
            if n >= 0 { out.extend(&s[i..(i + n as usize + 1).min(s.len())]); i += n as usize + 1 } else if n != -128 { out.extend(std::iter::repeat_n(s[i], (1 - n as i32) as usize)); i += 1 }
        }
    }
    Some((w, h, out.chunks_exact(spp).map(|p| 0xFF00_0000 | (p[2] as u32) << 16 | (p[1] as u32) << 8 | p[0] as u32).collect()))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let suffix = a.get(3).cloned().unwrap_or("ocs".into());
    let seconds: f64 = std::env::var("RUN").ok().and_then(|s| s.parse().ok()).unwrap_or(13.0);
    let dx: i32 = std::env::var("DX").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let rom = Arc::new(std::fs::read("resources/roms/aros-rom.bin").unwrap());
    let ext = Arc::new(std::fs::read("resources/roms/aros-ext.bin").unwrap());
    let mut files: Vec<_> = std::fs::read_dir(&a[1]).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "adf")).collect();
    files.sort();
    let next = AtomicUsize::new(0);
    let out = Mutex::new(vec![]);
    std::thread::scope(|s| for _ in 0..8 { s.spawn(|| loop {
        let Some(p) = files.get(next.fetch_add(1, Ordering::Relaxed)) else { return };
        let name = p.file_stem().unwrap().to_string_lossy().to_string();
        let find = |x: &str| { let q = p.with_file_name(format!("{name}{}{x}.tiff", if x.is_empty() { "" } else { "_" })); q.exists().then_some(q) };
        let Some((kind, pic)) = suffix.split(',').find_map(|x| find(if x == "none" { "" } else { x }).map(|q| (x, q))) else { continue };
        let mut c = Config::model(if kind == "aga" { "a1200" } else { "a500" }).unwrap();
        if kind == "ecs" || kind == "none" { c.chipset = agnus::Chipset::EcsAgnus }
        if kind == "plus" { c.chipset = agnus::Chipset::Ecs }
        let mut m = Amiga::new(c, rom.clone(), Some((ext.clone(), 0xE0_0000)), vec![]);
        m.insert(0, Some(Arc::new(floppy::Disc::from_adf(&std::fs::read(p).unwrap()).unwrap())));
        m.board.paula.wanted = false;
        let end = (seconds * machine::PAL) as u64;
        while m.board.now < end { m.run(end, true); }
        m.run(u64::MAX, true);
        let f = &m.board.denise.finished;
        // The reference's 716 pixels: hires, two of them to one of its own? Try it as hires from here.
        let r = std::fs::read(&pic).ok().and_then(|d| tiff(&d));
        let Some((w, h, r)) = r else { out.lock().unwrap().push((format!("{name}_{kind}"), 100.0, (0, 0))); return };
        let mine = |x: i32, y: i32| -> u32 { let i = y * 2 * f.width as i32 + x * (f.width as i32 / 912); f.pixels.get(i.max(0) as usize).copied().unwrap_or(0) };
        let near = |a: u32, b: u32| (0..3).all(|k| (a >> (8 * k) & 0xFF).abs_diff(b >> (8 * k) & 0xFF) < 60);
        let score = |ox: i32, oy: i32| { let mut bad = 0; for y in 0..h as i32 { for x in 0..w as i32 { bad += !near(mine(x + ox, y + oy), r[y as usize * w + x as usize]) as usize } } bad };
        let (ox, oy) = if dx != 0 { (dx, 26) } else { (150..230).flat_map(|x| (24..29).map(move |y| (x, y))).min_by_key(|(x, y)| score(*x, *y)).unwrap() };
        let bad = score(ox, oy) as f64 * 100.0 / (w * h) as f64;
        // Mine, the reference, and where they differ.
        let mut px = vec![];
        for y in 0..h as i32 { let (mut a, mut b, mut c) = (vec![], vec![], vec![]); for x in 0..w as i32 { let (m, r) = (mine(x + ox, y + oy) | 0xFF00_0000, r[y as usize * w + x as usize]); a.push(m); b.push(r); c.push(if near(m, r) { 0xFF20_2020 } else { 0xFF00_00FF }) } px.extend(a); px.extend(b); px.extend(c) }
        std::fs::write(format!("{}/{name}_{kind}.png", a[2]), png::encode(&px, w * 3, 1, 1)).unwrap();
        out.lock().unwrap().push((format!("{name}_{kind}"), bad, (ox, oy)));
    }); });
    let mut out = out.into_inner().unwrap();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    for (n, b, o) in out { println!("{b:6.2}% {n} {o:?}") }
}
