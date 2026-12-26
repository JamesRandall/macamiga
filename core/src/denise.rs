//! Denise (and Lisa): bitplanes and sprites into pixels.
//!
//! It works a colour clock at a time: two lores pixels, each made of four
//! of superhires'. Planes are loaded into its shifters when its own count
//! matches the scroll, as the real one does, so writing to its registers
//! part way along a line does what it should.

use crate::agnus::{Chipset, LINE, LINES};
use crate::state::{State, Sync};

/// Pixels in a whole line, blanking and all: superhires, and so in hires half of it.
pub const WIDE: usize = LINE * 8;

pub struct Frame {
    /// `WIDE` or half that across, and every line twice: interlaced fields weave.
    pub pixels: Vec<u32>,
    pub width: usize,
    pub lines: usize,
    pub interlaced: bool,
    /// The lines and lores pixels where bitplanes have been showing.
    pub used: Used,
    pub number: u64,
}
#[derive(Clone, Copy, Debug)]
pub struct Used {
    pub left: u16,
    pub right: u16,
    pub top: u16,
    pub bottom: u16,
}
const NOTHING: Used = Used { left: 9999, right: 0, top: 9999, bottom: 0 };

#[derive(Clone, Copy, Default)]
struct Sprite {
    pos: u16,
    ctl: u16,
    data: [u64; 2],
    armed: bool,
    /// What's left to show, in lores pixels or halves of them.
    shift: [u64; 2],
}

/// A lores pixel on its way out, before it has a colour: its playfields' bits and its sprites', by quarters.
#[derive(Clone, Copy, Default)]
struct Pixel {
    code: [u8; 4],
    sprites: [u16; 4],
    open: bool,
    fine: bool,
}

pub struct Denise {
    chipset: Chipset,
    pub bplcon0: u16,
    pub bplcon1: u16,
    pub bplcon2: u16,
    pub bplcon3: u16,
    pub bplcon4: u16,
    pub fmode: u16,
    pub diwstrt: u16,
    pub diwstop: u16,
    pub diwhigh: u16,
    pub clxcon: u16,
    pub clxcon2: u16,
    pub clxdat: u16,
    /// 24 bits each, red at the top, with 0x1000000 for genlock's sake.
    pub colours: [u32; 256],
    /// The same as pixels: alpha, blue, green, red. The second half's for extra half-brite.
    rgba: [u32; 256],
    dat: [u64; 8],
    /// All the planes as they were when plane 1 arrived: the next words can be here before the scroll's reached.
    latch: [u64; 8],
    shift: [u64; 8],
    pending: [bool; 2],
    /// Pixels before the shifters are empty.
    left: u8,
    sprites: [Sprite; 8],
    /// Sprites with something in their shifters, and those waiting for their place.
    showing: u8,
    armed: u8,
    /// The display window's open.
    open: bool,
    open_at: u16,
    close_at: u16,
    /// BPL1DAT's been written on this line.
    fetched: bool,
    planes: u8,
    resolution: u8,
    held: u32,
    /// Playfield codes gone by, for scrolling by less than a pixel.
    history: [[u8; 4]; 2],
    /// Palette writes, on their way.
    late: [(u16, u16); 4],
    late_count: u8,
    /// Colours are looked up two colour clocks after everything else.
    pipe: [[Pixel; 2]; 4],
    /// Those that are nothing but border.
    plain: u8,
    last_row: usize,

    pub frame: Frame,
    pub finished: Frame,
    pub ready: bool,
    row: usize,
    /// Superhires has been seen, so keep every pixel of it.
    superhires: bool,
    /// Don't draw: it's going too fast to be seen, or being replayed.
    pub hidden: bool,
    /// What to show, for debuggers: planes, and sprites.
    pub show_planes: u8,
    pub show_sprites: u8,
    used: Used,
}

fn frame() -> Frame {
    Frame { pixels: vec![0xFF00_0000; WIDE / 2 * 2 * 626], width: WIDE / 2, lines: 313, interlaced: false, used: NOTHING, number: 0 }
}

