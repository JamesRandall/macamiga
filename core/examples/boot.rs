//! boot ROM[,EXT] MODEL SECONDS OUT.png [disc.adf...]
use amiga_core::*;
use std::sync::Arc;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut roms = a[1].split(',').map(|p| Arc::new(std::fs::read(p).unwrap()));
    let rom = roms.next().unwrap();
    let ext = roms.next().map(|e| (e, 0xE0_0000));
    let mut m = Amiga::new(Config::model(&a[2]).unwrap(), rom, ext, vec![]);
    for (i, p) in a[5..].iter().enumerate() {
        m.insert(i, Some(Arc::new(floppy::Disc::from_adf(&std::fs::read(p).unwrap()).unwrap())));
    }
    let t = std::time::Instant::now();
    let end = (a[3].parse::<f64>().unwrap() * m.config.cck()) as u64;
    while m.board.now < end {
        m.run(end, true);
        m.board.paula.output.clear();
        if m.cpu.halted { println!("halted"); break }
    }
    println!("{:.1}x, pc {:X}, {} instructions, {} blits, {} interrupts, {} exceptions, dmacon {:X} intena {:X} bplcon0 {:X} ovl {}", m.seconds() / t.elapsed().as_secs_f64(), m.cpu.pc, m.cpu.instructions, m.board.blitter.blits, m.cpu.interrupts, m.cpu.exceptions, m.board.agnus.dmacon, m.board.paula.intena, m.board.agnus.bplcon0, m.board.overlay);
    println!("used {:?}, serial {:?}", m.board.denise.finished.used, String::from_utf8_lossy(&m.board.paula.serial_out));
    let f = &m.board.denise.finished;
    // Every other row, hires pixels.
    let (w, h) = (f.width, f.lines * 2);
    let px: Vec<u32> = (0..h).flat_map(|y| { let r = if f.interlaced { y } else { y & !1 }; f.pixels[r * w..(r + 1) * w].iter().copied() }).collect();
    std::fs::write(&a[4], png::encode(&px, w, 1, 1)).unwrap();
}
