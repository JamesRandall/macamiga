//! AmigaDOS's executables: the sections, how they refer to one another, and
//! the names and line numbers a compiler left in them.

use crate::asm::{Kind, Program, Section};

pub fn is_executable(b: &[u8]) -> bool {
    b.starts_with(&0x3F3u32.to_be_bytes())
}

fn string(b: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    while v.len() % 4 != 0 {
        v.push(0);
    }
    let mut out = (v.len() as u32 / 4).to_be_bytes().to_vec();
    out.extend(v);
    out
}

/// Makes one, with its names if they're wanted.
pub fn write(p: &Program, names: bool) -> Vec<u8> {
    let mut out: Vec<u8> = vec![];
    let l = |out: &mut Vec<u8>, v: u32| out.extend(v.to_be_bytes());
    let longs = |s: &Section| if s.kind == Kind::Bss { s.size.div_ceil(4) } else { s.data.len().div_ceil(4) as u32 };
    let n = p.sections.len() as u32;
    for v in [0x3F3, 0, n, 0, n - 1] {
        l(&mut out, v);
    }
    for s in &p.sections {
        l(&mut out, longs(s) | if s.chip { 1 << 30 } else { 0 });
    }
    for (i, s) in p.sections.iter().enumerate() {
        l(&mut out, match s.kind { Kind::Code => 0x3E9, Kind::Data => 0x3EA, Kind::Bss => 0x3EB });
        l(&mut out, longs(s));
        if s.kind != Kind::Bss {
            out.extend(&s.data);
            out.resize(out.len().next_multiple_of(4), 0);
        }
        if !s.relocs.is_empty() {
            l(&mut out, 0x3EC);
            for to in 0..p.sections.len() {
                let r: Vec<u32> = s.relocs.iter().filter(|r| r.1 == to).map(|r| r.0).collect();
                if !r.is_empty() {
                    l(&mut out, r.len() as u32);
                    l(&mut out, to as u32);
                    r.iter().for_each(|v| l(&mut out, *v));
                }
            }
            l(&mut out, 0);
        }
        let mine: Vec<_> = p.labels.iter().filter(|x| x.1 == Some(i) && !x.0.contains('$')).collect();
        if names && !mine.is_empty() {
            l(&mut out, 0x3F0);
            for (name, _, at) in mine {
                out.extend(string(&crate::fs::to_latin(name)));
                l(&mut out, *at);
            }
            l(&mut out, 0);
        }
        l(&mut out, 0x3F2);
    }
    out
}

/// Reads one.
pub fn read(b: &[u8]) -> Result<Program, String> {
    let bad = || "The program’s damaged.".to_string();
    let mut at = 0usize;
    let long = |at: &mut usize| -> Result<u32, String> {
        let v = b.get(*at..*at + 4).ok_or_else(bad)?;
        *at += 4;
        Ok(u32::from_be_bytes(v.try_into().unwrap()))
    };
    if long(&mut at)? != 0x3F3 {
        return Err("It isn’t an Amiga program.".into());
    }
    while let n @ 1.. = long(&mut at)? {
        at += n as usize * 4;
    }
    let _table = long(&mut at)?;
    let (first, last) = (long(&mut at)?, long(&mut at)?);
    if last < first || last - first > 4000 {
        return Err(bad());
    }
    let mut p = Program::default();
    for _ in first..=last {
        let n = long(&mut at)?;
        if n >> 30 == 3 {
            at += 4;
        }
        p.sections.push(Section { chip: n >> 30 == 1, size: (n & 0x3FFF_FFFF).checked_mul(4).filter(|n| *n < 1 << 28).ok_or_else(bad)?, ..Default::default() });
    }
    let mut i = 0;
    let text = |at: &mut usize, n: usize| -> Result<String, String> {
        let v = b.get(*at..*at + n * 4).ok_or_else(bad)?;
        *at += n * 4;
        Ok(crate::fs::latin(v.split(|c| *c == 0).next().unwrap()))
    };
    while at < b.len() && i < p.sections.len() {
        let kind = long(&mut at)? & 0x3FFF_FFFF;
        match kind {
            0x3E9 | 0x3EA => {
                let n = (long(&mut at)? & 0x3FFF_FFFF) as usize * 4;
                p.sections[i].kind = if kind == 0x3E9 { Kind::Code } else { Kind::Data };
                p.sections[i].data = b.get(at..at + n).ok_or_else(bad)?.to_vec();
                at += n;
            }
            0x3EB => {
                long(&mut at)?;
                p.sections[i].kind = Kind::Bss;
            }
            0x3EC => {
                while let n @ 1.. = long(&mut at)? {
                    let to = long(&mut at)? as usize;
                    for _ in 0..n {
                        let o = long(&mut at)?;
                        if to >= p.sections.len() || o as usize + 4 > p.sections[i].data.len() {
                            return Err(bad());
                        }
                        p.sections[i].relocs.push((o, to));
                    }
                }
            }
            // The same with words.
            0x3F7 | 0x3FC => {
                let from = at;
                let word = |at: &mut usize| -> Result<u32, String> {
                    let v = b.get(*at..*at + 2).ok_or_else(bad)?;
                    *at += 2;
                    Ok(u16::from_be_bytes(v.try_into().unwrap()) as u32)
                };
                while let n @ 1.. = word(&mut at)? {
                    let to = word(&mut at)? as usize;
                    for _ in 0..n {
                        let o = word(&mut at)?;
                        if to >= p.sections.len() || o as usize + 4 > p.sections[i].data.len() {
                            return Err(bad());
                        }
                        p.sections[i].relocs.push((o, to));
                    }
                }
                at += (at - from) % 4;
            }
            0x3F0 => {
                while let n @ 1.. = long(&mut at)? {
                    let name = text(&mut at, (n & 0xFF_FFFF) as usize)?;
                    let v = long(&mut at)?;
                    p.labels.push((name, Some(i), v));
                }
            }
            0x3F1 => {
                let n = long(&mut at)? as usize * 4;
                let end = at + n;
                let base = long(&mut at)?;
                if n >= 12 && b.get(at..at + 4) == Some(b"LINE") {
                    at += 4;
                    let k = long(&mut at)? as usize;
                    let file = text(&mut at, k)?;
                    let f = p.files.iter().position(|x| *x == file).unwrap_or_else(|| {
                        p.files.push(file);
                        p.files.len() - 1
                    });
                    while at + 8 <= end {
                        let (line, o) = (long(&mut at)? & 0xFF_FFFF, long(&mut at)?);
                        p.lines.push(crate::asm::Line { section: i, offset: base + o, length: 0, file: f, line, source: String::new() });
                    }
                }
                at = end;
            }
            0x3E8 => {
                let n = long(&mut at)? as usize;
                p.sections[i].name = text(&mut at, n)?;
            }
            0x3F2 => i += 1,
            // An overlay: what follows is for the program to load.
            0x3F5 => break,
            _ => return Err(format!("There’s something in the program that isn’t known: hunk ${kind:X}.")),
        }
    }
    // Lines run to the next.
    p.lines.sort_by_key(|l| (l.section, l.offset));
    for i in 0..p.lines.len() {
        let end = p.lines.get(i + 1).filter(|n| n.section == p.lines[i].section).map_or(p.lines[i].offset + 2, |n| n.offset);
        p.lines[i].length = end - p.lines[i].offset;
    }
    Ok(p)
}