impl Denise {
    pub fn new(chipset: Chipset) -> Denise {
        let mut d = Denise {
            chipset, bplcon0: 0, bplcon1: 0, bplcon2: 0, bplcon3: 0, bplcon4: 0, fmode: 0, diwstrt: 0, diwstop: 0, diwhigh: 0, clxcon: 0, clxcon2: 0, clxdat: 0,
            colours: [0; 256], rgba: [0xFF00_0000; 256], dat: [0; 8], latch: [0; 8], shift: [0; 8], pending: [false; 2], left: 0, sprites: Default::default(), showing: 0, armed: 0, open: false, open_at: 0, close_at: 0x100,
            fetched: false, planes: 0, resolution: 0, held: 0xFF00_0000, history: [[0; 4]; 2], late: [(0, 0); 4], late_count: 0, pipe: Default::default(), plain: 0xF, last_row: 0, frame: frame(), finished: frame(), ready: false, row: 0, superhires: false, hidden: false,
            show_planes: 0xFF, show_sprites: 0xFF, used: NOTHING,
        };
        d.reset();
        d
    }
    pub fn reset(&mut self) {
        (self.bplcon0, self.bplcon1, self.bplcon2, self.bplcon3, self.bplcon4, self.fmode) = (0, 0, 0, 0xC00, 0x11, 0);
        self.diwhigh = 0;
        self.window();
        self.plan();
        (self.clxcon, self.clxcon2) = (0, 0);
    }
    fn aga(&self) -> bool {
        self.chipset == Chipset::Aga
    }
    fn ecs(&self) -> bool {
        self.chipset >= Chipset::Ecs
    }

    // MARK: Registers

    pub fn plan(&mut self) {
        let c = self.bplcon0;
        self.resolution = if c & 0x8000 != 0 { 1 } else if c & 0x40 != 0 && self.ecs() { 2 } else { 0 };
        let n = (c >> 12 & 7) as u8 | if self.aga() { (c >> 1 & 8) as u8 } else { 0 };
        self.planes = match self.chipset {
            Chipset::Aga => n.min(8),
            _ if self.resolution == 0 => n.min(6),
            _ => if n > 4 { 0 } else { n },
        };
    }
    pub fn window(&mut self) {
        let (mut a, mut b) = (self.diwstrt & 0xFF, self.diwstop & 0xFF | 0x100);
        if self.diwhigh & 0x8000 != 0 && self.ecs() {
            a |= (self.diwhigh & 0x20) << 3;
            b = b & 0xFF | (self.diwhigh >> 8 & 0x20) << 3;
        }
        (self.open_at, self.close_at) = (a, b);
    }
    /// A plane's been fetched. The first sets them all off.
    #[inline]
    pub fn plane(&mut self, p: usize, v: u64) {
        self.dat[p] = v;
        if p == 0 {
            self.latch = self.dat;
            self.pending = [true; 2];
            self.fetched = true;
        }
    }
    pub fn sprite_pos(&mut self, n: usize, v: u16) {
        self.sprites[n].pos = v;
    }
    pub fn sprite_ctl(&mut self, n: usize, v: u16) {
        self.sprites[n].ctl = v;
        self.armed &= !(1 << n);
    }
    pub fn sprite_data(&mut self, n: usize, b: bool, v: u64) {
        self.sprites[n].data[b as usize] = v;
        if !b {
            self.armed |= 1 << n;
        }
    }
    /// Where a sprite starts, in lores pixels.
    fn sprite_at(&self, n: usize) -> u16 {
        let s = &self.sprites[n];
        (s.pos & 0xFF) << 1 | s.ctl & 1
    }

