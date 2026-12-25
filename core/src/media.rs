//! What files are: discs, in all their wrappings, hard discs, programs and source.

use crate::archive::{self, File};
use crate::asm::Program;
use crate::expr::Scope;
use crate::floppy::Disc;
use crate::fs::{self, Place, Volume};
use crate::{asm, hunk};
use std::path::Path;

pub enum Media {
    Discs(Vec<Disc>),
    HardDisc,
    /// An AmigaDOS program.
    Program(Vec<u8>),
    Source,
    /// Things from an archive that aren't discs: to go on one.
    Files(Vec<File>),
    State,
    Rom,
}

pub fn extension(n: &str) -> String {
    n.rsplit_once('.').map_or(String::new(), |e| e.1.to_lowercase())
}
pub fn stem(n: &str) -> String {
    let n = n.rsplit('/').next().unwrap_or(n);
    n.rsplit_once('.').map_or(n, |e| e.0).to_string()
}
pub fn read(path: &str) -> Result<(String, Vec<u8>), String> {
    let d = std::fs::read(path).map_err(|e| format!("“{path}” can’t be read: {e}."))?;
    Ok((path.rsplit('/').next().unwrap_or(path).to_string(), d))
}

/// Whether the boot block of a disc starts something.
pub fn boots(d: &[u8]) -> bool {
    if d.len() < 1024 || !(d.starts_with(b"DOS") || d.starts_with(b"KICK")) {
        return false;
    }
    let s = d[..1024].chunks(4).fold(0u32, |s, c| {
        let (v, carry) = s.overflowing_add(u32::from_be_bytes(c.try_into().unwrap()));
        v + carry as u32
    });
    s == u32::MAX
}

/// One disc from a file's bytes, if that's what they are.
pub fn disc(name: &str, d: &[u8]) -> Option<Result<Disc, String>> {
    let ext = extension(name);
    let r = if d.starts_with(&[0x1F, 0x8B]) {
        match archive::gunzip(d) {
            Ok(v) => return disc(&stem(name), &v).or_else(|| Some(Disc::from_adf(&v))),
            Err(e) => Err(e),
        }
    } else if archive::is_dms(d) {
        archive::dms(d).and_then(|v| Disc::from_adf(&v))
    } else if d.starts_with(b"UAE-1ADF") || d.starts_with(b"UAE--ADF") || d.starts_with(b"CAPS") || matches!(ext.as_str(), "adf" | "adz") && !hunk::is_executable(d) || matches!(d.len(), 901_120 | 1_802_240) {
        Disc::from_adf(d)
    } else {
        return None;
    };
    Some(r.map(|mut x| {
        x.name = stem(name);
        x
    }))
}

pub fn recognise(name: &str, d: &[u8], member: Option<&str>) -> Result<Media, String> {
    if d.starts_with(crate::session::STATE) {
        return Ok(Media::State);
    }
    if let Some(r) = disc(name, d) {
        return Ok(Media::Discs(vec![r?]));
    }
    if archive::is_archive(d) {
        let mut files = archive::files(d)?;
        if let Some(m) = member {
            files.retain(|f| f.name == m);
        }
        files.sort_by_key(|f| natural(&f.name));
        let discs: Vec<Disc> = files.iter().filter_map(|f| disc(&f.name, &f.data)).collect::<Result<_, _>>()?;
        if !discs.is_empty() {
            return Ok(Media::Discs(discs));
        }
        if files.is_empty() {
            return Err("There’s nothing in that archive.".into());
        }
        return Ok(Media::Files(files));
    }
    let ext = extension(name);
    if hunk::is_executable(d) {
        return Ok(Media::Program(d.to_vec()));
    }
    if d.starts_with(b"RDSK") || matches!(ext.as_str(), "hdf" | "hdz") || d.len() > 2 << 20 && d.starts_with(b"DOS") {
        return Ok(Media::HardDisc);
    }
    if matches!(ext.as_str(), "asm" | "s" | "i") {
        return Ok(Media::Source);
    }
    if d.starts_with(b"AMIROMTYPE1") || matches!(d.len(), 262_144 | 524_288 | 1_048_576) && matches!(ext.as_str(), "rom" | "bin" | "a500" | "a600" | "a1200" | "a4000" | "a3000") {
        return Ok(Media::Rom);
    }
    Err("MacAmiga doesn’t know that sort of file. It can open floppy discs (ADF, ADZ, DMS), hard discs (HDF), Amiga programs, assembly source (ASM, S), its own saved states, and ZIP and LHA archives of any of them.".into())
}

/// So that disc 2 comes before disc 10.
fn natural(s: &str) -> Vec<(u64, String)> {
    let mut out = vec![];
    let s = s.to_lowercase();
    let mut it = s.chars().peekable();
    while it.peek().is_some() {
        let mut word = String::new();
        while let Some(c) = it.next_if(|c| !c.is_ascii_digit()) {
            word.push(c);
        }
        let mut n = 0u64;
        while let Some(c) = it.next_if(|c| c.is_ascii_digit()) {
            n = n.wrapping_mul(10).wrapping_add(c as u64 - 48);
        }
        // (The word matters first.)
        out.push((0, word));
        out.push((n, String::new()));
    }
    out
}

