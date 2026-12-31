//! A whole machine, driven as the app and agents drive it. It boots AROS, which can be given away.

use amiga_core::machine::Stop;
use amiga_core::session::{lone_command, Session};
use serde_json::{json, Value};
use std::path::PathBuf;

fn roms() -> (String, String) {
    let r = concat!(env!("CARGO_MANIFEST_DIR"), "/../resources/roms/");
    (format!("{r}aros-rom.bin"), format!("{r}aros-ext.bin"))
}
fn new(mut a: Value) -> Session {
    let (r, e) = roms();
    a["rom"] = json!(r);
    a["extended"] = json!(e);
    Session::new(&a).unwrap()
}
fn folder(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("macamiga-test-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn seconds(s: &mut Session, t: f64) -> bool {
    let end = s.amiga.board.now + (t * 3_546_895.0) as u64;
    while s.amiga.board.now < end {
        if s.run(end - s.amiga.board.now) == Stop::Debugger {
            return true;
        }
    }
    false
}
fn command(s: &mut Session, n: &str, a: Value) -> Value {
    s.command(n, &a).unwrap_or_else(|e| panic!("{n} {a}: {e}"))
}
fn stop(s: &mut Session, t: f64) -> Value {
    assert!(seconds(s, t), "it didn't stop");
    command(s, "stop_reason", json!({}))
}

const PROGRAM: &str = "
start:  move.l  4.w,a6
        lea     name(pc),a1
        moveq   #0,d0
        jsr     -552(a6)
        move.l  d0,a6
        move.l  a6,base
        moveq   #0,d7
loop:   addq.l  #1,d7
        bsr.s   work
        move.l  d7,count
        cmp.l   #1000,d7
        bne.s   loop
        jsr     -60(a6)
        move.l  d0,d1
        move.l  #hello,d2
        moveq   #hello_end-hello,d3
        jsr     -48(a6)
again:  move.w  d0,$dff180
        bra.s   again
work:   move.l  d7,d0
        lsl.l   #2,d0
        rts
name:   dc.b    'dos.library',0
        even
        section data,data
hello:  dc.b    'Hello from the test',10
hello_end:
        even
        section vars,bss
base:   ds.l    1
count:  ds.l    1
";

/// A program that prints something and stays there. (AROS shuts the window once a startup sequence ends.)
fn hello(text: &str) -> Vec<u8> {
    let p = amiga_core::asm::assemble(&PROGRAM.replace("Hello from the test", text), None, &amiga_core::expr::Nothing).unwrap();
    amiga_core::hunk::write(&p, false)
}

#[test]
fn debugs_a_program() {
    let d = folder("program");
    let p = d.join("Test.s");
    std::fs::write(&p, PROGRAM).unwrap();
    let path = p.to_str().unwrap();
    let mut s = new(json!({"model": "a1200"}));
    // A breakpoint on a line, before it's anywhere.
    let line = PROGRAM.lines().position(|l| l.starts_with("work:")).unwrap() + 1;
    let r = command(&mut s, "open", json!({"path": path, "stopAtStart": true}));
    assert_eq!(r["kind"], "source");
    let b = command(&mut s, "add_breakpoint", json!({"file": path, "line": line, "condition": "d7 == 5"}));
    assert_eq!(b["waiting"], true);
    let r = stop(&mut s, 60.0);
    assert_eq!(r["text"], "The program’s about to start.");
    let st = command(&mut s, "status", json!({}));
    assert_eq!(st["place"], "start");
    let l = command(&mut s, "disassemble", json!({"count": 4}));
    assert_eq!(l[0]["text"], "movea.l ($4).w,a6");
    // Into library calls, and over them.
    command(&mut s, "step", json!({"kind": "into", "count": 3}));
    stop(&mut s, 1.0);
    let l = command(&mut s, "disassemble", json!({"count": 1}));
    assert_eq!(l[0]["note"], "OpenLibrary (exec.library)", "{l}");
    command(&mut s, "step", json!({"kind": "over"}));
    stop(&mut s, 1.0);
    let l = command(&mut s, "disassemble", json!({"count": 1}));
    assert!(l[0]["text"].as_str().unwrap().contains("d0,a6"), "{l}");
    // The breakpoint has an address now.
    let r = stop(&mut s, 5.0);
    assert_eq!(r["kind"], "breakpoint", "{r}");
    assert_eq!(command(&mut s, "evaluate", json!({"expression": "d7"}))["value"], 5);
    assert_eq!(command(&mut s, "evaluate", json!({"expression": "l[count]"}))["value"], 4);
    let c = command(&mut s, "call_stack", json!({}));
    assert_eq!(c[0]["name"], "work");
    assert!(c[1]["name"].as_str().unwrap().starts_with("loop"), "{c}");
    // Back an instruction, and on again.
    let was = command(&mut s, "registers", json!({}));
    let b = command(&mut s, "back", json!({}));
    assert!(b["place"].as_str().unwrap().starts_with("loop"), "{b}");
    command(&mut s, "step", json!({"kind": "into"}));
    stop(&mut s, 1.0);
    assert_eq!(command(&mut s, "registers", json!({})), was);
    command(&mut s, "step", json!({"kind": "out"}));
    stop(&mut s, 1.0);
    assert!(command(&mut s, "status", json!({}))["place"].as_str().unwrap().starts_with("loop"));
    // Something being written.
    command(&mut s, "delete_breakpoint", json!({"all": true}));
    command(&mut s, "add_breakpoint", json!({"kind": "write", "address": "count", "length": 4, "condition": "d7 == 700"}));
    let r = stop(&mut s, 5.0);
    assert!(r["text"].as_str().unwrap().contains("wrote"), "{r}");
    assert_eq!(command(&mut s, "evaluate", json!({"expression": "l[count]"}))["value"], 700);
    command(&mut s, "update_breakpoint", json!({"id": 2, "condition": "d7 == 650"}));
    let r = command(&mut s, "reverse_continue", json!({}));
    assert!(r["reason"]["text"].as_str().unwrap().contains("wrote"), "{r}");
    assert_eq!(command(&mut s, "evaluate", json!({"expression": "l[count]"}))["value"], 650);
    // And what it prints.
    command(&mut s, "delete_breakpoint", json!({"all": true}));
    seconds(&mut s, 2.0);
    let t = command(&mut s, "screen_text", json!({}));
    assert!(t["text"].as_str().unwrap().contains("Hello from the test"), "{t}");
    let sys = command(&mut s, "system", json!({}));
    assert!(sys["tasks"][0]["name"].as_str().unwrap().contains("Test"), "{}", sys["tasks"]);
    std::fs::remove_dir_all(d).unwrap();
}

/// A program that's opened and then taken back to where it was isn't still being waited for.
#[test]
fn resumes_a_program() {
    let d = folder("resume");
    let p = d.join("Test.s");
    std::fs::write(&p, PROGRAM).unwrap();
    let path = p.to_str().unwrap();
    let mut s = new(json!({"model": "a500", "slow": 512}));
    command(&mut s, "open", json!({"path": path}));
    seconds(&mut s, 25.0);
    let at = command(&mut s, "evaluate", json!({"expression": "count"}))["value"].clone();
    let state = s.save_state();
    let mut t = new(json!({"model": "a500", "slow": 512}));
    command(&mut t, "open", json!({"path": path}));
    seconds(&mut t, 0.5);
    assert_eq!(command(&mut t, "status", json!({}))["waitingForProgram"], true);
    t.load_state(&state).unwrap();
    assert_eq!(command(&mut t, "status", json!({}))["waitingForProgram"], false);
    assert_eq!(command(&mut t, "evaluate", json!({"expression": "count"}))["value"], at);
    // One that isn't in the state isn't waited for either.
    let mut u = new(json!({"model": "a500", "slow": 512}));
    seconds(&mut u, 1.0);
    let empty = u.save_state();
    command(&mut t, "open", json!({"path": path}));
    t.load_state(&empty).unwrap();
    assert_eq!(command(&mut t, "status", json!({}))["waitingForProgram"], false);
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn states_and_rewinding_are_exact() {
    let mut s = new(json!({"model": "a500", "slow": 512}));
    seconds(&mut s, 12.0);
    let now = s.amiga.board.now;
    let state = s.save_state();
    let after = |s: &mut Session| {
        seconds(s, 1.5);
        (s.amiga.board.now, s.amiga.cpu.d, s.amiga.cpu.a, s.amiga.cpu.pc, s.amiga.board.chip.data.clone(), s.amiga.board.denise.finished.pixels.clone())
    };
    command(&mut s, "keys", json!({"keys": ["A"]}));
    let one = after(&mut s);
    command(&mut s, "keys", json!({"keys": []}));
    seconds(&mut s, 3.0);
    // Back, with the same key pressed at the same time.
    command(&mut s, "go_to", json!({"at": now}));
    assert!(s.amiga.board.now >= now && s.amiga.board.now < now + 200);
    let end = one.0;
    while s.amiga.board.now < end {
        s.rewind.truncate(s.amiga.board.now);
        if s.amiga.board.now == now { break }
        s.run(end - s.amiga.board.now);
    }
    // From a state, in another machine.
    let mut t = new(json!({"model": "a500", "slow": 512}));
    t.load_state(&state).unwrap();
    assert_eq!(t.amiga.board.now, now);
    command(&mut t, "keys", json!({"keys": ["A"]}));
    let two = after(&mut t);
    assert!(one == two, "a state led somewhere else");
    assert!(new(json!({"model": "a1200"})).load_state(&state).is_err());
    // Rewinding through the same input gets to the same place.
    command(&mut t, "keys", json!({"keys": []}));
    seconds(&mut t, 2.0);
    command(&mut t, "go_to", json!({"at": two.0}));
    assert!(t.amiga.board.chip.data == two.4 && t.amiga.cpu.d == two.1, "rewinding led somewhere else");
}

#[test]
fn hard_discs_from_files() {
    let d = folder("hard");
    std::fs::create_dir_all(d.join("from/Stuff")).unwrap();
    std::fs::write(d.join("from/Stuff/Read me"), "Hello\n").unwrap();
    std::fs::create_dir_all(d.join("from/S")).unwrap();
    std::fs::write(d.join("from/S/Startup-Sequence"), "Hello\n").unwrap();
    std::fs::write(d.join("from/Hello"), hello("Started from the hard disc")).unwrap();
    let p = d.join("disc.hdf").to_str().unwrap().to_string();
    let from: Vec<String> = ["Stuff", "S", "Hello"].iter().map(|n| d.join("from").join(n).to_str().unwrap().into()).collect();
    lone_command("new_hard_disc", &json!({"path": p, "megabytes": 10, "label": "Work", "files": from})).unwrap();
    let l = lone_command("look", &json!({"path": p})).unwrap();
    assert_eq!(l["kind"], "hardDisc");
    assert_eq!(l["partitions"][0]["name"], "Work", "{l}");
    lone_command("image", &json!({"path": p, "do": "write", "file": "Stuff/More", "text": "more"})).unwrap();
    let e = lone_command("image", &json!({"path": p, "do": "extract", "file": "Stuff/More"})).unwrap();
    assert_eq!(e["text"], "more");
    let mut s = new(json!({"model": "a1200", "hardDiscs": [p]}));
    seconds(&mut s, 25.0);
    let t = command(&mut s, "screen_text", json!({}));
    assert!(t["text"].as_str().unwrap().contains("Started from the hard disc"), "{t}");
    let state = s.save_state();
    s.load_state(&state).unwrap();
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn floppies() {
    let d = folder("floppy");
    let mut s = new(json!({"model": "a500", "slow": 512, "floppies": [1, 1, 0, 0]}));
    command(&mut s, "disc", json!({"drive": 0, "do": "blank", "label": "Mine"}));
    let v = command(&mut s, "disc", json!({"drive": 0, "do": "write", "file": "S/Startup-Sequence", "text": "Hello\n"}));
    let program = d.join("Hello");
    std::fs::write(&program, hello("From a floppy")).unwrap();
    command(&mut s, "disc", json!({"drive": 0, "do": "add", "from": program.to_str().unwrap()}));
    assert_eq!((v["name"].as_str(), v["boots"].as_bool()), (Some("Mine"), Some(true)), "{v}");
    command(&mut s, "disc", json!({"drive": "df1", "do": "blank", "label": "Other", "format": "ffs"}));
    assert!(s.command("disc", &json!({"drive": 2})).is_err());
    let path = d.join("x.adf").to_str().unwrap().to_string();
    command(&mut s, "disc", json!({"drive": 0, "do": "save", "path": path}));
    let l = lone_command("look", &json!({"path": path})).unwrap();
    assert!(l["files"].as_array().unwrap().iter().any(|f| f["path"] == "S/Startup-Sequence"), "{l}");
    command(&mut s, "power_cycle", json!({}));
    seconds(&mut s, 30.0);
    let t = command(&mut s, "screen_text", json!({}));
    assert!(t["text"].as_str().unwrap().contains("From a floppy"), "{t}");
    // An absolute program, from a boot block.
    let p = d.join("Abs.s");
    std::fs::write(&p, "\torg $40000\nstart:\tmove.w #$0f0,$dff180\n\tmove.w #$7fff,$dff096\n.l:\tbra.s .l\n").unwrap();
    command(&mut s, "open", json!({"path": p.to_str().unwrap(), "stopAtStart": true}));
    stop(&mut s, 20.0);
    assert_eq!(command(&mut s, "status", json!({}))["place"], "start");
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn floppies_are_kept_in_files() {
    let d = folder("kept");
    let path = |n: &str| d.join(n).to_str().unwrap().to_string();
    lone_command("new_disc", &json!({"path": path("a.adf"), "label": "One"})).unwrap();
    let mut s = new(json!({"model": "a500", "slow": 512}));
    let copies = path("copies");
    std::fs::create_dir_all(&copies).unwrap();
    let names = |p: &str| lone_command("look", &json!({"path": p})).unwrap()["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    // Written where it is.
    command(&mut s, "open", json!({"path": path("a.adf"), "copies": copies}));
    seconds(&mut s, 1.0);
    let now = s.amiga.board.now;
    seconds(&mut s, 1.0);
    command(&mut s, "disc", json!({"do": "write", "file": "New", "text": "x"}));
    assert_eq!(s.unsaved(), 1);
    assert_eq!(command(&mut s, "save_floppies", json!({}))["files"][0], path("a.adf"));
    assert_eq!((s.unsaved(), names(&path("a.adf"))), (0, vec!["New".to_string()]));
    // Going back to before it was means the file has to be as it was too.
    command(&mut s, "go_to", json!({"at": now}));
    assert_eq!(s.unsaved(), 1);
    command(&mut s, "save_floppies", json!({}));
    assert!(names(&path("a.adf")).is_empty());
    // Not to be touched: a copy, which is used from then on.
    let a = json!({"path": path("a.adf"), "copies": copies, "copy": true});
    command(&mut s, "open", a.clone());
    command(&mut s, "disc", json!({"do": "write", "file": "Other", "text": "x"}));
    command(&mut s, "disc", json!({"do": "eject"}));
    assert!(names(&path("a.adf")).is_empty());
    assert_eq!(names(&path("copies/a.adf")), ["Other"]);
    let v = command(&mut s, "open", a);
    assert_eq!(v["files"][0]["path"], "Other", "{v}");
    // A blank in its place: what was written's kept, and what's written next isn't put over it.
    command(&mut s, "disc", json!({"do": "write", "file": "Third", "text": "x"}));
    command(&mut s, "disc", json!({"do": "blank"}));
    let kept = std::fs::read(path("copies/a.adf")).unwrap();
    assert_eq!(names(&path("copies/a.adf")).len(), 2);
    command(&mut s, "disc", json!({"do": "write", "file": "Fourth", "text": "x"}));
    command(&mut s, "save_floppies", json!({}));
    assert_eq!(std::fs::read(path("copies/a.adf")).unwrap(), kept);
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn the_pointer_follows() {
    for model in ["a500", "a1200"] {
        let mut s = new(json!({"model": model, "slow": 512}));
        let d = folder(&format!("pointer-{model}"));
        std::fs::write(d.join("wait.s"), "loop: bra.s loop\n").unwrap();
        command(&mut s, "open", json!({"path": d.join("wait.s").to_str().unwrap()}));
        seconds(&mut s, 14.0);
        std::fs::remove_dir_all(d).unwrap();
        let (x0, y0, ..) = amiga_core::rewind::VIEW;
        for (x, y) in [(100, 60), (500, 200), (300, 100), (302, 101), (60, 220), (400, 40)] {
            command(&mut s, "mouse", json!({"x": x, "y": y}));
            seconds(&mut s, 1.0);
            let b = &s.amiga.board;
            let at = ((b.agnus.shown[0][0] as i32 - 3) * 2 - x0 as i32, b.agnus.shown[0][1] as i32 - y0 as i32);
            assert!((at.0 - x).abs() <= 4 && (at.1 - y).abs() <= 2, "{model}: {at:?} should be {:?}", (x, y));
        }
    }
}

/// A program that has the name of one of the shell's own commands still runs.
#[test]
fn names_like_commands() {
    let d = folder("names");
    let p = d.join("Echo.s");
    std::fs::write(&p, "start:\tmove.l #$1234567,d7\n.l:\tbra.s .l\n").unwrap();
    let mut s = new(json!({"model": "a500"}));
    command(&mut s, "open", json!({"path": p.to_str().unwrap()}));
    seconds(&mut s, 18.0);
    assert_eq!(s.amiga.cpu.d[7], 0x1234567);
}

/// Every size of fast memory a card can have is found by the system, and it still starts.
#[test]
fn memory_cards() {
    let tests: Vec<_> = [("a500", "fast", 1024), ("a500", "fast", 2048), ("a500", "fast", 4096), ("a500", "fast", 8192), ("a2000", "fast", 8192), ("a600", "fast", 4096), ("a1200", "fast", 4096)]
        .into_iter()
        .map(|(model, kind, k)| {
            std::thread::spawn(move || {
                let mut a = json!({"model": model});
                a[kind] = json!(k);
                let mut s = new(a);
                seconds(&mut s, 14.0);
                let t = command(&mut s, "serial", json!({}))["text"].as_str().unwrap().to_string();
                let line = format!("{:08x}", 0x200000 + k * 1024);
                assert!(t.lines().any(|l| l.contains("'Fast Memory'") && l.contains(&line)), "{model} {k}K: {t}");
            })
        })
        .collect();
    for t in tests {
        t.join().unwrap();
    }
}

/// Control and both Amiga keys, as the keyboard does it.
#[test]
fn resets_from_the_keyboard() {
    let mut s = new(json!({"model": "a500", "chip": 1024, "slow": 512}));
    seconds(&mut s, 3.0);
    let rom = |s: &mut Session| (command(s, "registers", json!({}))["pc"].as_u64().unwrap(), s.amiga.board.overlay);
    assert!(!rom(&mut s).1, "it's still starting");
    s.key(0x63, true);
    s.key(0x66, true);
    assert!(!s.amiga.board.overlay, "two aren't enough");
    s.key(0x67, true);
    assert!(s.amiga.board.overlay, "it hasn't been reset");
    for k in [0x63, 0x66, 0x67] {
        s.key(k, false);
    }
    seconds(&mut s, 3.0);
    assert!(!s.amiga.board.overlay, "it didn't start again");
}

/// A button's a switch to ground, so it reads as pressed whether its line's been released or driven high.
#[test]
fn buttons_pull_down_a_driven_line() {
    let mut s = new(json!({}));
    // The right (bit 5) and middle (bit 6) buttons, or fire 2 and 3: pins 9 and 5 of each port.
    let lines = [(0, 32, 10), (0, 64, 8), (1, 32, 14), (1, 64, 12)];
    let mut read = |port: u8, bits: u16, potgo: u16, bit: u16| {
        s.port(port, bits, 128, 128);
        seconds(&mut s, 0.02);
        s.amiga.board.paula.potgo = potgo;
        let v = s.amiga.board.custom_peek(0x016) >> bit & 1;
        s.port(port, 0, 128, 128);
        v
    };
    for (port, button, bit) in lines {
        for (potgo, name) in [(0, "released"), (0xFF00, "driven high")] {
            assert_eq!(read(port, 0, potgo, bit), 1, "port {port} bit {bit} {name}, up");
            assert_eq!(read(port, button, potgo, bit), 0, "port {port} bit {bit} {name}, pressed");
        }
        assert_eq!(read(port, 0, 0xAA00, bit), 0, "port {port} bit {bit} driven low");
    }
}
