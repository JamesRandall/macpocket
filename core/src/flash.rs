//! The cartridge's flash memory. The game's in it, and it's also where the
//! game saves: so a program can wipe a part of it and write there again, by
//! asking in the way that chips like these are asked.

use crate::cart::Cart;
use crate::state::{State, Sync};

/// What's kept for a part that isn't as it came.
pub const PAGE: usize = 0x2000;
/// How long it's busy, in clocks: measured on a console, by the people who wrote the NgpCraft wiki.
const WRITE: u64 = 203;
const WIPE_8K: u64 = 353_000;
const WIPE_64K: u64 = 2_710_000;
const MAKER: u8 = 0x98;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Doing {
    #[default]
    Nothing,
    Writing,
    Wiping,
}

#[derive(Clone, Default)]
pub struct Chip {
    pub size: u32,
    /// How far into being asked for something it is: the bytes that have come.
    stage: u8,
    /// It's saying what it is, instead of what's in it.
    pub naming: bool,
    pub doing: Doing,
    /// What it's writing, or where it's wiping.
    at: u32,
    value: u8,
    /// When it's done. Never, if it was asked to turn a 0 back into a 1.
    pub until: u64,
    toggle: bool,
}

impl Sync for Chip {
    fn sync(&mut self, s: &mut State) {
        self.stage.sync(s);
        self.naming.sync(s);
        let mut d = self.doing as u8;
        d.sync(s);
        self.doing = match d { 1 => Doing::Writing, 2 => Doing::Wiping, _ => Doing::Nothing };
        self.at.sync(s);
        self.value.sync(s);
        self.until.sync(s);
        self.toggle.sync(s);
    }
}

/// A block's number, where it starts and how long it is: 64K each, but the last 64K's in four.
pub fn block(size: u32, at: u32) -> (u32, u32, u32) {
    let last = size - 0x1_0000;
    let n = at >> 16;
    if at < last {
        return (n, n << 16, 0x1_0000);
    }
    let (i, from, length) = match at - last { 0..=0x7FFF => (0, 0, 0x8000), 0x8000..=0x9FFF => (1, 0x8000, 0x2000), 0xA000..=0xBFFF => (2, 0xA000, 0x2000), _ => (3, 0xC000, 0x4000) };
    (n + i, last + from, length)
}

#[derive(Clone, Default)]
pub struct Page {
    pub number: u32,
    pub bytes: Vec<u8>,
}
impl Sync for Page {
    fn sync(&mut self, s: &mut State) {
        self.number.sync(s);
        s.vec(&mut self.bytes, PAGE);
        if s.loading() && self.bytes.len() != PAGE {
            s.fail();
            self.bytes.resize(PAGE, 0xFF);
        }
    }
}

#[derive(Clone, Default)]
pub struct Flash {
    pub chips: [Chip; 2],
    /// The parts that aren't as they came, in order.
    pub pages: Vec<Page>,
    /// For each page, which of those it is, and one: or 0.
    index: Vec<u16>,
    /// Counts what's been changed, so it's known when there's something to save.
    pub changes: u64,
}

