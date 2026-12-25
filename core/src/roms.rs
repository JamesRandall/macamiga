//! Finds Kickstart ROMs among files, folders and archives, whole or as the halves they're split into for a
//! machine with two chips, and copies them into the user's folder.

use crate::archive;
use crate::rom::{identify, unwrap, Info};
use std::path::{Path, PathBuf};

const SCRAMBLED: &[u8] = b"AMIROMTYPE1";
const LARGEST: u64 = 16 << 20;
const MOST_FILES: usize = 5000;

pub struct Entry {
    /// Where it came from, for messages, and the folder it was in.
    pub origin: String,
    folder: String,
    name: String,
    data: Vec<u8>,
    /// Chosen by itself, so what's wrong with it is worth saying.
    alone: bool,
}
pub struct Found {
    pub info: Info,
    pub origin: String,
    /// Its file in the folder.
    pub file: String,
    pub had: bool,
}
#[derive(Default)]
pub struct Report {
    pub found: Vec<Found>,
    pub rejected: Vec<(String, String)>,
    /// A key came with them.
    pub key: bool,
}

fn leaf(n: &str) -> String {
    n.rsplit(['/', '\\']).next().unwrap_or(n).to_string()
}

fn gather(paths: &[String], r: &mut Report) -> Vec<Entry> {
    fn file(name: String, origin: String, folder: String, data: Vec<u8>, alone: bool, depth: u32, out: &mut Vec<Entry>, r: &mut Report) {
        if archive::is_archive(&data) {
            match archive::files(&data) {
                Ok(l) if depth < 2 => {
                    for f in l {
                        let n = leaf(&f.name);
                        if n.is_empty() || n.starts_with('.') || f.name.starts_with("__MACOSX") || out.len() >= MOST_FILES {
                            continue;
                        }
                        let within = f.name[..f.name.len() - n.len()].to_string();
                        file(n, format!("{origin}: {}", f.name), format!("{origin}:{within}"), f.data, false, depth + 1, out, r);
                    }
                }
                Ok(_) => {}
                Err(e) => r.rejected.push((origin, e)),
            }
            return;
        }
        let data = if data.starts_with(&[0x1F, 0x8B]) { archive::gunzip(&data).unwrap_or(data) } else { data };
        out.push(Entry { origin, folder, name, data, alone });
    }
    fn walk(p: &Path, depth: u32, out: &mut Vec<Entry>, r: &mut Report) {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if out.len() >= MOST_FILES {
            return;
        }
        if p.is_dir() {
            let mut l: Vec<PathBuf> = std::fs::read_dir(p).map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default();
            l.sort();
            for x in l {
                let hidden = x.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
                if !hidden && !x.is_symlink() && (depth < 4 || !x.is_dir()) {
                    walk(&x, depth + 1, out, r);
                }
            }
            return;
        }
        let folder = p.parent().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        if std::fs::metadata(p).is_ok_and(|m| m.len() > LARGEST) {
            if depth == 0 {
                r.rejected.push((name, "It’s too big to be a Kickstart ROM.".into()));
            }
            return;
        }
        match std::fs::read(p) {
            Ok(d) => file(name.clone(), name, folder, d, depth == 0, 0, out, r),
            Err(e) if depth == 0 => r.rejected.push((name, format!("It can’t be read: {e}."))),
            Err(_) => {}
        }
    }
    let mut out = vec![];
    for p in paths {
        walk(Path::new(p), 0, &mut out, r);
    }
    out
}

/// Two chips side by side, a byte or a word from each.
fn interleave(a: &[u8], b: &[u8], width: usize) -> Vec<u8> {
    a.chunks(width).zip(b.chunks(width)).flat_map(|(a, b)| a.iter().chain(b).copied()).collect()
}
fn halves(a: &[u8], b: &[u8]) -> Option<(Vec<u8>, Info)> {
    [(a, b), (b, a)].iter().flat_map(|(a, b)| [interleave(a, b, 1), interleave(a, b, 2)]).find_map(|v| {
        let v = unwrap(&v, None).ok()?;
        let i = identify(&v);
        (!i.models.is_empty() && i.sound).then_some((v, i))
    })
}

/// A name in the folder that isn't taken.
fn free(folder: &Path, name: &str) -> PathBuf {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, "rom"));
    let clean = |s: &str| s.chars().map(|c| if matches!(c, '/' | ':' | '\\') || c.is_control() { '-' } else { c }).collect::<String>();
    let (stem, ext) = (clean(stem.trim_start_matches('.')), clean(ext));
    (1..).map(|n| folder.join(if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} {n}.{ext}") })).find(|p| !p.exists()).unwrap()
}

