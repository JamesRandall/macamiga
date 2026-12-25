//! Knowing one Kickstart from another.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub name: String,
    pub version: u16,
    pub revision: u16,
    /// Models it's for, the best first.
    pub models: Vec<&'static str>,
    pub crc: u32,
    /// An extended ROM, that goes with another.
    pub extended: bool,
    /// There's a sum in it, and it adds up.
    pub sound: bool,
    pub size: usize,
}

struct Known {
    crc: u32,
    name: &'static str,
    models: &'static [&'static str],
}
const KNOWN: &[Known] = &[
    Known { crc: 0x299790FF, name: "Kickstart 1.0", models: &["a1000"] },
    Known { crc: 0xD060572A, name: "Kickstart 1.1 (NTSC)", models: &["a1000"] },
    Known { crc: 0xEC86DAE2, name: "Kickstart 1.1 (PAL)", models: &["a1000"] },
    Known { crc: 0x9ED783D0, name: "Kickstart 1.2 (A1000)", models: &["a1000"] },
    Known { crc: 0xA6CE1636, name: "Kickstart 1.2", models: &["a500", "a2000", "a1000"] },
    Known { crc: 0xC4F0F55F, name: "Kickstart 1.3", models: &["a500", "a2000", "a1000", "cdtv"] },
    Known { crc: 0xE0F37258, name: "Kickstart 1.3 (A3000)", models: &["a3000"] },
    Known { crc: 0xC3BDB240, name: "Kickstart 2.04 (A500 Plus)", models: &["a500plus", "a2000", "a500"] },
    Known { crc: 0x43B0DF7B, name: "Kickstart 2.05 (A600)", models: &["a600"] },
    Known { crc: 0x64466C2A, name: "Kickstart 2.05 (A600)", models: &["a600"] },
    Known { crc: 0x83028FB5, name: "Kickstart 2.05 (A600HD)", models: &["a600"] },
    Known { crc: 0x6C9B07D2, name: "Kickstart 3.0 (A1200)", models: &["a1200"] },
    Known { crc: 0x9E6AC152, name: "Kickstart 3.0 (A4000)", models: &["a4000"] },
    Known { crc: 0xFC24AE0D, name: "Kickstart 3.1 (A500, A600, A2000)", models: &["a500", "a500plus", "a600", "a2000"] },
    Known { crc: 0x1483A091, name: "Kickstart 3.1 (A1200)", models: &["a1200"] },
    Known { crc: 0xD6BAE334, name: "Kickstart 3.1 (A4000)", models: &["a4000"] },
    Known { crc: 0x2B4566F1, name: "Kickstart 3.1 (A4000)", models: &["a4000"] },
    Known { crc: 0xEFB239CC, name: "Kickstart 3.1 (A3000)", models: &["a3000"] },
    Known { crc: 0x1E62D4A5, name: "Kickstart 3.1 (CD32)", models: &["cd32"] },
];

/// One of those above.
pub fn is_known(i: &Info) -> bool {
    KNOWN.iter().any(|k| k.crc == i.crc)
}

fn crc32(b: &[u8]) -> u32 {
    let mut c = flate2::Crc::new();
    c.update(b);
    c.sum()
}

