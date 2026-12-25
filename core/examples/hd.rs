//! `hd ROM[,EXT] MODEL SECONDS OUT.png KIND [IMAGE]`: makes a hard disc (KIND is the number after DOS) and boots from it.
use amiga_core::*;
use std::sync::Arc;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut roms = a[1].split(',').map(|p| Arc::new(std::fs::read(p).unwrap()));
    let rom = roms.next().unwrap();
    let ext = roms.next().map(|e| (e, 0xE0_0000));
    let disc = if let Some(p) = a.get(6) { hd::HardDisc::open(p).unwrap() } else {
        let blocks = 40_000u32;
        let mut v = vec![0u8; blocks as usize * 512];
        let p = fs::Place::floppy(blocks, fs::OFS + a[5].parse::<u32>().unwrap());
        let mut f = fs::Volume::format(&mut v, &p, "Harddisc").unwrap();
        f.write_file("S/Startup-Sequence", b"echo \"Booted from the hard disc\"\necho >sys:written \"by the Amiga\"\necho \"Wrote a file\"\nendcli\n", None, 0).unwrap();
        hd::HardDisc::from_bytes(v, "test").unwrap()
    };
    let mut m = Amiga::new(Config::model(&a[2]).unwrap(), rom, ext, vec![disc]);
    let end = (a[3].parse::<f64>().unwrap() * m.config.cck()) as u64;
    while m.board.now < end {
        m.run(end, true);
        m.board.paula.output.clear();
        if m.cpu.halted { println!("halted"); break }
    }
    println!("pc {:X} cards {:?} activity {:?}", m.cpu.pc, m.board.cards.iter().map(|c| (c.name, c.base, c.shut_up)).collect::<Vec<_>>(), m.board.controller.as_ref().map(|c| c.activity));
    let f = &m.board.denise.finished;
    let (w, h) = (f.width, f.lines * 2);
    let px: Vec<u32> = (0..h).flat_map(|y| { let r = if f.interlaced { y } else { y & !1 }; f.pixels[r * w..(r + 1) * w].iter().copied() }).collect();
    std::fs::write(&a[4], png::encode(&px, w, 1, 1)).unwrap();
    let mut d = m.hard_discs()[0].clone();
    let blocks = d.blocks();
    for p in fs::places(&d, blocks) {
        println!("{p:?}");
        if let Ok(v) = fs::Volume::open(&mut d, &p) {
            for e in v.tree().unwrap().iter().take(20) { println!("  {} {} {} {:?}", e.path, e.length, e.flags(), v.read_file(&e.path).map(|b| fs::latin(&b[..b.len().min(60)]))); }
        }
    }
}
