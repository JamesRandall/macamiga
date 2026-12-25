//! `where ROM,EXT MODEL SECONDS`: the last instructions before then.
use amiga_core::*;
use std::sync::Arc;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut roms = a[1].split(',').map(|p| Arc::new(std::fs::read(p).unwrap()));
    let rom = roms.next().unwrap();
    let ext = roms.next().map(|e| (e, 0xE0_0000));
    let mut m = Amiga::new(Config::model(&a[2]).unwrap(), rom, ext, if a.len() > 4 { let blocks = 40_000u32; let mut v = vec![0u8; blocks as usize * 512]; fs::Volume::format(&mut v, &fs::Place::floppy(blocks, fs::FFS), "H").unwrap(); vec![hd::HardDisc::from_bytes(v, "t").unwrap()] } else { vec![] });
    let end = (a[3].parse::<f64>().unwrap() * m.config.cck()) as u64;
    m.run(end, false);
    let mut last = 0;
    for _ in 0..60 {
        let i = disasm::disassemble(m.cpu.pc, &|a| m.board.peek16(a), &|a| names::hardware(a));
        if m.cpu.pc != last { println!("{:08X} {:40} d0 {:X} d1 {:X} a0 {:X} a1 {:X} a7 {:X} vec {} exc {}", m.cpu.pc, i.text, m.cpu.d[0], m.cpu.d[1], m.cpu.a[0], m.cpu.a[1], m.cpu.a[7], m.cpu.vector, m.cpu.exceptions); }
        last = m.cpu.pc;
        m.step();
    }
}