impl Flash {
    pub fn new(cart: &Cart) -> Flash {
        let sizes = cart.chips();
        let chip = |size| Chip { size, ..Chip::default() };
        Flash { chips: [chip(sizes[0]), chip(sizes[1])], pages: vec![], index: vec![0; (sizes[0] + sizes[1]) as usize / PAGE], changes: 0 }
    }
    /// Where an address on the cartridge is in the game's file, if there's a chip there.
    #[inline]
    pub fn offset(&self, a: u32) -> Option<usize> {
        match a >> 21 {
            1 => (self.chips[0].size > 0).then(|| (a & self.chips[0].size - 1) as usize),
            4 if self.chips[1].size > 0 => Some((self.chips[0].size + (a & self.chips[1].size - 1)) as usize),
            _ => None,
        }
    }
    /// What's in it, whatever it's doing.
    #[inline]
    pub fn byte(&self, rom: &[u8], i: usize) -> u8 {
        match self.index.get(i / PAGE) {
            Some(0) | None => rom.get(i).copied().unwrap_or(0xFF),
            Some(&n) => self.pages[n as usize - 1].bytes[i % PAGE],
        }
    }
    pub fn set(&mut self, rom: &[u8], i: usize, v: u8) {
        let p = i / PAGE;
        if p >= self.index.len() {
            return;
        }
        if self.index[p] == 0 {
            let at = p * PAGE;
            let bytes = (at..at + PAGE).map(|i| rom.get(i).copied().unwrap_or(0xFF)).collect();
            self.pages.push(Page { number: p as u32, bytes });
            self.index[p] = self.pages.len() as u16;
        }
        self.pages[self.index[p] as usize - 1].bytes[i % PAGE] = v;
        self.changes += 1;
    }
    /// Changes a byte where it's been changed already, for the debugger: that isn't saving.
    pub fn patch(&mut self, i: usize, v: u8) {
        if let Some(&n) = self.index.get(i / PAGE).filter(|n| **n != 0) {
            self.pages[n as usize - 1].bytes[i % PAGE] = v;
        }
    }
    /// Which chip an address is on, and where on it.
    fn chip(&self, a: u32) -> Option<(usize, u32)> {
        let n = (a >> 23 & 1) as usize;
        self.offset(a).map(|_| (n, a & self.chips[n].size - 1))
    }
    pub fn busy(&self) -> bool {
        self.chips.iter().any(|c| c.doing != Doing::Nothing)
    }

    /// Anything that's finished is.
    fn settle(&mut self, rom: &[u8], now: u64) {
        for n in 0..2 {
            let c = &self.chips[n];
            if c.doing == Doing::Nothing || now < c.until {
                continue;
            }
            let base = if n == 1 { self.chips[0].size } else { 0 };
            let (doing, at, v, size) = (c.doing, c.at, c.value, c.size);
            self.chips[n].doing = Doing::Nothing;
            if doing == Doing::Writing {
                let i = (base + at) as usize;
                let v = self.byte(rom, i) & v;
                self.set(rom, i, v);
            } else {
                let (from, length) = if at == u32::MAX { (0, size) } else { let b = block(size, at); (b.1, b.2) };
                for i in from..from + length {
                    if self.byte(rom, (base + i) as usize) != 0xFF {
                        self.set(rom, (base + i) as usize, 0xFF);
                    }
                }
            }
        }
    }

    pub fn read(&mut self, rom: &[u8], a: u32, now: u64) -> u8 {
        let Some((n, at)) = self.chip(a) else { return 0xFF };
        if self.chips[n].doing != Doing::Nothing {
            self.settle(rom, now);
        }
        let c = &mut self.chips[n];
        if c.doing != Doing::Nothing {
            // Bit 7's the opposite of what's to come, and bit 6 is different every time it's looked at.
            c.toggle = !c.toggle;
            let seven = if c.doing == Doing::Writing { !c.value & 0x80 } else { 0 };
            return seven | (c.toggle as u8) << 6 | if c.doing == Doing::Wiping { 0x08 | (c.toggle as u8) << 2 } else { 0 };
        }
        if c.naming {
            return match at & 3 {
                0 => MAKER,
                1 => match c.size { 0x8_0000 => 0xAB, 0x10_0000 => 0x2C, _ => 0x2F },
                2 => 0,
                _ => 0x80,
            };
        }
        self.byte(rom, self.offset(a).unwrap_or(0))
    }

