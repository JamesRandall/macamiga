//! Akiko: the CD32's odd-job chip. It turns chunky pixels into planes, and
//! looks after the CD and a kilobyte of memory for saved games.

use crate::board::Board;
use crate::state::{State, Sync};

#[derive(Default)]
pub struct Akiko {
    input: [u32; 8],
    output: [u32; 8],
    in_at: u8,
    out_at: u8,
}
impl Sync for Akiko {
    fn sync(&mut self, s: &mut State) {
        self.input.sync(s);
        self.output.sync(s);
        self.in_at.sync(s);
        self.out_at.sync(s);
    }
}
impl Akiko {
    pub fn reset(&mut self) {}
    pub fn interrupting(&self) -> bool {
        false
    }
    fn convert(&mut self) {
        self.output = [0; 8];
        for i in 0..32 {
            let v = self.input[i / 4] >> (24 - 8 * (i % 4)) & 0xFF;
            for p in 0..8 {
                self.output[p] |= (v >> p & 1) << (31 - i);
            }
        }
    }
}

impl Board {
    pub(crate) fn akiko_read(&mut self, a: u32, size: u32) -> u32 {
        let k = self.akiko.as_mut().unwrap();
        let v = match a & 0xFFFC {
            0 => 0xC0CA_CAFE,
            0x38 => {
                let v = k.output[k.out_at as usize & 7];
                if a & 2 != 0 {
                    k.out_at = (k.out_at + 1) & 7;
                }
                v
            }
            _ => 0,
        };
        let v = if a & 2 != 0 { v & 0xFFFF } else { v >> 16 };
        if size == 2 { v } else if a & 1 != 0 { v & 0xFF } else { v >> 8 }
    }
    pub(crate) fn akiko_write(&mut self, a: u32, size: u32, v: u32) {
        let k = self.akiko.as_mut().unwrap();
        if a & 0xFFFC == 0x38 && size == 2 {
            let i = k.in_at as usize & 7;
            if a & 2 == 0 {
                k.input[i] = k.input[i] & 0xFFFF | v << 16;
            } else {
                k.input[i] = k.input[i] & 0xFFFF_0000 | v;
                k.in_at += 1;
                if k.in_at == 8 {
                    k.in_at = 0;
                    k.out_at = 0;
                    k.convert();
                }
            }
        }
    }
}