/// Puts right what isn't a plain image: Cloanto's, scrambled with a key; swapped bytes; and headers.
pub fn unwrap(b: &[u8], key: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let mut v = if let Some(r) = b.strip_prefix(b"AMIROMTYPE1") {
        let k = key.filter(|k| !k.is_empty()).ok_or("It’s from Amiga Forever, and scrambled: it needs the “rom.key” that came with it, in the same folder.")?;
        r.iter().zip(k.iter().cycle()).map(|(a, b)| a ^ b).collect()
    } else {
        b.to_vec()
    };
    // (Copied for an EPROM programmer.)
    if v.len() > 1024 && (v.starts_with(&[0x14, 0x11]) || v.starts_with(&[0x11, 0x11]) && v.get(2) == Some(&0xF9) || v.starts_with(&[0x16, 0x11])) && v.get(2..4) == Some(&[0xF9, 0x4E]) {
        v.as_chunks_mut::<2>().0.iter_mut().for_each(|c| c.swap(0, 1));
    }
    // An A1000's Kickstart disc has it after the first sector.
    if v.len() == 901_120 && v.starts_with(b"KICK") {
        v = v[512..512 + 262_144].to_vec();
    }
    // Twice over, as a 256K ROM is in a 512K socket.
    if v.len() == 524_288 && v[..262_144] == v[262_144..] {
        v.truncate(262_144);
    }
    if ![262_144, 524_288, 1_048_576, 2_097_152].contains(&v.len()) {
        return Err(format!("A Kickstart ROM is 256K or 512K: this is {} bytes.", v.len()));
    }
    Ok(v)
}

pub fn identify(b: &[u8]) -> Info {
    let word = |i: usize| b.get(i..i + 2).map_or(0, |w| u16::from_be_bytes([w[0], w[1]]));
    let crc = crc32(b);
    let sum = b.chunks(4).fold(0u32, |s, c| {
        let (v, carry) = s.overflowing_add(c.iter().fold(0, |v, b| v << 8 | *b as u32));
        v + carry as u32
    });
    let mut i = Info { version: word(12), revision: word(14), crc, sound: sum == u32::MAX, size: b.len(), ..Default::default() };
    let has = |t: &[u8]| b.windows(t.len()).any(|w| w == t);
    if let Some(k) = KNOWN.iter().find(|k| k.crc == crc) {
        i.name = k.name.into();
        i.models = k.models.to_vec();
        return i;
    }
    if has(b"AROS") {
        i.extended = !has(b"exec.library") || word(0) != 0x1114 && word(0) != 0x1111;
        i.name = if i.extended { "AROS (extended)" } else { "AROS" }.into();
        i.models = crate::machine::MODELS.iter().map(|m| m.name).collect();
        return i;
    }
    if word(0) == 0x1111 && word(2) == 0x4EF9 || word(0) == 0x1114 || word(0) == 0x1116 {
        i.name = match i.version {
            0..=30 => format!("Kickstart {}.{}", i.version, i.revision),
            31 | 32 => "Kickstart 1.1".into(),
            33 => "Kickstart 1.2".into(),
            34 => "Kickstart 1.3".into(),
            36 => "Kickstart 2.0".into(),
            37 if i.revision < 200 => "Kickstart 2.04".into(),
            37 => "Kickstart 2.05".into(),
            39 => "Kickstart 3.0".into(),
            40 => "Kickstart 3.1".into(),
            45 => "Kickstart 3.X".into(),
            46 => "Kickstart 3.1.4".into(),
            47 => "Kickstart 3.2".into(),
            v => format!("Kickstart {v}.{}", i.revision),
        };
        i.models = match i.version {
            0..=33 => vec!["a500", "a2000", "a1000"],
            34 => vec!["a500", "a2000", "a1000", "cdtv"],
            36 => vec!["a3000", "a500plus"],
            37 if i.revision < 200 => vec!["a500plus", "a2000", "a500", "a3000"],
            37 => vec!["a600"],
            _ if has(b"A4000") => vec!["a4000"],
            _ if has(b"A1200") || has(b"gayle") => vec!["a1200", "a600"],
            _ if has(b"A3000") => vec!["a3000"],
            _ => vec!["a500", "a500plus", "a600", "a2000", "a1200", "a4000", "a3000"],
        };
        return i;
    }
    i.extended = true;
    (i.name, i.models) = if has(b"cd32") || has(b"CD32") || has(b"cdui") {
        ("CD32 extended ROM".into(), vec!["cd32"])
    } else if has(b"cdtv") || has(b"CDTV") {
        ("CDTV extended ROM".into(), vec!["cdtv"])
    } else {
        (format!("Unknown ROM ({crc:08X})"), vec![])
    };
    i
}