/// Copies what's found into `folder`.
pub fn add(paths: &[String], folder: &Path) -> Result<Report, String> {
    let mut r = Report::default();
    let entries = gather(paths, &mut r);
    // Keys: with them, beside them, or from before.
    let is_key = |n: &str| n.eq_ignore_ascii_case("rom.key");
    let mut keys: Vec<Vec<u8>> = entries.iter().filter(|e| is_key(&e.name) && !e.data.is_empty()).map(|e| e.data.clone()).collect();
    r.key = !keys.is_empty();
    for p in paths.iter().map(|p| Path::new(p).with_file_name("rom.key")).chain([folder.join("rom.key")]) {
        if let Ok(k) = std::fs::read(p) {
            if !k.is_empty() && !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let have = |folder: &Path| -> Vec<(String, u32)> {
        let key = std::fs::read(folder.join("rom.key")).ok();
        let l = std::fs::read_dir(folder).map(|d| d.filter_map(|e| e.ok()).collect::<Vec<_>>()).unwrap_or_default();
        l.iter().filter(|e| !is_key(&e.file_name().to_string_lossy())).filter_map(|e| Some((e.file_name().to_string_lossy().into_owned(), identify(&unwrap(&std::fs::read(e.path()).ok()?, key.as_deref()).ok()?).crc))).collect()
    };
    let mut there = have(folder);
    let mut save = |r: &mut Report, info: Info, origin: String, name: &str, data: &[u8]| -> Result<(), String> {
        if r.found.iter().any(|f| f.info.crc == info.crc) {
            return Ok(());
        }
        if let Some((file, _)) = there.iter().find(|t| t.1 == info.crc) {
            r.found.push(Found { info, origin, file: file.clone(), had: true });
            return Ok(());
        }
        let to = free(folder, name);
        std::fs::write(&to, data).map_err(|e| format!("“{name}” couldn’t be copied: {e}."))?;
        let file = to.file_name().unwrap().to_string_lossy().into_owned();
        there.push((file.clone(), info.crc));
        r.found.push(Found { info, origin, file, had: false });
        Ok(())
    };

    // Whole ones first. (Half of one can look like a whole one, but its sum's wrong.)
    let mut left = vec![];
    for e in &entries {
        if is_key(&e.name) {
            continue;
        }
        if e.data.starts_with(SCRAMBLED) {
            let good = keys.iter().find_map(|k| {
                let i = identify(&unwrap(&e.data, Some(k)).ok()?);
                (!i.models.is_empty()).then_some((i, k))
            });
            match good {
                Some((i, k)) => {
                    // It's kept as it came, so its key's kept too.
                    let to = folder.join("rom.key");
                    if std::fs::read(&to).ok().as_ref() != Some(k) {
                        std::fs::write(&to, k).map_err(|e| format!("The key couldn’t be copied: {e}."))?;
                    }
                    save(&mut r, i, e.origin.clone(), &e.name, &e.data)?;
                }
                None => r.rejected.push((e.origin.clone(), if keys.is_empty() { "It’s from Amiga Forever, and scrambled. Add the “rom.key” that came with it too." } else { "It’s from Amiga Forever, and scrambled with a different “rom.key”." }.into())),
            }
            continue;
        }
        let Ok(v) = unwrap(&e.data, None) else {
            left.push((e, None));
            continue;
        };
        let i = identify(&v);
        if !i.models.is_empty() && (i.sound || i.extended) {
            let name = if v.len() == e.data.len() { e.name.clone() } else { format!("{}.rom", e.name.rsplit_once('.').map_or(e.name.as_str(), |n| n.0)) };
            save(&mut r, i, e.origin.clone(), &name, &v)?;
        } else {
            left.push((e, Some((v, i))));
        }
    }
    // Then halves, from the same folder.
    let mut used = vec![false; left.len()];
    for a in 0..left.len() {
        for b in a + 1..left.len() {
            let (x, y) = (left[a].0, left[b].0);
            if used[a] || used[b] || x.folder != y.folder || x.data.len() != y.data.len() || ![1 << 17, 1 << 18, 1 << 19].contains(&x.data.len()) {
                continue;
            }
            if let Some((v, i)) = halves(&x.data, &y.data) {
                (used[a], used[b]) = (true, true);
                let name = format!("{}.rom", i.name);
                save(&mut r, i, format!("{} and {}", x.origin, y.name), &name, &v)?;
            }
        }
    }
    for ((e, v), _) in left.into_iter().zip(used).filter(|x| !x.1) {
        match v {
            Some((v, i)) if !i.models.is_empty() => save(&mut r, i, e.origin.clone(), &e.name, &v)?,
            Some(_) if e.alone => r.rejected.push((e.origin.clone(), "It’s the right size, but it isn’t a Kickstart ROM that MacAmiga knows.".into())),
            None if e.alone && [1 << 17, 1 << 16, 1 << 13].contains(&e.data.len()) => r.rejected.push((e.origin.clone(), "It’s only part of a Kickstart ROM. If it’s half of one, add both halves together.".into())),
            None if e.alone => r.rejected.push((e.origin.clone(), unwrap(&e.data, None).err().unwrap_or_default())),
            _ => {}
        }
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something with a Kickstart's beginning, and a sum that adds up.
    fn fake(version: u16, size: usize) -> Vec<u8> {
        let mut v: Vec<u8> = (0..size).map(|i| (i as u32).wrapping_mul(2_654_435_761).to_be_bytes()[1]).collect();
        v[..8].copy_from_slice(if size == 1 << 18 { &[0x11, 0x11, 0x4E, 0xF9, 0, 0xFC, 0, 0xD2] } else { &[0x11, 0x14, 0x4E, 0xF9, 0, 0xF8, 0, 0xD2] });
        v[12..14].copy_from_slice(&version.to_be_bytes());
        v[14..16].copy_from_slice(&[0, 5]);
        v[24..28].fill(0);
        let sum = v.chunks(4).fold(0u32, |s, c| { let (v, c) = s.overflowing_add(u32::from_be_bytes(c.try_into().unwrap())); v + c as u32 });
        v[24..28].copy_from_slice(&(!sum).to_be_bytes());
        assert!(identify(&v).sound);
        v
    }
    fn run(d: &Path, what: &[&str]) -> Report {
        add(&what.iter().map(|w| d.join(w).to_str().unwrap().to_string()).collect::<Vec<_>>(), &d.join("ROMs")).unwrap()
    }

    #[test]
    fn finds_them() {
        let d = std::env::temp_dir().join(format!("macamiga-roms-{}", std::process::id()));
        std::fs::create_dir_all(d.join("folder/deeper")).unwrap();
        std::fs::create_dir_all(d.join("halves")).unwrap();
        std::fs::create_dir_all(d.join("forever")).unwrap();
        let (one, two, three, four) = (fake(34, 1 << 18), fake(40, 1 << 19), fake(39, 1 << 19), fake(37, 1 << 19));
        let write = |n: &str, b: &[u8]| std::fs::write(d.join(n), b).unwrap();
        // A plain one, whatever it's called; and the same again.
        write("kick13.bin", &one);
        let r = run(&d, &["kick13.bin"]);
        assert_eq!((r.found.len(), r.found[0].info.name.as_str(), r.found[0].file.as_str(), r.found[0].had), (1, "Kickstart 1.3", "kick13.bin", false));
        write("again.rom", &one.repeat(2));
        assert!(run(&d, &["again.rom"]).found[0].had);
        // In a folder, with another by the same name, and things that aren't ROMs.
        write("folder/deeper/kick13.bin", &two);
        write("folder/readme.txt", b"Hello");
        let r = run(&d, &["folder"]);
        assert_eq!((r.found.len(), r.found[0].file.as_str(), r.rejected.len()), (1, "kick13 2.bin", 0));
        // Two chips, in either order.
        for (n, w) in [(0, 1), (1, 2)] {
            let k = [&three, &four][n];
            let part = |p: usize| k.chunks(w).skip(p).step_by(2).flatten().copied().collect::<Vec<_>>();
            write("halves/A.bin", &part(1));
            write("halves/B.bin", &part(0));
            let r = run(&d, &["halves"]);
            assert_eq!((r.found.len(), r.found[0].info.size), (1, 1 << 19), "{:?}", r.rejected);
            assert!(std::fs::read(d.join("ROMs").join(&r.found[0].file)).unwrap() == *k);
        }
        // Scrambled: with no key, and then with one.
        let (key, five) = (b"a secret".to_vec(), fake(45, 1 << 19));
        let mut s = SCRAMBLED.to_vec();
        s.extend(five.iter().zip(key.iter().cycle()).map(|(a, b)| a ^ b));
        write("forever/amiga-os-45.rom", &s);
        let r = run(&d, &["forever/amiga-os-45.rom"]);
        assert!(r.found.is_empty() && r.rejected[0].1.contains("rom.key"));
        write("forever/rom.key", &key);
        let r = run(&d, &["forever/amiga-os-45.rom"]);
        assert_eq!((r.found.len(), r.rejected.len()), (1, 0));
        assert!(d.join("ROMs/rom.key").exists());
        // What isn't one, and why.
        let r = run(&d, &["folder/readme.txt"]);
        assert!(r.found.is_empty() && r.rejected[0].1.contains("256K or 512K"), "{:?}", r.rejected);
        std::fs::remove_dir_all(d).unwrap();
    }
}
