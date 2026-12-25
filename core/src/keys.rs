//! The keyboard's keys: their codes, their names, and what types what.

pub const SHIFT: u8 = 0x60;

/// Names agents and the app use. Characters are for the American layout, which every Kickstart starts with.
pub const KEYS: [(&str, u8); 96] = [
    ("`", 0x00), ("1", 0x01), ("2", 0x02), ("3", 0x03), ("4", 0x04), ("5", 0x05), ("6", 0x06), ("7", 0x07), ("8", 0x08), ("9", 0x09), ("0", 0x0A), ("-", 0x0B), ("=", 0x0C), ("\\", 0x0D),
    ("Q", 0x10), ("W", 0x11), ("E", 0x12), ("R", 0x13), ("T", 0x14), ("Y", 0x15), ("U", 0x16), ("I", 0x17), ("O", 0x18), ("P", 0x19), ("[", 0x1A), ("]", 0x1B),
    ("A", 0x20), ("S", 0x21), ("D", 0x22), ("F", 0x23), ("G", 0x24), ("H", 0x25), ("J", 0x26), ("K", 0x27), ("L", 0x28), (";", 0x29), ("'", 0x2A), ("HASH", 0x2B),
    ("LESS", 0x30), ("Z", 0x31), ("X", 0x32), ("C", 0x33), ("V", 0x34), ("B", 0x35), ("N", 0x36), ("M", 0x37), (",", 0x38), (".", 0x39), ("/", 0x3A),
    ("SPACE", 0x40), ("BACKSPACE", 0x41), ("TAB", 0x42), ("ENTER", 0x43), ("RETURN", 0x44), ("ESC", 0x45), ("DEL", 0x46), ("UP", 0x4C), ("DOWN", 0x4D), ("RIGHT", 0x4E), ("LEFT", 0x4F),
    ("F1", 0x50), ("F2", 0x51), ("F3", 0x52), ("F4", 0x53), ("F5", 0x54), ("F6", 0x55), ("F7", 0x56), ("F8", 0x57), ("F9", 0x58), ("F10", 0x59), ("HELP", 0x5F),
    ("LSHIFT", 0x60), ("RSHIFT", 0x61), ("CAPSLOCK", 0x62), ("CTRL", 0x63), ("LALT", 0x64), ("RALT", 0x65), ("LAMIGA", 0x66), ("RAMIGA", 0x67),
    ("NUM0", 0x0F), ("NUM1", 0x1D), ("NUM2", 0x1E), ("NUM3", 0x1F), ("NUM4", 0x2D), ("NUM5", 0x2E), ("NUM6", 0x2F), ("NUM7", 0x3D), ("NUM8", 0x3E), ("NUM9", 0x3F), ("NUM.", 0x3C), ("NUM-", 0x4A), ("NUM+", 0x5E), ("NUM(", 0x5A), ("NUM)", 0x5B), ("NUM/", 0x5C), ("NUM*", 0x5D),
];

pub fn named(n: &str) -> Option<u8> {
    let n = n.to_uppercase();
    let n = match n.as_str() {
        "SHIFT" => "LSHIFT",
        "ALT" => "LALT",
        "AMIGA" => "RAMIGA",
        "CONTROL" => "CTRL",
        "ESCAPE" => "ESC",
        "DELETE" => "DEL",
        " " => "SPACE",
        "\n" => "RETURN",
        n => n,
    };
    KEYS.iter().find(|k| k.0 == n).map(|k| k.1)
}

/// The key that types a character, and whether with shift.
pub fn for_character(c: char) -> Option<(u8, bool)> {
    if c.is_ascii_alphabetic() {
        return named(&c.to_string()).map(|k| (k, c.is_ascii_uppercase()));
    }
    if let Some(i) = "!@#$%^&*()_+|~{}:\"<>?".find(c) {
        return named(&"1234567890-=\\`[];',./"[i..i + 1]).map(|k| (k, true));
    }
    match c {
        '\n' | '\r' => Some((0x44, false)),
        '\t' => Some((0x42, false)),
        '\u{1B}' => Some((0x45, false)),
        '\u{8}' => Some((0x41, false)),
        _ => named(&c.to_string()).map(|k| (k, false)),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn types() {
        assert_eq!(super::for_character('"'), Some((0x2A, true)));
        assert_eq!(super::for_character('?'), Some((0x3A, true)));
        assert_eq!(super::for_character('~'), Some((0, true)));
        assert_eq!(super::for_character('a'), Some((0x20, false)));
        for c in ' '..='~' {
            assert!(super::for_character(c).is_some(), "{c}");
        }
    }
}
