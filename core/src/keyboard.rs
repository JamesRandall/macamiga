//! The keyboard, which has a processor of its own: it sends a byte for
//! every key pressed or let go, and waits to be told it's been heard.

use crate::board::Board;
use std::collections::VecDeque;

#[derive(Clone, Default)]
pub struct Keyboard {
    queue: VecDeque<u8>,
    /// When the byte being sent will have arrived.
    arrives: u64,
    sending: bool,
    waiting: bool,
    /// Since when its line's been held down.
    held: u64,
    down: bool,
    /// Keys that are down, by their codes.
    pub keys: [u8; 16],
    pub caps: bool,
}

impl crate::state::Sync for Keyboard {
    fn sync(&mut self, s: &mut crate::state::State) {
        s.deque(&mut self.queue, 1000);
        self.arrives.sync(s);
        self.sending.sync(s);
        self.waiting.sync(s);
        self.held.sync(s);
        self.down.sync(s);
        self.keys.sync(s);
        self.caps.sync(s);
    }
}
pub const CAPS: u8 = 0x62;

impl Keyboard {
    pub fn reset(&mut self) {
        *self = Keyboard::default();
        // It's tested itself, and here are the keys that were down (none).
        self.queue.extend([0xFD, 0xFE]);
    }
    pub fn key(&mut self, code: u8, down: bool) {
        let code = code & 0x7F;
        let (i, bit) = (code as usize / 8, 1 << (code & 7));
        if (self.keys[i] & bit != 0) == down {
            return;
        }
        if down { self.keys[i] |= bit } else { self.keys[i] &= !bit }
        if code == CAPS {
            // It has a light, and only says when that changes.
            if down {
                self.caps = !self.caps;
                self.queue.push_back(CAPS | if self.caps { 0 } else { 0x80 });
            }
            return;
        }
        if self.queue.len() < 200 {
            self.queue.push_back(code | if down { 0 } else { 0x80 });
        }
    }
    /// Control and both Amiga keys, the last of them just pressed: the keyboard pulls the reset line itself.
    pub fn asks_for_reset(&self, last: u8) -> bool {
        let keys = [0x63, 0x66, 0x67];
        keys.contains(&(last & 0x7F)) && keys.iter().all(|&k| self.is_down(k))
    }
    pub fn is_down(&self, code: u8) -> bool {
        self.keys[code as usize / 8] >> (code & 7) & 1 != 0
    }
    /// How many are still to be sent.
    pub fn pending(&self) -> usize {
        self.queue.len() + self.sending as usize
    }
    #[inline]
    pub fn busy(&self) -> bool {
        self.sending || !self.queue.is_empty()
    }
    pub fn handshake(&mut self, down: bool, now: u64) {
        if down {
            self.held = now;
        } else if self.down && now - self.held > 3 {
            // (It should be 85 microseconds, but it's more forgiving than that.)
            self.waiting = false;
        }
        self.down = down;
    }
}

impl Board {
    pub(crate) fn keyboard_tick(&mut self) {
        let k = &mut self.keyboard;
        if k.sending {
            if self.now >= k.arrives {
                k.sending = false;
                k.waiting = true;
                k.arrives = self.now;
                if let Some(v) = k.queue.pop_front() {
                    self.cia[0].serial_in(!v.rotate_left(1));
                    self.cia_lines();
                }
            }
        } else if !k.down && (!k.waiting || self.now > k.arrives + 507_000) {
            // Eight bits, 60 microseconds each. (After a seventh of a second it gives up waiting.)
            k.sending = true;
            k.arrives = self.now + 1700;
        }
    }
}
