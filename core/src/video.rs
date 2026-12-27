//! The video chip: the K2GE of the colour console, and the K1GE of the grey
//! one, which is the same without the colours. It works out each line of the
//! picture two lines before it's seen, and looks up the colours as it's shown.

use crate::state::{State, Sync};

pub const WIDTH: usize = 160;
pub const HEIGHT: usize = 152;
/// Clocks in a line, and lines in a frame.
pub const LINE: u64 = 515;
pub const LINES: u16 = 199;
/// When a line's first dot leaves, and how long each takes.
const FIRST: u64 = 8;
const DOT: u64 = 2;
/// How far into a line the next one's scrolling is settled.
const SETTLED: u64 = 200;
/// How many times video memory can be used in a line before there's no time to look at every sprite.
const ACCESSES: u32 = 19;

// Where things are, from 8000h.
const REFRESH: usize = 0x06;
const PRIORITY: usize = 0x30;
const SCROLL: usize = 0x32;
const SHADES: usize = 0x100;
const BACKGROUND: usize = 0x118;
const COLOURS: usize = 0x200;
/// The grey games' shades as colours, for sprites and then each plane; what's behind everything; and round the window.
const GREY_COLOURS: usize = 0x380;
const BEHIND: usize = 0x3E0;
pub const OUTSIDE: usize = 0x3F0;
const MODE: usize = 0x7E2;
const LOCK: usize = 0x7F0;
pub const SPRITES: usize = 0x800;
pub const SPRITE_COLOURS: usize = 0xC00;
pub const MAPS: usize = 0x1000;
pub const TILES: usize = 0x2000;

pub const HIDE_PLANE1: u8 = 1;
pub const HIDE_PLANE2: u8 = 2;
pub const HIDE_SPRITES: u8 = 4;
pub const HIDE_WINDOW: u8 = 8;

#[derive(Clone)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    /// RGBA, the red in the lowest byte.
    pub pixels: Vec<u32>,
}

/// Something written to a register or a colour, and where the picture had got to.
#[derive(Clone, Copy)]
pub struct Change {
    pub line: u16,
    pub dot: u16,
    pub address: u16,
    pub value: u8,
    pub dma: bool,
}

pub struct Video {
    /// All of it, registers and colours and everything.
    pub mem: Box<[u8; 0x4000]>,
    /// Whether it's the one with colours.
    pub colour: bool,
    /// The line being worked out, as programs can read it. The one being shown is two before.
    pub line: u16,
    pub line_start: u64,
    settled: bool,
    pub frame_number: u64,
    /// The next moment anything happens.
    pub event: u64,
    /// The last few lines, as where each dot's colour is.
    ready: [[u16; WIDTH]; 4],
    /// How much of the line being shown has been.
    shown: u16,
    accesses: u32,
    /// Sprites there won't be time for.
    lost: u32,
    pub over: bool,
    waiting: bool,
    /// Signals out, until they're taken: lines that have begun, and a frame that's ended.
    pub pulse: bool,
    pub blank: bool,

    // Not the machine's.
    pub frame: Frame,
    drawing: Vec<u32>,
    pub frame_ready: bool,
    pub hidden: u8,
    pub log_changes: bool,
    changes: Vec<Change>,
    pub last_changes: Vec<Change>,
}

/// A colour as it's kept, 0BGR, as pixels are.
pub fn rgb(c: u16) -> u32 {
    let c = c as u32;
    0xFF00_0000 | (c & 15) * 17 | (c >> 4 & 15) * 17 << 8 | (c >> 8 & 15) * 17 << 16
}
/// The grey console's shades: 0 is the lightest.
pub fn grey(shade: u16) -> u32 {
    let v = 255 - (shade as u32 & 7) * 36;
    0xFF00_0000 | v * 0x01_0101
}

/// A sprite, once the ones it hangs from have been followed.
#[derive(Clone, Copy, Default)]
pub struct Sprite {
    pub x: u8,
    pub y: u8,
    pub tile: u16,
    pub flags: u8,
    pub palette: u8,
}