    pub fn palette(&mut self, n: usize, v: u16) {
        // (It gets there half way through the clock.)
        if self.late_count as usize == self.late.len() {
            self.settle();
        }
        self.late[self.late_count as usize] = (n as u16, v);
        self.late_count += 1;
    }
    #[cold]
    fn settle(&mut self) {
        for i in 0..self.late_count as usize {
            let (n, v) = self.late[i];
            self.set_colour(n as usize, v);
        }
        self.late_count = 0;
    }
    fn set_colour(&mut self, n: usize, v: u16) {
        let spread = |v: u32| (v >> 8 & 15) << 16 | (v >> 4 & 15) << 8 | v & 15;
        let v = v as u32;
        let i = if self.aga() {
            let i = (self.bplcon3 >> 13) as usize * 32 + n;
            if self.bplcon3 & 0x200 != 0 {
                self.colours[i] = self.colours[i] & 0xF0F0F0 | spread(v);
            } else {
                self.colours[i] = spread(v) * 17;
            }
            i
        } else {
            self.colours[n] = spread(v) * 17;
            n
        };
        self.refresh(i);
    }
    fn refresh(&mut self, i: usize) {
        self.rgba[i] = rgba(self.colours[i]);
    }
    pub fn colour(&self, n: usize) -> u16 {
        // AGA can read its palette back.
        let c = self.colours[(self.bplcon3 >> 13) as usize * 32 + n];
        let c = if self.bplcon3 & 0x200 != 0 { c } else { c >> 4 };
        (c >> 8 & 0xF00 | c >> 4 & 0xF0 | c & 0xF) as u16
    }

    // MARK: Drawing

    pub fn line_start(&mut self, v: u16, lof: bool) {
        let laced = self.bplcon0 & 4 != 0;
        self.last_row = self.row;
        self.row = (v as usize * 2 + (laced && !lof) as usize) * self.frame.width;
        let need = self.row + 2 * self.frame.width;
        if self.frame.pixels.len() < need && (v as usize) < LINES {
            self.frame.pixels.resize(need, 0xFF00_0000);
        }
        self.fetched = false;
        if self.resolution == 2 {
            self.superhires = true;
        }
    }

    pub fn frame_end(&mut self, lines: usize, number: u64) {
        let laced = self.bplcon0 & 4 != 0;
        self.frame.lines = lines;
        self.frame.interlaced = laced;
        self.frame.used = self.used;
        self.frame.number = number;
        self.used = NOTHING;
        if !self.hidden {
            std::mem::swap(&mut self.frame, &mut self.finished);
            let width = if self.superhires { WIDE } else { WIDE / 2 };
            let n = width * 2 * lines.max(313);
            if self.frame.width != width || self.frame.pixels.len() != n {
                self.frame.pixels.clear();
                self.frame.pixels.resize(n, 0xFF00_0000);
                self.frame.width = width;
            }
            if laced && self.finished.width == width && self.finished.pixels.len() == n {
                // The other field stays.
                self.frame.pixels.copy_from_slice(&self.finished.pixels);
            }
            self.ready = true;
        }
        self.superhires = false;
    }

    /// The two lores pixels that go in during this colour clock, and the two that come out.
    #[inline]
    pub fn pixels(&mut self, h: u16, v: u16) {
        let count = h * 2 + 3;
        let slot = h as usize & 3;
        // Nothing going on: border, or blank.
        if !self.open && self.left == 0 && self.showing == 0 && self.armed == 0 && count != self.open_at && count + 1 != self.open_at && self.pending == [false; 2] {
            if self.plain & 1 << slot == 0 {
                self.plain |= 1 << slot;
                self.pipe[slot] = Default::default();
            }
        } else {
            self.plain &= !(1 << slot);
            self.pipe[slot] = [self.pixel(count, v), self.pixel(count + 1, v)];
        }
        // (The end of a line comes out during the next.)
        let (row, x) = if h >= 2 { (self.row, h as usize - 2) } else { (self.last_row, LINE - 3 + h as usize) };
        let n = self.frame.width / LINE;
        let at = row + x * n;
        let slot = (slot + 2) & 3;
        if self.plain & 1 << slot != 0 && self.late_count == 0 {
            let c = if self.bplcon3 & 0x20 != 0 && self.bplcon0 & 1 != 0 && self.ecs() { 0xFF00_0000 } else { self.rgba[0] };
            self.held = self.rgba[0];
            if let Some(p) = self.frame.pixels.get_mut(at..at + n) {
                p.fill(c);
            }
            return;
        }
        let two = self.pipe[slot];
        self.show(at, two[0]);
        if self.late_count > 0 {
            self.settle();
        }
        self.show(at + n / 2, two[1]);
    }