/// A name AmigaDOS can be told to run without quotes.
pub fn plain_name(n: &str) -> String {
    let s: String = stem(n).chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).take(30).collect();
    if s.is_empty() { "Program".into() } else { s }
}

/// A floppy that starts a program.
pub fn program_disc(name: &str, program: &[u8]) -> Result<Disc, String> {
    let n = plain_name(name);
    files_disc(&stem(name), &[File { name: n.clone(), data: program.to_vec() }], Some(&n))
}
/// A floppy with files on, that runs one of them if there's one to run.
pub fn files_disc(label: &str, files: &[File], run: Option<&str>) -> Result<Disc, String> {
    let mut adf = vec![0u8; 901_120];
    let mut v = Volume::format(&mut adf, &Place::floppy(1760, fs::OFS), if label.is_empty() { "Disc" } else { label })?;
    for f in files {
        v.write_file(&f.name, &f.data, None, 0)?;
    }
    if let Some(r) = run {
        // (In full, as the shell has commands of its own, and in quotes, as there may be spaces.)
        let r = r.replace('*', "**").replace('"', "*\"");
        v.write_file("S/Startup-Sequence", format!("\"SYS:{r}\"\n").as_bytes(), None, 0)?;
    }
    fs::install(&mut adf);
    let mut d = Disc::from_adf(&adf)?;
    d.name = label.into();
    Ok(d)
}
/// The program in an archive that's plainly the one to run.
pub fn main_program(files: &[File]) -> Option<String> {
    let programs: Vec<&File> = files.iter().filter(|f| hunk::is_executable(&f.data)).collect();
    match programs[..] {
        [f] if !f.name.contains(' ') => Some(f.name.clone()),
        _ => None,
    }
}

/// A floppy that loads a program made for a fixed address, and jumps to it. Where it starts comes too.
pub fn loader_disc(p: &Program, bases: &[u32], scope: &dyn Scope) -> Result<(Disc, u32), String> {
    let parts: Vec<(u32, Vec<u8>)> = p.place(bases).into_iter().filter(|x| !x.1.is_empty()).collect();
    let entry = parts.first().ok_or("There’s no code in it.")?.0;
    let from = parts.iter().map(|x| x.0).min().unwrap();
    let to = parts.iter().map(|x| x.0 + x.1.len() as u32).max().unwrap();
    if to - from > 850_000 {
        return Err("Its parts are too far from one another to load from a floppy.".into());
    }
    let mut image = vec![0u8; (to - from) as usize];
    for (at, b) in &parts {
        image[(at - from) as usize..][..b.len()].copy_from_slice(b);
    }
    let length = image.len().next_multiple_of(512);
    let boot = asm::assemble(&format!(" dc.b 'DOS',0\n dc.l 0,880\n move.l a1,a5\n move.w #2,28(a1)\n move.l #{length},36(a1)\n move.l #{from},40(a1)\n move.l #1024,44(a1)\n jsr -456(a6)\n move.l a5,a1\n move.w #9,28(a1)\n clr.l 36(a1)\n jsr -456(a6)\n jmp {entry}\n"), Some(0), scope)?;
    let mut adf = vec![0u8; 901_120];
    let b = &boot.sections[0].data;
    adf[..b.len()].copy_from_slice(b);
    fs::seal_boot(&mut adf);
    adf[1024..1024 + image.len()].copy_from_slice(&image);
    Ok((Disc::from_adf(&adf)?, entry))
}

/// Reads files and folders from the Mac, as they'd be on the Amiga.
pub fn gather(paths: &[String]) -> Result<Vec<File>, String> {
    fn go(p: &Path, within: &str, out: &mut Vec<File>) -> Result<(), String> {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if name.starts_with('.') {
            return Ok(());
        }
        let to = if within.is_empty() { name } else { format!("{within}/{name}") };
        let bad = |e: std::io::Error| format!("“{}” can’t be read: {e}.", p.display());
        if p.is_dir() {
            let mut l: Vec<_> = std::fs::read_dir(p).map_err(bad)?.filter_map(|e| e.ok().map(|e| e.path())).collect();
            l.sort();
            out.push(File { name: to.clone() + "/", data: vec![] });
            for x in l {
                go(&x, &to, out)?;
            }
        } else {
            out.push(File { name: to, data: std::fs::read(p).map_err(bad)? });
        }
        Ok(())
    }
    let mut out = vec![];
    for p in paths {
        go(Path::new(p), "", &mut out)?;
    }
    Ok(out)
}
/// Puts files on a volume, in a drawer.
pub fn put(v: &mut Volume, files: &[File], within: &str) -> Result<usize, String> {
    let mut n = 0;
    for f in files {
        let to = if within.is_empty() { f.name.clone() } else { format!("{}/{}", within.trim_matches('/'), f.name) };
        if f.name.ends_with('/') {
            v.make_directory(&to)?;
        } else {
            v.write_file(&to, &f.data, None, 0)?;
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    #[test]
    fn in_order() {
        let mut v = vec!["Game Disk 10.adf", "game disk 2.adf", "Game Disk 1.adf"];
        v.sort_by_key(|s| super::natural(s));
        assert_eq!(v, ["Game Disk 1.adf", "game disk 2.adf", "Game Disk 10.adf"]);
    }
}
