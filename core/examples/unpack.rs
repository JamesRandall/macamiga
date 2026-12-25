//! `unpack ARCHIVE FOLDER`: takes a DMS or archive apart.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = std::fs::read(&a[1]).unwrap();
    let short = a[1].rsplit('/').next().unwrap();
    let save = |n: &str, d: &[u8]| {
        let n: String = n.chars().map(|c| if c == '/' { '_' } else { c }).collect();
        std::fs::write(format!("{}/{n}", a[2]), d).unwrap();
    };
    if amiga_core::archive::is_dms(&b) {
        match amiga_core::archive::dms(&b) {
            Ok(d) => { println!("{short}: disc, {}", d.len()); save(&(short.to_string() + ".adf"), &d) }
            Err(e) => println!("{short}: {e}"),
        }
        return;
    }
    match amiga_core::archive::files(&b) {
        Ok(f) => {
            println!("{short}: {} files, {}", f.len(), f.iter().map(|f| f.data.len()).sum::<usize>());
            for f in f {
                if amiga_core::archive::is_dms(&f.data) {
                    match amiga_core::archive::dms(&f.data) {
                        Ok(d) => { println!("  {}: disc, {}", f.name, d.len()); save(&(short.to_string() + "-" + &f.name + ".adf"), &d) }
                        Err(e) => println!("  {}: {e}", f.name),
                    }
                }
            }
        }
        Err(e) => println!("{short}: {e}"),
    }
}