    #[inline]
    fn pixel(&mut self, count: u16, v: u16) -> Pixel {
        // (The window's register counts wrap at 9 bits.)
        let place = count & 0x1FF;
        if place == self.open_at {
            self.open = true;
        }
        if place == self.close_at {
            self.open = false;
        }
        let res = self.resolution as u32;
        // Loading the shifters, each playfield when its scroll says.
        if self.pending != [false; 2] {
            let width = 16u16 << [0, 1, 1, 2][(self.fmode & 3) as usize];
            let mask = (width >> res) - 1;
            let c1 = self.bplcon1;
            let now = count.wrapping_sub(1) & mask;
            for f in 0..2 {
                let s = c1 >> (4 * f);
                let s = if self.aga() { s & 15 | (s >> 6 & 0x30) } else { s & 15 };
                if self.pending[f] && now == s & mask {
                    self.pending[f] = false;
                    self.left = mask as u8 + 1;
                    for p in (f..8).step_by(2) {
                        self.shift[p] = self.latch[p];
                    }
                }
            }
        }
        self.left = self.left.saturating_sub(1);
        // The planes' bits, for each part of the pixel.
        let mut code = [0u8; 4];
        let planes = self.planes as usize;
        let parts = 1usize << res;
        if planes > 0 {
            let show = self.show_planes;
            for c in code.iter_mut().take(parts) {
                let mut k = 0;
                for p in 0..planes {
                    k |= ((self.shift[p] >> 63) as u8) << p;
                    self.shift[p] <<= 1;
                }
                *c = k & show;
            }
        }
        if self.aga() && self.bplcon1 & 0x3300 != 0 {
            self.fine_scroll(&mut code, res);
        } else {
            match res {
                0 => code = [code[0]; 4],
                1 => code = [code[0], code[0], code[1], code[1]],
                _ => {}
            }
        }
        // Sprites: which start here, and what they show.
        let mut sprites = [0u16; 4];
        if self.armed != 0 {
            for n in 0..8 {
                if self.armed & 1 << n != 0 && self.sprite_at(n) + 1 == count {
                    let s = &mut self.sprites[n];
                    s.shift = s.data;
                    self.showing |= 1 << n;
                }
            }
        }
        if self.showing != 0 {
            self.sprite_bits(&mut sprites);
            // (They're only seen once plane 1 has been fetched on the line.)
            if !self.fetched && self.bplcon3 & 2 == 0 {
                sprites = [0; 4];
            }
        }
        // (And until then it's all border.)
        let open = self.open && self.fetched;
        if open && self.planes > 0 && self.fetched {
            let u = &mut self.used;
            u.left = u.left.min(count);
            u.right = u.right.max(count);
            u.top = u.top.min(v);
            u.bottom = v;
        }
        self.collide(code[0], sprites[0], open);
        let fine = res == 2 || self.aga() && (sprites[0] != sprites[1] || sprites[2] != sprites[3] || self.bplcon1 & 0x3300 != 0);
        Pixel { code, sprites, open, fine }
    }

    /// Gives a pixel its colours, and puts it in the picture.
    #[inline]
    fn show(&mut self, at: usize, p: Pixel) {
        let Pixel { code, sprites, open, fine } = p;
        let wide = self.frame.width == WIDE;
        let mut out = [0u32; 4];
        if self.resolution == 2 && self.chipset == Chipset::Ecs {
            // The ECS Denise has colours 0, 5, 10 and 15 in superhires, and two bits of each gun to a pixel:
            // the top two in the first of a pair, and the bottom two in the second.
            for i in 0..4 {
                let c = self.colour_of((code[i] & 3) * 5, sprites[i], open);
                let two = c >> if i & 1 == 0 { 2 } else { 0 } & 0x03_0303;
                out[i] = 0xFF00_0000 | two * 0x55;
            }
        } else if fine {
            for i in 0..4 {
                out[i] = self.colour_of(code[i], sprites[i], open);
            }
        } else {
            let a = self.colour_of(code[0], sprites[0], open);
            // (HAM in hires has to do every pixel.)
            let same = code[2] == code[0] && sprites[2] == sprites[0] && (self.resolution == 0 || self.bplcon0 & 0x800 == 0);
            let b = if same { a } else { self.colour_of(code[2], sprites[2], open) };
            out = [a, a, b, b];
        }
        let Some(p) = self.frame.pixels.get_mut(at..at + if wide { 4 } else { 2 }) else { return };
        if wide {
            p.copy_from_slice(&out);
        } else {
            p[0] = out[0];
            p[1] = out[2];
        }
    }

