//! ask MACHINE-JSON [SECONDS | COMMAND JSON]…: runs commands, and prints the answers.
use amiga_core::session::{Session, lone_command};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut s = Session::new(&serde_json::from_str(&a[0]).unwrap()).unwrap_or_else(|e| panic!("{e}"));
    let mut i = 1;
    while i < a.len() {
        if let Ok(t) = a[i].parse::<f64>() {
            let end = s.amiga.board.now + (t * s.amiga.config.cck()) as u64;
            while s.amiga.board.now < end {
                if matches!(s.run(end - s.amiga.board.now), amiga_core::machine::Stop::Debugger) {
                    break;
                }
            }
            i += 1;
        } else {
            let j = serde_json::from_str(a.get(i + 1).map_or("{}", |x| x)).unwrap();
            let r = if let Some(n) = a[i].strip_prefix('-') { lone_command(n, &j) } else { s.command(&a[i], &j) };
            match r {
                Ok(v) => println!("== {} {v}", a[i]),
                Err(e) => println!("== {} ERROR {e}", a[i]),
            }
            i += 2;
        }
    }
}