impl Video {
    pub fn new(colour: bool) -> Video {
        let blank = vec![if colour { 0xFF00_0000 } else { 0xFFFF_FFFF }; WIDTH * HEIGHT];
        let mut v = Video {
            mem: vec![0; 0x4000].into_boxed_slice().try_into().unwrap(), colour, line: 0, line_start: 0, settled: false, frame_number: 0, event: SETTLED, ready: [[OUTSIDE as u16; WIDTH]; 4], shown: 0, accesses: 0, lost: 0, over: false, waiting: false,
            pulse: false, blank: false, frame: Frame { width: WIDTH, height: HEIGHT, pixels: blank.clone() }, drawing: blank, frame_ready: false, hidden: 0, log_changes: false, changes: vec![], last_changes: vec![],
        };
        v.reset_registers();
        v
    }
    fn reset_registers(&mut self) {
        self.mem[..0x40].fill(0);
        (self.mem[4], self.mem[5], self.mem[REFRESH]) = (0xFF, 0xFF, 0xC6);
        self.mem[MODE] = 0;
        self.mem[LOCK] = 0x55;
    }

    pub fn word(&self, i: usize) -> u16 {
        self.mem[i] as u16 | (self.mem[i + 1] as u16) << 8
    }
    pub fn vblank(&self) -> bool {
        self.line >= HEIGHT as u16
    }
    /// Whether it's showing a grey game's shades.
    pub fn greys(&self) -> bool {
        !self.colour || self.mem[MODE] & 0x80 != 0
    }
    pub fn dot(&self, now: u64) -> u16 {
        (now.saturating_sub(self.line_start + FIRST) / DOT).min(WIDTH as u64) as u16
    }
    /// The line that the window's bottom edge is after, when the frame's interrupt comes.
    fn end(&self) -> u16 {
        (self.mem[3] as u16 + self.mem[5] as u16).clamp(1, HEIGHT as u16)
    }

    // MARK: Time

    /// Brings it up to now. True if there's something to be told: see `pulse` and `blank`.
    pub fn run(&mut self, now: u64) -> bool {
        while now >= self.event {
            if !self.settled {
                self.settled = true;
                self.settle();
                self.event = self.line_start + LINE;
                continue;
            }
            self.show(WIDTH as u16);
            if self.line == HEIGHT as u16 + 1 {
                std::mem::swap(&mut self.frame.pixels, &mut self.drawing);
                self.last_changes = std::mem::take(&mut self.changes);
                self.frame_ready = true;
            }
            self.line_start += LINE;
            self.line += 1;
            if self.line == LINES {
                self.line = 0;
                self.over = false;
                self.waiting = false;
                self.frame_number += 1;
            }
            self.shown = 0;
            self.settled = false;
            self.lost = self.accesses.saturating_sub(ACCESSES);
            self.accesses = 0;
            self.pulse = self.line < HEIGHT as u16;
            if self.line >= self.end() && !self.waiting {
                self.waiting = true;
                self.blank = true;
            }
            self.event = self.line_start + SETTLED;
            if self.pulse || self.blank {
                return true;
            }
        }
        false
    }

    /// The line after the one that's been shown has its window put round it, and the one after that's worked out.
    fn settle(&mut self) {
        if (1..=HEIGHT as u16).contains(&self.line) {
            let y = self.line as usize - 1;
            let (x0, y0, w, h) = (self.mem[2] as usize, self.mem[3] as usize, self.mem[4] as usize, self.mem[5] as usize);
            let outside = (OUTSIDE + (self.mem[0x12] as usize & 7) * 2) as u16;
            if self.hidden & HIDE_WINDOW == 0 {
                let inside = y >= y0 && y < y0 + h;
                for (x, p) in self.ready[y & 3].iter_mut().enumerate() {
                    if !inside || x < x0 || x >= x0 + w {
                        *p = outside;
                    }
                }
            }
        }
        if self.line < HEIGHT as u16 {
            self.ready[self.line as usize & 3] = self.compose(self.line as u8);
        }
    }

    /// Shows the line that's leaving, as far as a dot, with the colours as they are.
    fn show(&mut self, to: u16) {
        if to <= self.shown || !(2..HEIGHT as u16 + 2).contains(&self.line) {
            return;
        }
        let y = self.line as usize - 2;
        for x in self.shown as usize..to as usize {
            self.drawing[y * WIDTH + x] = self.pixel(self.ready[y & 3][x]);
        }
        self.shown = to;
    }
    pub fn pixel(&self, at: u16) -> u32 {
        let c = if !self.colour {
            grey(at >> 1)
        } else if at == 0 {
            0xFF00_0000
        } else {
            rgb(self.word(at as usize) & 0xFFF)
        };
        if self.mem[0x12] & 0x80 != 0 { c ^ 0xFF_FFFF } else { c }
    }