    #[cold]
    fn fine_scroll(&mut self, code: &mut [u8; 4], res: u32) {
        let c = match res {
            0 => [code[0]; 4],
            1 => [code[0], code[0], code[1], code[1]],
            _ => *code,
        };
        let mut out = [0u8; 4];
        for f in 0..2 {
            let by = (self.bplcon1 >> (8 + 4 * f) & 3) as usize;
            let mask = 0x55 << f;
            for i in 0..4 {
                out[i] |= if i >= by { c[i - by] & mask } else { self.history[f][4 + i - by] };
            }
            for i in 0..4 {
                self.history[f][i] = c[i] & mask;
            }
        }
        *code = out;
    }

    /// Two bits for each sprite, sprite 0's at the bottom.
    #[inline]
    fn sprite_bits(&mut self, out: &mut [u16; 4]) {
        // Lores pixels, unless told otherwise.
        let res = if self.ecs() {
            match self.bplcon3 >> 6 & 3 {
                0 if self.resolution == 2 && !self.aga() => 1,
                0 | 1 => 0,
                n => n as u32 - 1,
            }
        } else {
            0
        };
        for n in 0..8 {
            if self.showing & 1 << n == 0 {
                continue;
            }
            let s = &mut self.sprites[n];
            let mut last = 0;
            for (i, o) in out.iter_mut().enumerate() {
                if i % (4 >> res) == 0 {
                    last = (s.shift[0] >> 63 | s.shift[1] >> 62 & 2) as u16;
                    s.shift[0] <<= 1;
                    s.shift[1] <<= 1;
                }
                *o |= last << (2 * n);
            }
            if s.shift == [0; 2] {
                self.showing &= !(1 << n);
            }
        }
        if self.show_sprites != 0xFF {
            let mut m = 0;
            for n in 0..8 {
                if self.show_sprites >> n & 1 != 0 {
                    m |= 3 << (2 * n);
                }
            }
            out.iter_mut().for_each(|o| *o &= m);
        }
    }

    #[inline]
    fn collide(&mut self, code: u8, sprites: u16, open: bool) {
        if !open {
            return;
        }
        let c = self.clxcon;
        let mut enabled = (c >> 6 & 0x3F) as u8;
        let mut want = (c & 0x3F) as u8;
        if self.aga() {
            enabled |= (self.clxcon2 & 0xC0) as u8;
            want |= (self.clxcon2 << 6 & 0xC0) as u8;
        }
        let off = (code ^ want) & enabled;
        let odd = off & 0x55 == 0;
        let even = off & 0xAA == 0;
        let mut r = (odd && even) as u16;
        if sprites != 0 {
            let any = sprites | sprites >> 1;
            let mut s = 0u16;
            for g in 0..4 {
                let two = any >> (4 * g) & 1 != 0 || any >> (4 * g + 2) & 1 != 0 && c >> (12 + g) & 1 != 0;
                s |= (two as u16) << g;
            }
            if odd {
                r |= s << 1;
            }
            if even {
                r |= s << 5;
            }
            let has = |i: u16| s >> i & 1;
            r |= (has(0) & has(1)) << 9 | (has(0) & has(2)) << 10 | (has(0) & has(3)) << 11 | (has(1) & has(2)) << 12 | (has(1) & has(3)) << 13 | (has(2) & has(3)) << 14;
        }
        self.clxdat |= r;
    }