    pub fn write(&mut self, rom: &[u8], a: u32, v: u8, now: u64) {
        let Some((n, at)) = self.chip(a) else { return };
        self.settle(rom, now);
        let i = self.offset(a).unwrap_or(0);
        let was = self.byte(rom, i);
        let c = &mut self.chips[n];
        if c.doing != Doing::Nothing {
            // It hears nothing until it's done: unless it never will be.
            if v == 0xF0 && c.until == u64::MAX {
                // (What could be done has been.)
                c.doing = Doing::Nothing;
                let (at, v) = (c.at, c.value);
                let i = (at + if n == 1 { self.chips[0].size } else { 0 }) as usize;
                let v = self.byte(rom, i) & v;
                self.set(rom, i, v);
            }
            return;
        }
        let place = at & 0x7FFF;
        c.stage = match (c.stage, place, v) {
            (3, ..) => {
                (c.doing, c.at, c.value) = (Doing::Writing, at, v);
                // It can only turn 1s into 0s, and doesn't give up trying.
                c.until = if was & v == v { now + WRITE } else { u64::MAX };
                0
            }
            (6, ..) => {
                if v == 0x30 {
                    let long = block(c.size, at).2 as u64;
                    (c.doing, c.at, c.until) = (Doing::Wiping, at, now + if long > 0x2000 { WIPE_64K * long / 0x1_0000 } else { WIPE_8K });
                } else if v == 0x10 && place == 0x5555 {
                    (c.doing, c.at, c.until) = (Doing::Wiping, u32::MAX, now + WIPE_64K * (c.size as u64 >> 16));
                }
                0
            }
            (_, _, 0xF0) => {
                c.naming = false;
                0
            }
            (0, 0x5555, 0xAA) => 1,
            (1, 0x2AAA, 0x55) => 2,
            (2, 0x5555, 0xA0) => 3,
            (2, 0x5555, 0x80) => 4,
            (2, 0x5555, 0x90) => {
                c.naming = true;
                0
            }
            (4, 0x5555, 0xAA) => 5,
            (5, 0x2AAA, 0x55) => 6,
            _ => 0,
        };
    }

    /// Everything that's been saved, as a file: which parts changed, and what's in them now.
    pub fn save(&self) -> Vec<u8> {
        if self.pages.is_empty() {
            return vec![];
        }
        let mut out = SAVE.to_vec();
        let mut pages: Vec<&Page> = self.pages.iter().collect();
        pages.sort_by_key(|p| p.number);
        for p in pages {
            out.extend(p.number.to_le_bytes());
            out.extend(&p.bytes);
        }
        out
    }
    pub fn load(&mut self, d: &[u8]) -> bool {
        let Some(d) = d.strip_prefix(SAVE) else { return false };
        if d.len() % (PAGE + 4) != 0 {
            return false;
        }
        let mut f = Flash { chips: self.chips.clone(), pages: vec![], index: vec![0; self.index.len()], changes: self.changes };
        for p in d.chunks(PAGE + 4) {
            let number = u32::from_le_bytes(p[..4].try_into().unwrap());
            if number as usize >= f.index.len() || f.index[number as usize] != 0 {
                return false;
            }
            f.pages.push(Page { number, bytes: p[4..].to_vec() });
            f.index[number as usize] = f.pages.len() as u16;
        }
        *self = f;
        true
    }
    /// Switched off and on: whatever they were in the middle of is forgotten.
    pub fn quiet(&mut self) {
        self.chips.iter_mut().for_each(|c| *c = Chip { size: c.size, ..Chip::default() });
    }
    /// As it came.
    pub fn restore(&mut self) {
        self.pages.clear();
        self.index.fill(0);
        self.changes += 1;
    }
}
const SAVE: &[u8] = b"MACPOCKET FLASH\x01";

impl Sync for Flash {
    fn sync(&mut self, s: &mut State) {
        self.chips.sync(s);
        s.list(&mut self.pages, self.index.len());
        if s.loading() {
            self.index.fill(0);
            for (i, p) in self.pages.iter().enumerate() {
                match self.index.get_mut(p.number as usize) { Some(x) if *x == 0 => *x = i as u16 + 1, _ => s.fail() }
            }
            self.changes += 1;
        }
    }
}