    // MARK: The picture

    /// Where a colour is: `layer` is 0 for sprites, or a plane.
    pub fn colour_of(&self, layer: usize, palette: usize, second: bool, c: usize) -> u16 {
        if self.greys() {
            let shade = self.mem[SHADES + layer * 8 + second as usize * 4 + c] as usize & 7;
            return (GREY_COLOURS + layer * 0x20 + second as usize * 0x10 + shade * 2) as u16;
        }
        (COLOURS + layer * 0x80 + palette * 8 + c * 2) as u16
    }
    /// What's behind everything. (Not switched on, it's black, or on the grey console white.)
    pub fn background(&self) -> u16 {
        let b = self.mem[BACKGROUND];
        if b & 0xC0 == 0x80 { (BEHIND + (b as usize & 7) * 2) as u16 } else { 0 }
    }
    #[inline]
    pub fn tile_dot(&self, tile: usize, x: usize, y: usize) -> usize {
        let row = self.word(TILES + (tile & 0x1FF) * 16 + (y & 7) * 2);
        (row >> (14 - (x & 7) * 2) & 3) as usize
    }
    /// Every sprite, where it ends up.
    pub fn sprites(&self) -> [Sprite; 64] {
        let mut out = [Sprite::default(); 64];
        let (mut px, mut py) = (0u8, 0u8);
        for (n, s) in out.iter_mut().enumerate() {
            let m = &self.mem[SPRITES + n * 4..][..4];
            px = if m[1] & 4 != 0 { px.wrapping_add(m[2]) } else { m[2] };
            py = if m[1] & 2 != 0 { py.wrapping_add(m[3]) } else { m[3] };
            *s = Sprite { x: px.wrapping_add(self.mem[0x20]), y: py.wrapping_add(self.mem[0x21]), tile: m[0] as u16 | (m[1] as u16 & 1) << 8, flags: m[1], palette: self.mem[SPRITE_COLOURS + n] & 15 };
        }
        out
    }

    fn plane(&self, n: usize, line: u8) -> [u16; WIDTH] {
        let mut out = [0; WIDTH];
        if self.hidden >> n & 1 != 0 {
            return out;
        }
        let (sx, sy) = (self.mem[SCROLL + n * 2], self.mem[SCROLL + n * 2 + 1]);
        let y = line.wrapping_add(sy) as usize;
        for (x, o) in out.iter_mut().enumerate() {
            let x = (x as u8).wrapping_add(sx) as usize;
            let e = self.word(MAPS + n * 0x800 + (y >> 3) * 64 + (x >> 3) * 2) as usize;
            let c = self.tile_dot(e & 0x1FF, if e & 0x8000 != 0 { 7 - (x & 7) } else { x & 7 }, if e & 0x4000 != 0 { 7 - (y & 7) } else { y & 7 });
            if c != 0 {
                *o = self.colour_of(n + 1, e >> 9 & 15, e & 0x2000 != 0, c);
            }
        }
        out
    }

    fn compose(&self, line: u8) -> [u16; WIDTH] {
        let planes = [self.plane(0, line), self.plane(1, line)];
        let mut above = [(0u16, 0u8); WIDTH];
        if self.hidden & HIDE_SPRITES == 0 {
            // The first in the list is in front, whichever planes they're between.
            for s in self.sprites()[..64 - self.lost.min(64) as usize].iter().filter(|s| s.flags & 0x18 != 0) {
                let y = line.wrapping_sub(s.y) as usize;
                if y > 7 {
                    continue;
                }
                let y = if s.flags & 0x40 != 0 { 7 - y } else { y };
                for i in 0..8u8 {
                    let x = s.x.wrapping_add(i) as usize;
                    if x < WIDTH && above[x].0 == 0 {
                        let c = self.tile_dot(s.tile as usize, if s.flags & 0x80 != 0 { 7 - i as usize } else { i as usize }, y);
                        if c != 0 {
                            above[x] = (self.colour_of(0, s.palette as usize, s.flags & 0x20 != 0, c), s.flags >> 3 & 3);
                        }
                    }
                }
            }
        }
        let front = (self.mem[PRIORITY] >> 7) as usize;
        let behind = self.background();
        std::array::from_fn(|x| {
            let (s, p) = above[x];
            let (a, b) = (planes[front][x], planes[1 - front][x]);
            let order = match p { 3 => [s, a, b], 2 => [a, s, b], _ => [a, b, s] };
            order.into_iter().find(|c| *c != 0).unwrap_or(behind)
        })
    }