    #[inline]
    fn colour_of(&mut self, code: u8, sprites: u16, open: bool) -> u32 {
        let ecs = self.ecs() && self.bplcon0 & 1 != 0;
        if !open {
            self.held = self.rgba[0];
            if ecs && self.bplcon3 & 0x20 != 0 {
                return 0xFF00_0000;
            }
            if !(self.aga() && ecs && self.bplcon3 & 2 != 0) || sprites == 0 {
                return self.rgba[0];
            }
        }
        let code = if open { code } else { 0 };
        let dual = self.bplcon0 & 0x400 != 0;
        // How far back the playfield is, in pairs of sprites, and its colour.
        let (depth, colour);
        if dual {
            let odd = code & 1 | code >> 1 & 2 | code >> 2 & 4 | code >> 3 & 8;
            let even = code >> 1 & 1 | code >> 2 & 2 | code >> 3 & 4 | code >> 4 & 8;
            let second_first = self.bplcon2 & 0x40 != 0;
            let (p1, p2) = (self.bplcon2 & 7, self.bplcon2 >> 3 & 7);
            let offset = if self.aga() { [0, 2, 4, 8, 16, 32, 64, 128][(self.bplcon3 >> 10 & 7) as usize] } else { 8 };
            // (A priority that's out of range makes a playfield vanish, but it still hides what's behind.)
            let (odd, even) = if self.aga() { (odd, even) } else if odd != 0 && (even == 0 || !second_first) {
                if p1 > 4 { (0, 0) } else { (odd, 0) }
            } else if p2 > 4 { (0, 0) } else { (0, even) };
            (depth, colour) = if odd != 0 && (even == 0 || !second_first) { (p1, odd) } else if even != 0 { (p2, even.wrapping_add(offset)) } else { (8, 0) };
        } else {
            // (An out of range priority leaves only the fifth plane, which some games' panels depend on.)
            colour = if !self.aga() && self.bplcon2 >> 3 & 7 > 4 && code & 16 != 0 { 16 } else { code };
            depth = if code != 0 { self.bplcon2 >> 3 & 7 } else { 8 };
        }
        if sprites != 0 {
            let any = sprites | sprites >> 1;
            for pair in 0..4 {
                let two = sprites >> (4 * pair) & 15;
                if two == 0 {
                    continue;
                }
                if pair >= depth {
                    break;
                }
                let attached = self.sprites[pair as usize * 2 + 1].ctl & 0x80 != 0;
                let (odd_base, even_base) = if self.aga() { ((self.bplcon4 & 15) << 4, self.bplcon4 & 0xF0) } else { (16, 16) };
                let i = if attached {
                    odd_base + two
                } else if any >> (4 * pair) & 1 != 0 {
                    even_base + pair * 4 + (two & 3)
                } else {
                    odd_base + pair * 4 + (two >> 2)
                };
                // (HAM carries on underneath.)
                if self.bplcon0 & 0x800 != 0 {
                    self.ham(code);
                }
                return self.rgba[i as usize & 0xFF];
            }
        }
        if dual {
            return self.rgba[colour as usize];
        }
        if self.bplcon0 & 0x800 != 0 {
            return self.ham(code);
        }
        if self.aga() {
            if self.planes == 6 && self.bplcon2 & 0x200 == 0 && self.bplcon0 & 0x8040 == 0 {
                return self.half_bright(colour);
            }
            return self.rgba[(colour ^ (self.bplcon4 >> 8) as u8) as usize];
        }
        if colour & 0x20 != 0 && !(self.ecs() && self.bplcon2 & 0x200 != 0) {
            return self.half_bright(colour);
        }
        self.rgba[colour as usize & 0x1F]
    }
    fn half_bright(&self, colour: u8) -> u32 {
        let c = self.rgba[colour as usize & 0x1F];
        if colour & 0x20 != 0 { c >> 1 & 0x007F_7F7F | 0xFF00_0000 } else { c }
    }

