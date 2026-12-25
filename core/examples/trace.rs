//! `trace ROM,EXT MODEL SECONDS [hd]`: what led to each reset.
use amiga_core::*;
use std::sync::Arc;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut roms = a[1].split(',').map(|p| Arc::new(std::fs::read(p).unwrap()));
    let rom = roms.next().unwrap();
    let ext = roms.next().map(|e| (e, 0xE0_0000));
    let blocks = 40_000u32; let mut v = vec![0u8; blocks as usize * 512]; fs::Volume::format(&mut v, &fs::Place::floppy(blocks, fs::FFS), "H").unwrap();
    let mut m = Amiga::new(Config::model(&a[2]).unwrap(), rom, ext, vec![hd::HardDisc::from_bytes(v, "t").unwrap()]);
    let end = (a[3].parse::<f64>().unwrap() * m.config.cck()) as u64;
    let mut ring = std::collections::VecDeque::new();
    let mut n = 0;
    let mut last = 0;
    while m.board.now < end {
        if m.cpu.pc != last { ring.push_back((m.cpu.pc, m.cpu.d[0], m.cpu.a, m.cpu.vector)); if ring.len() > 50 { ring.pop_front(); } }
        last = m.cpu.pc;
        let ov = m.board.overlay;
        let v = m.cpu.exceptions;
        m.step();
        if !ov && m.board.overlay || m.cpu.exceptions != v && m.cpu.vector < 9 && m.cpu.vector != 8 && ring.len() > 5 {
            println!("at {:.3}s vector {} reset {}", m.seconds(), m.cpu.vector, m.board.overlay);
            for (pc, d0, a, _) in ring.iter().rev().take(if m.board.overlay { 50 } else { 4 }).rev() { println!("  {:08X} {:40} d0 {:X} a0 {:X} a1 {:X} a2 {:X} a3 {:X} a4 {:X} a7 {:X}", pc, disasm::disassemble(*pc, &|a| m.board.peek16(a), &|a| names::hardware(a)).text, d0, a[0], a[1], a[2], a[3], a[4], a[7]); }
            n += 1;
            if n > 12 { return; }
        }
    }
}