    /// Draws the picture as it is this moment.
    pub fn compose_now(&mut self, now: u64) {
        self.show(self.dot(now));
        let mut px = self.drawing.clone();
        // What's not been shown yet is worked out as it would be now, so that it's a whole picture.
        let from = if (2..HEIGHT as u16 + 2).contains(&self.line) { (self.line as usize - 2) * WIDTH + self.shown as usize } else if self.line < 2 { 0 } else { px.len() };
        let (x0, y0, w, h) = (self.mem[2] as usize, self.mem[3] as usize, self.mem[4] as usize, self.mem[5] as usize);
        let outside = (OUTSIDE + (self.mem[0x12] as usize & 7) * 2) as u16;
        for y in from / WIDTH..HEIGHT {
            let line = self.compose(y as u8);
            for x in 0..WIDTH {
                let i = y * WIDTH + x;
                if i >= from {
                    let inside = self.hidden & HIDE_WINDOW != 0 || y >= y0 && y < y0 + h && x >= x0 && x < x0 + w;
                    px[i] = self.pixel(if inside { line[x] } else { outside });
                }
            }
        }
        if from < px.len() {
            self.frame.pixels = px;
        }
    }

    // MARK: Memory

    /// Uses of its memory in the picture hold the processor up, and leave less time for sprites.
    #[inline]
    pub fn touch(&mut self, i: usize, words: u32) -> u32 {
        if self.vblank() || i < COLOURS {
            return 0;
        }
        if i >= SPRITES {
            self.accesses += words;
            self.over |= self.accesses >= ACCESSES;
        }
        3 * words
    }
    pub fn peek(&self, i: usize, now: u64) -> u8 {
        match i {
            // (It counts down in fours to the end of the line.)
            0x08 => ((LINE - 1).saturating_sub(now.saturating_sub(self.line_start)) >> 2) as u8,
            0x09 => self.line as u8,
            0x10 => (self.over as u8) << 7 | (self.vblank() as u8) << 6,
            _ => self.mem[i],
        }
    }
    pub fn write(&mut self, i: usize, v: u8, now: u64, dma: bool) {
        if i < SPRITES {
            if i < 0x118 + 1 || i >= COLOURS {
                if self.log_changes && self.changes.len() < 20_000 {
                    self.changes.push(Change { line: self.line, dot: self.dot(now), address: 0x8000 + i as u16, value: v, dma });
                }
            }
            match i {
                0x08 | 0x09 | 0x10 => return,
                0x12 | 0x200..=0x3FF => {
                    self.show(self.dot(now));
                    // (Colours have four bits each: there's nothing for the top four.)
                    self.mem[i] = if i & 1 != 0 && i >= COLOURS { v & 15 } else { v };
                    return;
                }
                0x7E0 if v == 0x52 => return self.reset_registers(),
                MODE if !self.colour || self.mem[LOCK] != 0xAA => return,
                _ => {}
            }
        }
        self.mem[i] = v;
    }
    /// Changes a byte for the debugger, whatever it is.
    pub fn poke(&mut self, i: usize, v: u8) {
        self.mem[i] = v;
    }
}

impl Sync for Video {
    fn sync(&mut self, s: &mut State) {
        s.bytes(&mut self.mem[..]);
        self.line.sync(s);
        self.line_start.sync(s);
        self.settled.sync(s);
        self.frame_number.sync(s);
        self.event.sync(s);
        self.ready.sync(s);
        self.shown.sync(s);
        self.accesses.sync(s);
        self.lost.sync(s);
        self.over.sync(s);
        self.waiting.sync(s);
        self.pulse.sync(s);
        self.blank.sync(s);
        self.frame.pixels.iter_mut().for_each(|p| p.sync(s));
        self.drawing.iter_mut().for_each(|p| p.sync(s));
        if s.loading() && (self.line >= LINES || self.shown as usize > WIDTH || self.ready.iter().flatten().any(|c| *c >= 0x400)) {
            s.fail();
            (self.line, self.shown, self.ready) = (0, 0, [[0; WIDTH]; 4]);
        }
    }
}