    fn ham(&mut self, code: u8) -> u32 {
        if self.aga() && self.planes == 8 {
            let v = (code & 0xFC) as u32;
            // (The bottom two bits stay as they were.)
            self.held = match code & 3 {
                0 => self.rgba[(code >> 2 ^ (self.bplcon4 >> 8) as u8) as usize],
                1 => self.held & 0xFF03_FFFF | v << 16,
                2 => self.held & 0xFFFF_FF03 | v,
                _ => self.held & 0xFFFF_03FF | v << 8,
            };
            return self.held;
        }
        let v = (code & 15) as u32 * 17;
        self.held = match code >> 4 & 3 {
            0 => self.rgba[code as usize & 15],
            1 => self.held & 0xFF00_FFFF | v << 16,
            2 => self.held & 0xFFFF_FF00 | v,
            _ => self.held & 0xFFFF_00FF | v << 8,
        };
        self.held
    }

    /// A sprite as it is: where it starts, whether it's attached, and its data.
    pub fn sprite(&self, n: usize) -> (u16, bool, [u64; 2], bool) {
        (self.sprite_at(n), self.sprites[n].ctl & 0x80 != 0, self.sprites[n].data, self.armed >> n & 1 != 0)
    }
    pub fn pixel_of(&self, i: usize) -> u32 {
        self.rgba[i]
    }
}

fn rgba(c: u32) -> u32 {
    0xFF00_0000 | (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF
}

impl Denise {
    /// This goes at the end of a saved state, which older ones don't have.
    pub fn sync_latch(&mut self, s: &mut State) {
        if s.at_end() {
            self.latch = self.dat;
        } else {
            self.latch.sync(s);
        }
    }
}

impl Sync for Denise {
    fn sync(&mut self, s: &mut State) {
        self.bplcon0.sync(s);
        self.bplcon1.sync(s);
        self.bplcon2.sync(s);
        self.bplcon3.sync(s);
        self.bplcon4.sync(s);
        self.fmode.sync(s);
        self.diwstrt.sync(s);
        self.diwstop.sync(s);
        self.diwhigh.sync(s);
        self.clxcon.sync(s);
        self.clxcon2.sync(s);
        self.clxdat.sync(s);
        self.colours.sync(s);
        self.dat.sync(s);
        self.shift.sync(s);
        self.pending.sync(s);
        self.left.sync(s);
        for p in self.sprites.iter_mut() {
            p.pos.sync(s);
            p.ctl.sync(s);
            p.data.sync(s);
            p.armed.sync(s);
            p.shift.sync(s);
        }
        self.showing.sync(s);
        self.armed.sync(s);
        self.open.sync(s);
        self.fetched.sync(s);
        self.held.sync(s);
        self.history.sync(s);
        for l in self.late.iter_mut() {
            l.0.sync(s);
            l.1.sync(s);
        }
        self.late_count.sync(s);
        for p in self.pipe.iter_mut().flatten() {
            p.code.sync(s);
            p.sprites.sync(s);
            p.open.sync(s);
            p.fine.sync(s);
        }
        self.plain.sync(s);
        self.superhires.sync(s);
        if s.loading() {
            for i in 0..256 {
                self.refresh(i);
            }
            self.window();
            self.plan();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Planes that are all the same stay together, however far they're scrolled.
    #[test]
    fn scrolling_keeps_planes_together() {
        for scroll in 0..16u16 {
            let mut d = Denise::new(Chipset::Ocs);
            d.bplcon0 = 0x4000;
            d.bplcon1 = scroll * 0x11;
            d.plan();
            let mut seen = [false; 2];
            for h in 0x28..0xD0u16 {
                let p = [0, 4, 0, 2, 0, 3, 0, 1][h as usize & 7];
                if p > 0 {
                    d.plane(p - 1, if h & 8 != 0 { u64::MAX } else { 0 });
                }
                for i in 0..2 {
                    let code = d.pixel(h * 2 + 3 + i, 100).code[0];
                    assert!(code == 0 || code == 15, "scrolled by {scroll}, planes {code:04b} at clock {h:#x}");
                    seen[(code != 0) as usize] = true;
                }
            }
            assert_eq!(seen, [true; 2]);
        }
    }
}
