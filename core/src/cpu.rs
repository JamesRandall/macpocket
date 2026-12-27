//! The main processor: a TLCS-900/H, from Toshiba's book. It does one
//! instruction at a time, and works out how long each took from the book's
//! states and from how fast what it's running from can be read.

use crate::state::{State, Sync};
use crate::sync_fields;

/// What the processor's plugged into. Addresses are 24 bits.
pub trait Bus {
    /// A byte of an instruction. It takes no time by itself: see `fetch_time`.
    fn fetch(&mut self, a: u32) -> u8;
    /// Clocks for each byte of an instruction from here.
    fn fetch_time(&self, a: u32) -> i32;
    /// One, two or four bytes, the low one first.
    fn read(&mut self, a: u32, bytes: u32) -> u32;
    fn write(&mut self, a: u32, bytes: u32, v: u32);
    /// Clocks go by.
    fn pass(&mut self, clocks: u32);
    /// Clocks something it touched kept it waiting, since last asked.
    fn waited(&mut self) -> u32;
    /// The most important thing waiting to interrupt: its level, and its vector.
    fn interrupt(&self) -> Option<(u8, u8)>;
    fn acknowledge(&mut self, vector: u8);
    /// The micro DMA channel that something's asked to go.
    fn dma(&self) -> Option<usize>;
    /// What's read and written next is its doing.
    fn dma_begin(&mut self);
    /// The channel's had its turn, and whether that was the last.
    fn dma_done(&mut self, channel: usize, last: bool);
    /// Nothing to do until something happens.
    fn wait(&mut self);
}

pub const S: u8 = 0x80;
pub const Z: u8 = 0x40;
pub const H: u8 = 0x10;
pub const V: u8 = 0x04;
pub const N: u8 = 0x02;
pub const C: u8 = 0x01;
const FLAGS: u8 = S | Z | H | V | N | C;

/// Where the stack is in `r`, and the other three that aren't in banks.
pub const SP: usize = 19;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Channel {
    pub from: u32,
    pub to: u32,
    pub count: u16,
    pub mode: u8,
}
sync_fields!(Channel { from, to, count, mode });

#[derive(Clone)]
pub struct Cpu {
    /// Four banks of XWA, XBC, XDE and XHL, then XIX, XIY, XIZ and XSP.
    pub r: [u32; 20],
    pub pc: u32,
    pub f: u8,
    pub f2: u8,
    pub bank: u8,
    /// Interrupts of at least this level get in.
    pub mask: u8,
    pub dma: [Channel; 4],
    pub nesting: u16,
    pub halted: bool,
    /// Part of the way through something that repeats.
    pub mid: bool,
    /// An interrupt's just been taken: another waits until one instruction's done.
    fresh: bool,
    /// Clocks of fetching it's ahead by; or behind, after a jump.
    ahead: i32,

    // How many there have been, for debuggers.
    pub instructions: u64,
    pub interrupts: u64,
    /// SWIs, and instructions that there aren't.
    pub exceptions: u64,
    /// What the last of any of those was.
    pub vector: u8,
    /// The last instruction there wasn't, which nothing means to have.
    pub undefined: u64,

    // This instruction's.
    fetched: i32,
    data: i32,
    spent: i32,
    jumped: bool,
    wrote: bool,
    /// Where the instruction was.
    from: u32,
}
sync_fields!(Cpu { r, pc, f, f2, bank, mask, dma, nesting, halted, mid, fresh, ahead, instructions, interrupts, exceptions, vector, undefined });

impl Default for Cpu {
    fn default() -> Self {
        Cpu {
            r: [0; 20], pc: 0, f: 0, f2: 0, bank: 0, mask: 7, dma: [Channel::default(); 4], nesting: 0, halted: false, mid: false, fresh: false, ahead: 0, instructions: 0, interrupts: 0, exceptions: 0, vector: 0, undefined: 0,
            fetched: 0, data: 0, spent: 0, jumped: false, wrote: false, from: 0,
        }
    }
}

/// A register's code for one of the eight that fit in an instruction's first byte.
#[inline]
pub fn short(n: u8, bytes: u32) -> u8 {
    if bytes == 1 { 0xE0 | (n & 6) << 1 | !n & 1 } else { (if n & 4 != 0 { 0xF0 } else { 0xE0 }) | (n & 3) << 2 }
}
#[inline]
pub fn mask_of(bytes: u32) -> u32 {
    match bytes { 1 => 0xFF, 2 => 0xFFFF, _ => u32::MAX }
}
fn top(bytes: u32) -> u32 {
    1 << (bytes * 8 - 1)
}
fn signed(v: u32, bytes: u32) -> i32 {
    match bytes { 1 => v as i8 as i32, 2 => v as i16 as i32, _ => v as i32 }
}

impl Cpu {
    pub fn sr(&self) -> u16 {
        0x8800 | (self.mask as u16) << 12 | (self.bank as u16) << 8 | self.f as u16
    }
    pub fn set_sr(&mut self, v: u16) {
        self.f = v as u8 & FLAGS;
        self.bank = (v >> 8) as u8 & 3;
        self.mask = (v >> 12) as u8 & 7;
    }

    pub fn reset(&mut self, b: &mut impl Bus) {
        let kept = (self.r, self.f2);
        *self = Cpu::default();
        (self.r, self.f2) = kept;
        self.r[SP] = 0x100;
        self.pc = b.read(0xFF_FF00, 4) & 0xFF_FFFF;
    }

    // MARK: Registers

    /// Which of `r` a register's code is part of, and how far up that it is.
    #[inline]
    fn slot(&self, code: u8) -> (usize, u32) {
        let i = (code >> 2 & 3) as usize;
        let at = match code >> 4 {
            0xF => 16 + i,
            0xE => self.bank as usize * 4 + i,
            0xD => (self.bank as usize + 3 & 3) * 4 + i,
            n => (n & 3) as usize * 4 + i,
        };
        (at, (code & 3) as u32 * 8)
    }
    #[inline]
    pub fn get(&self, code: u8, bytes: u32) -> u32 {
        let (i, up) = self.slot(code);
        match bytes { 1 => self.r[i] >> up & 0xFF, 2 => self.r[i] >> (up & 16) & 0xFFFF, _ => self.r[i] }
    }
    #[inline]
    pub fn set(&mut self, code: u8, bytes: u32, v: u32) {
        let (i, up) = self.slot(code);
        let up = match bytes { 1 => up, 2 => up & 16, _ => 0 };
        let m = mask_of(bytes) << up;
        self.r[i] = self.r[i] & !m | v << up & m;
    }

    fn control(&self, code: u8) -> (usize, u8) {
        ((code >> 2 & 3) as usize, code >> 4)
    }
    pub fn get_control(&self, code: u8) -> u32 {
        let (n, k) = self.control(code);
        let d = &self.dma[n];
        match (k, code & 2) {
            (0, _) => d.from,
            (1, _) => d.to,
            (2, 0) => d.count as u32,
            (2, _) => d.mode as u32,
            _ => self.nesting as u32,
        }
    }
    pub fn set_control(&mut self, code: u8, v: u32) {
        let (n, k) = self.control(code);
        let d = &mut self.dma[n];
        match (k, code & 2) {
            (0, _) => d.from = v,
            (1, _) => d.to = v,
            (2, 0) => d.count = v as u16,
            (2, _) => d.mode = v as u8,
            _ => self.nesting = v as u16,
        }
    }

    pub fn condition(&self, cc: u8) -> bool {
        let f = |b: u8| self.f & b != 0;
        let less = f(S) != f(V);
        (match cc & 7 { 0 => false, 1 => less, 2 => f(Z) || less, 3 => f(C) || f(Z), 4 => f(V), 5 => f(S), 6 => f(Z), _ => f(C) }) != (cc & 8 != 0)
    }
    fn flags(&mut self, which: u8, v: u8) {
        self.f = self.f & !which | v & which;
    }

    // MARK: Memory

    #[inline]
    fn byte(&mut self, b: &mut impl Bus) -> u8 {
        let v = b.fetch(self.pc);
        self.fetched += b.fetch_time(self.pc);
        self.pc = self.pc + 1 & 0xFF_FFFF;
        v
    }
    fn number(&mut self, b: &mut impl Bus, bytes: u32) -> u32 {
        (0..bytes).fold(0, |v, i| v | (self.byte(b) as u32) << (i * 8))
    }
    /// The clock's moved on to when the bus is free for data.
    fn data(&mut self, b: &mut impl Bus, a: u32, bytes: u32) {
        let due = self.fetched + self.data - self.ahead;
        if due > self.spent {
            b.pass((due - self.spent) as u32);
            self.spent = due;
        }
        // (It's 16 bits wide, and something at an odd address straddles.)
        self.data += 2 * match bytes { 1 => 1, 2 => 1 + (a & 1) as i32, _ => 2 + (a & 1) as i32 };
    }
    fn read(&mut self, b: &mut impl Bus, a: u32, bytes: u32) -> u32 {
        let a = a & 0xFF_FFFF;
        self.data(b, a, bytes);
        b.read(a, bytes)
    }
    fn write(&mut self, b: &mut impl Bus, a: u32, bytes: u32, v: u32) {
        let a = a & 0xFF_FFFF;
        self.data(b, a, bytes);
        self.wrote = true;
        b.write(a, bytes, v & mask_of(bytes));
    }
    fn push(&mut self, b: &mut impl Bus, bytes: u32, v: u32) {
        self.r[SP] = self.r[SP].wrapping_sub(bytes);
        self.write(b, self.r[SP], bytes, v);
    }
    fn pop(&mut self, b: &mut impl Bus, bytes: u32) -> u32 {
        let v = self.read(b, self.r[SP], bytes);
        self.r[SP] = self.r[SP].wrapping_add(bytes);
        v
    }
    fn go(&mut self, a: u32) {
        self.pc = a & 0xFF_FFFF;
        self.jumped = true;
    }

    /// An address, from an instruction's first byte; and the states it took to work out.
    fn address(&mut self, b: &mut impl Bus, op: u8) -> Option<(u32, i32)> {
        if op & 0x40 == 0 {
            let r = self.get(short(op & 7, 4), 4);
            return Some(if op & 8 == 0 { (r, 0) } else { (r.wrapping_add(self.byte(b) as i8 as u32), 1) });
        }
        Some(match op & 7 {
            0 => (self.number(b, 1), 1),
            1 => (self.number(b, 2), 2),
            2 => (self.number(b, 3), 3),
            3 => {
                let r = self.byte(b);
                match r & 3 {
                    0 => (self.get(r, 4), 1),
                    1 => (self.get(r, 4).wrapping_add(self.number(b, 2) as i16 as u32), 3),
                    3 if r == 0x13 => {
                        let d = self.number(b, 2) as i16 as u32;
                        (self.pc.wrapping_add(d), 3)
                    }
                    3 if r & !4 == 3 => {
                        let (base, i) = (self.byte(b), self.byte(b));
                        let i = if r == 3 { signed(self.get(i, 1), 1) } else { signed(self.get(i, 2), 2) };
                        (self.get(base, 4).wrapping_add(i as u32), 3)
                    }
                    _ => return None,
                }
            }
            n @ (4 | 5) => {
                let r = self.byte(b);
                let by = match r & 3 { 0 => 1, 1 => 2, 2 => 4, _ => return None };
                let v = self.get(r, 4);
                if n == 4 {
                    self.set(r, 4, v.wrapping_sub(by));
                    (v.wrapping_sub(by), 1)
                } else {
                    self.set(r, 4, v.wrapping_add(by));
                    (v, 1)
                }
            }
            _ => return None,
        })
    }

    // MARK: Arithmetic

    fn sign(&self, v: u32, n: u32) -> u8 {
        (if v & top(n) != 0 { S } else { 0 }) | if v & mask_of(n) == 0 { Z } else { 0 }
    }
    fn parity(v: u32, n: u32) -> u8 {
        if n < 4 && (v & mask_of(n)).count_ones() & 1 == 0 { V } else { 0 }
    }
    fn add(&mut self, a: u32, x: u32, c: u32, n: u32) -> u32 {
        let sum = a as u64 + x as u64 + c as u64;
        let v = sum as u32 & mask_of(n);
        self.f = self.sign(v, n) | (a ^ x ^ v) as u8 & H | if (a ^ v) & (x ^ v) & top(n) != 0 { V } else { 0 } | (sum >> (n * 8) & 1) as u8;
        v
    }
    fn sub(&mut self, a: u32, x: u32, c: u32, n: u32) -> u32 {
        let v = a.wrapping_sub(x).wrapping_sub(c) & mask_of(n);
        self.f = self.sign(v, n) | (a ^ x ^ v) as u8 & H | if (a ^ x) & (a ^ v) & top(n) != 0 { V } else { 0 } | N | ((a as u64) < x as u64 + c as u64) as u8;
        v
    }
    fn logic(&mut self, v: u32, n: u32, h: u8) -> u32 {
        self.f = self.sign(v, n) | h | Self::parity(v, n);
        v
    }
    /// ADD, ADC, SUB, SBC, AND, XOR, OR and CP, which leaves everything as it was but the flags.
    fn alu(&mut self, op: u8, a: u32, x: u32, n: u32) -> u32 {
        let c = (self.f & C) as u32;
        match op & 7 {
            0 => self.add(a, x, 0, n),
            1 => self.add(a, x, c, n),
            2 => self.sub(a, x, 0, n),
            3 => self.sub(a, x, c, n),
            4 => self.logic(a & x, n, H),
            5 => self.logic(a ^ x, n, 0),
            6 => self.logic(a | x, n, 0),
            _ => {
                self.sub(a, x, 0, n);
                a
            }
        }
    }
    fn step_by(&mut self, v: u32, by: u32, down: bool, n: u32) -> u32 {
        let c = self.f & C;
        let v = if down { self.sub(v, by, 0, n) } else { self.add(v, by, 0, n) };
        self.flags(C, c);
        v
    }
    /// RLC, RRC, RL, RR, SLA, SRA, SLL and SRL.
    fn shift(&mut self, op: u8, v: u32, times: u32, n: u32) -> u32 {
        let bits = n * 8;
        let mut v = v;
        let mut c = (self.f & C) as u32;
        for _ in 0..times {
            let (high, low) = (v >> (bits - 1) & 1, v & 1);
            let into = match op & 7 { 0 => high, 1 => low, 2 | 3 => c, 5 => high, _ => 0 };
            if op & 1 == 0 {
                (v, c) = ((v << 1 | into) & mask_of(n), high);
            } else {
                (v, c) = (v >> 1 | into << (bits - 1), low);
            }
        }
        self.f = self.sign(v, n) | Self::parity(v, n) | c as u8;
        v
    }
    fn multiply(&mut self, code: u8, x: u32, n: u32, is_signed: bool) {
        let a = self.get(code, n);
        let v = if is_signed { signed(a, n).wrapping_mul(signed(x, n)) as u32 } else { a.wrapping_mul(x) };
        self.set(code, n * 2, v);
    }
    /// The quotient goes in the low half, and what's left over in the high.
    fn divide(&mut self, code: u8, x: u32, n: u32, is_signed: bool) {
        let a = self.get(code, n * 2);
        let (q, r, over) = if x == 0 {
            // (The book leaves it open what's in the register then.)
            (a, a >> (n * 8), true)
        } else if is_signed {
            let (a, x) = (signed(a, n * 2) as i64, signed(x, n) as i64);
            let q = a / x;
            (q as u32, (a % x) as u32, q > top(n) as i64 - 1 || q < -(top(n) as i64))
        } else {
            (a / x, a % x, a / x > mask_of(n))
        };
        self.set(code, n * 2, q & mask_of(n) | (r & mask_of(n)) << (n * 8));
        self.flags(V, if over { V } else { 0 });
    }
    fn decimal(&mut self, a: u32) -> u32 {
        let (c, h, n) = (self.f & C != 0, self.f & H != 0, self.f & N != 0);
        let low = h || !n && a & 15 > 9;
        let high = c || !n && a > 0x99;
        let by = low as u32 * 6 + high as u32 * 0x60;
        let v = if n { a.wrapping_sub(by) } else { a + by } & 0xFF;
        self.f = self.sign(v, 1) | (a ^ v) as u8 & H | Self::parity(v, 1) | self.f & N | high as u8;
        v
    }
    /// Bit tests and moves of one bit: the kinds from ANDCF on, as they're numbered for memory.
    fn bit(&mut self, kind: u8, v: u32, i: u32) -> Option<u32> {
        let is = v >> i & 1;
        let c = (self.f & C) as u32;
        let tested = |f: u8| f & !(Z | H | N) | H | if is == 0 { Z } else { 0 };
        match kind {
            0 => self.flags(C, (c & is) as u8),
            1 => self.flags(C, (c | is) as u8),
            2 => self.flags(C, (c ^ is) as u8),
            3 => self.flags(C, is as u8),
            4 => return Some(v & !(1 << i) | c << i),
            5 => {
                self.f = tested(self.f);
                return Some(v | 1 << i);
            }
            6 => return Some(v & !(1 << i)),
            7 => return Some(v | 1 << i),
            8 => return Some(v ^ 1 << i),
            _ => self.f = tested(self.f),
        }
        None
    }

    // MARK: Running

    /// One instruction, or taking an interrupt, or one transfer of the DMA; or waiting for something to happen.
    pub fn step(&mut self, b: &mut impl Bus) {
        (self.fetched, self.data, self.spent, self.jumped, self.wrote, self.from) = (0, 0, 0, false, false, self.pc);
        if !std::mem::take(&mut self.fresh) {
            if self.mask < 7 {
                if let Some(n) = b.dma() {
                    let states = self.transfer(b, n);
                    self.halted = false;
                    return self.finish(b, states);
                }
            }
            if let Some((level, vector)) = b.interrupt().filter(|i| i.0 >= self.mask) {
                b.acknowledge(vector);
                self.interrupts += 1;
                (self.halted, self.mid) = (false, false);
                self.enter(b, vector);
                self.mask = (level + 1).min(7);
                self.nesting = self.nesting.wrapping_add(1);
                self.fresh = true;
                return self.finish(b, 18);
            }
        }
        if self.halted {
            return b.wait();
        }
        let from = self.pc;
        let was = self.mid;
        let states = self.execute(b);
        if self.mid {
            // It's all there still: it goes round without being fetched again.
            self.pc = from;
        } else {
            self.instructions += 1;
        }
        if was {
            self.fetched = 0;
        }
        self.finish(b, states);
    }

    fn finish(&mut self, b: &mut impl Bus, states: i32) {
        let bus = self.fetched + self.data - self.ahead;
        let total = (states * 2 + self.held(b)).max(bus).max(self.spent);
        let waited = b.waited();
        b.pass((total - self.spent) as u32 + waited);
        let each = b.fetch_time(self.pc);
        // Four bytes are fetched ahead, when there's time. A jump throws them away.
        self.ahead = if self.jumped { if each < 2 { -2 } else { -each } } else { (total - bus).clamp(0, 4 * each) };
    }

    /// With the program in memory, what an instruction reads or writes has to wait for the fetching that it set going
    /// itself. (That's as measured. Which way round it is when it's three bytes long has only been measured for some.)
    fn held(&self, b: &impl Bus) -> i32 {
        if self.data == 0 || self.fetched == 0 || self.mid || b.fetch_time(self.from) > 1 {
            return 0;
        }
        let odd = self.fetched & 1 != 0 && self.fetched > 1;
        if odd && (self.from & 1 != 0) != self.wrote { 0 } else { 2 }
    }

    fn enter(&mut self, b: &mut impl Bus, vector: u8) {
        self.vector = vector;
        self.push(b, 4, self.pc);
        self.push(b, 2, self.sr() as u32);
        let to = self.read(b, 0xFF_FF00 | vector as u32, 4);
        self.go(to);
    }

    fn transfer(&mut self, b: &mut impl Bus, n: usize) -> i32 {
        let c = self.dma[n];
        let size = match c.mode & 3 { 0 => 1, 1 => 2, _ => 4 };
        let kind = c.mode >> 2 & 7;
        b.dma_begin();
        if kind < 5 {
            let v = self.read(b, c.from, size);
            // (It's most of the way through before it lets go of what it's read.)
            if self.spent < 12 {
                b.pass((12 - self.spent) as u32);
                self.spent = 12;
            }
            self.write(b, c.to, size, v);
        }
        let d = &mut self.dma[n];
        match kind {
            0 => d.to = c.to.wrapping_add(size),
            1 => d.to = c.to.wrapping_sub(size),
            2 => d.from = c.from.wrapping_add(size),
            3 => d.from = c.from.wrapping_sub(size),
            4 => {}
            _ => d.from = c.from.wrapping_add(1),
        }
        d.count = c.count.wrapping_sub(1);
        b.dma_done(n, d.count == 0);
        match kind { 0..=4 => if size == 4 { 12 } else { 8 }, _ => 5 }
    }

    /// An instruction there isn't: the same as SWI 2.
    fn nothing(&mut self, b: &mut impl Bus, from: u32) -> i32 {
        self.pc = from;
        self.undefined += 1;
        self.exceptions += 1;
        self.enter(b, 8);
        19
    }

    /// Does an instruction. How many states it takes is from the book's lists.
    fn execute(&mut self, b: &mut impl Bus) -> i32 {
        let from = self.pc;
        let op = self.byte(b);
        match op {
            0x00 => 2,
            0x02 => {
                self.push(b, 2, self.sr() as u32);
                3
            }
            0x03 => {
                let v = self.pop(b, 2);
                self.set_sr(v as u16);
                4
            }
            0x05 => {
                self.halted = true;
                6
            }
            0x06 => {
                self.mask = self.byte(b) & 7;
                if self.mask == 7 { 4 } else { 3 }
            }
            0x07 => {
                let sr = self.pop(b, 2);
                let pc = self.pop(b, 4);
                self.set_sr(sr as u16);
                self.go(pc);
                self.nesting = self.nesting.wrapping_sub(1);
                12
            }
            0x08 | 0x0A => {
                let n = if op == 8 { 1 } else { 2 };
                let a = self.number(b, 1);
                let v = self.number(b, n);
                self.write(b, a, n, v);
                4 + n as i32
            }
            0x09 | 0x0B => {
                let n = if op == 9 { 1 } else { 2 };
                let v = self.number(b, n);
                self.push(b, n, v);
                3 + n as i32
            }
            0x0C => {
                self.bank = self.bank + 1 & 3;
                2
            }
            0x0D => {
                self.bank = self.bank + 3 & 3;
                2
            }
            0x0E | 0x0F => {
                let d = if op == 0x0F { self.number(b, 2) as i16 as u32 } else { 0 };
                let a = self.pop(b, 4);
                self.r[SP] = self.r[SP].wrapping_add(d);
                self.go(a);
                if op == 0x0F { 11 } else { 9 }
            }
            0x10 => {
                self.flags(H | N | C, 0);
                2
            }
            0x11 => {
                self.flags(H | N | C, C);
                2
            }
            0x12 => {
                self.flags(N | C, !self.f & C);
                2
            }
            0x13 => {
                self.flags(N | C, if self.f & Z == 0 { C } else { 0 });
                2
            }
            0x14 => {
                self.push(b, 1, self.get(0xE0, 1));
                3
            }
            0x15 => {
                let v = self.pop(b, 1);
                self.set(0xE0, 1, v);
                4
            }
            0x16 => {
                std::mem::swap(&mut self.f, &mut self.f2);
                2
            }
            0x17 => {
                self.bank = self.byte(b) & 3;
                2
            }
            0x18 => {
                self.push(b, 1, self.f as u32);
                3
            }
            0x19 => {
                self.f = self.pop(b, 1) as u8 & FLAGS;
                4
            }
            0x1A | 0x1B => {
                let a = self.number(b, op as u32 - 0x18);
                self.go(a);
                op as i32 - 0x15
            }
            0x1C..=0x1E => {
                let a = match op {
                    0x1C => self.number(b, 2),
                    0x1D => self.number(b, 3),
                    _ => {
                        let d = self.number(b, 2) as i16 as u32;
                        self.pc.wrapping_add(d)
                    }
                };
                self.push(b, 4, self.pc);
                self.go(a);
                if op == 0x1C { 9 } else { 10 }
            }
            0x20..=0x27 | 0x30..=0x37 | 0x40..=0x47 => {
                let n = 1 << ((op >> 4) - 2);
                let v = self.number(b, n);
                self.set(short(op, n), n, v);
                match n { 1 => 2, 2 => 3, _ => 5 }
            }
            0x28..=0x2F | 0x38..=0x3F => {
                let n = if op < 0x30 { 2 } else { 4 };
                self.push(b, n, self.get(short(op, n), n));
                if n == 2 { 3 } else { 5 }
            }
            0x48..=0x4F | 0x58..=0x5F => {
                let n = if op < 0x50 { 2 } else { 4 };
                let v = self.pop(b, n);
                self.set(short(op, n), n, v);
                if n == 2 { 4 } else { 6 }
            }
            0x60..=0x7F => {
                let d = if op < 0x70 { self.byte(b) as i8 as u32 } else { self.number(b, 2) as i16 as u32 };
                if !self.condition(op & 15) {
                    return 2;
                }
                self.go(self.pc.wrapping_add(d));
                5
            }
            0xF8.. => {
                self.exceptions += 1;
                self.enter(b, (op & 7) * 4);
                19
            }
            0xF7 => {
                // LDX (n),n: with a byte of nothing between each.
                let l: [u8; 5] = std::array::from_fn(|_| self.byte(b));
                self.write(b, l[1] as u32, 1, l[3] as u32);
                8
            }
            0xC7 | 0xD7 | 0xE7 => {
                let r = self.byte(b);
                1 + self.register(b, from, r, 1 << (op >> 4 & 3))
            }
            0xC8..=0xEF if op & 8 != 0 => {
                let n = 1 << (op >> 4 & 3);
                self.register(b, from, short(op, n), n)
            }
            0x80..=0xF5 => match self.address(b, op) {
                None => self.nothing(b, from),
                Some((a, states)) => states + if op & 0x30 == 0x30 { self.destination(b, from, op, a) } else { self.source(b, from, op, a, 1 << (op >> 4 & 3)) },
            },
            _ => self.nothing(b, from),
        }
    }

    /// Instructions that begin with a register.
    fn register(&mut self, b: &mut impl Bus, from: u32, r: u8, n: u32) -> i32 {
        let op = self.byte(b);
        let v = self.get(r, n);
        let long = |a: i32, l: i32| if n == 4 { l } else { a };
        let other = short(op, n);
        // (Two halves' worth, for what makes twice as much.)
        let pair = |code: u8| if n == 1 { code & !1 } else { code & !3 };
        match op {
            0x03 => {
                let x = self.number(b, n);
                self.set(r, n, x);
                match n { 1 => 3, 2 => 4, _ => 6 }
            }
            0x04 => {
                self.push(b, n, v);
                long(4, 6)
            }
            0x05 => {
                let x = self.pop(b, n);
                self.set(r, n, x);
                long(5, 7)
            }
            0x06 if n < 4 => {
                self.set(r, n, !v);
                self.flags(H | N, H | N);
                2
            }
            0x07 if n < 4 => {
                let x = self.sub(0, v, 0, n);
                self.set(r, n, x);
                2
            }
            0x08..=0x0B if n < 4 => {
                let x = self.number(b, n);
                let word = n as i32 - 1;
                if op < 0x0A { self.multiply(pair(r), x, n, op & 1 != 0) } else { self.divide(pair(r), x, n, op & 1 != 0) }
                match op { 0x08 => 12 + 3 * word, 0x09 => 10 + 3 * word, 0x0A => 15 + 8 * word, _ => 18 + 8 * word }
            }
            0x0C if n == 4 => {
                let d = self.number(b, 2) as i16 as u32;
                self.push(b, 4, v);
                self.set(r, 4, self.r[SP]);
                self.r[SP] = self.r[SP].wrapping_add(d);
                8
            }
            0x0D if n == 4 => {
                self.r[SP] = v;
                let x = self.pop(b, 4);
                self.set(r, 4, x);
                7
            }
            0x0E | 0x0F if n == 2 => {
                self.flags(V, if v == 0 { V } else { 0 });
                if v != 0 {
                    self.set(0xE0, 1, if op == 0x0E { v.trailing_zeros() } else { 31 - v.leading_zeros() });
                }
                3
            }
            0x10 if n == 1 => {
                let x = self.decimal(v);
                self.set(r, 1, x);
                4
            }
            0x12 | 0x13 if n > 1 => {
                let half = n / 2;
                self.set(r, n, if op == 0x12 { v & mask_of(half) } else { signed(v, half) as u32 });
                3
            }
            0x14 if n > 1 => {
                self.set(r, n, v.wrapping_add(v & 1));
                4
            }
            0x16 if n == 2 => {
                self.set(r, 2, (v as u16).reverse_bits() as u32);
                3
            }
            0x19 if n == 2 => {
                let (de, hl) = (self.get(0xE8, 4), self.get(0xEC, 4));
                let x = self.read(b, de, 2) as i16 as i32;
                let y = self.read(b, hl, 2) as i16 as i32;
                let a = self.get(pair(r), 4) as i32;
                let (sum, over) = a.overflowing_add(x * y);
                self.set(pair(r), 4, sum as u32);
                self.set(0xEC, 4, hl.wrapping_sub(2));
                let f = self.sign(sum as u32, 4) | if over { V } else { 0 };
                self.flags(S | Z | V, f);
                19
            }
            0x1C if n < 4 => {
                let d = self.byte(b) as i8 as u32;
                self.set(r, n, v.wrapping_sub(1));
                if v.wrapping_sub(1) & mask_of(n) == 0 {
                    return 4;
                }
                self.go(self.pc.wrapping_add(d));
                6
            }
            0x20..=0x24 | 0x28..=0x2C | 0x30..=0x34 if n < 4 => {
                let i = if op & 0xF8 == 0x28 { self.get(0xE0, 1) as u8 } else { self.byte(b) } & 15;
                let kind = if op < 0x30 { op & 7 } else { [6, 7, 8, 9, 5][op as usize & 7] };
                // (There's no such bit in a byte: it's left alone.)
                if (i as u32) < n * 8 {
                    if let Some(x) = self.bit(kind, v, i as u32) {
                        self.set(r, n, x);
                    }
                }
                if op == 0x34 { 4 } else { 3 }
            }
            0x2E => {
                let c = self.byte(b);
                self.set_control(c, v);
                3
            }
            0x2F => {
                let c = self.byte(b);
                self.set(r, n, self.get_control(c));
                3
            }
            0x38..=0x3A | 0x3C..=0x3E if n == 2 => {
                // Round and round a power of two's worth.
                let by = 1 << (op & 3);
                let last = self.number(b, 2);
                let at = v & last.wrapping_add(by).wrapping_sub(1);
                let x = if op & 4 == 0 { if at == last { v.wrapping_sub(last) } else { v.wrapping_add(by) } } else if at == 0 { v.wrapping_add(last) } else { v.wrapping_sub(by) };
                self.set(r, 2, x);
                if op & 4 == 0 { 5 } else { 4 }
            }
            0x40..=0x5F if n < 4 => {
                let word = n as i32 - 1;
                let to = pair(if n == 1 { short(op & 7, 1) } else { short(op & 7, 4) });
                if op < 0x50 { self.multiply(to, v, n, op & 8 != 0) } else { self.divide(to, v, n, op & 8 != 0) }
                match op >> 3 { 8 => 11 + 3 * word, 9 => 9 + 3 * word, 10 => 15 + 8 * word, _ => 18 + 8 * word }
            }
            0x60..=0x6F => {
                let by = (op as u32 - 1 & 7) + 1;
                let down = op & 8 != 0;
                let x = if n == 1 { self.step_by(v, by, down, 1) } else if down { v.wrapping_sub(by) } else { v.wrapping_add(by) };
                self.set(r, n, x);
                2
            }
            0x70..=0x7F if n < 4 => {
                self.set(r, n, self.condition(op) as u32);
                2
            }
            0x88..=0x8F => {
                self.set(other, n, v);
                2
            }
            0x98..=0x9F => {
                self.set(r, n, self.get(other, n));
                2
            }
            0xA8..=0xAF => {
                self.set(r, n, op as u32 & 7);
                2
            }
            0xB8..=0xBF if n < 4 => {
                let x = self.get(other, n);
                self.set(other, n, v);
                self.set(r, n, x);
                3
            }
            0xC8..=0xCF => {
                let x = self.number(b, n);
                let x = self.alu(op, v, x, n);
                self.set(r, n, x);
                match n { 1 => 3, 2 => 4, _ => 6 }
            }
            0xD8..=0xDF if n < 4 => {
                self.sub(v, op as u32 & 7, 0, n);
                2
            }
            0x80..=0xF7 if op & 8 == 0 => {
                let x = self.alu(op >> 4, self.get(other, n), v, n);
                self.set(other, n, x);
                2
            }
            0xE8..=0xEF | 0xF8..=0xFF => {
                let k = if op < 0xF0 { self.byte(b) } else { self.get(0xE0, 1) as u8 } & 15;
                let times = if k == 0 { 16 } else { k as u32 };
                let x = self.shift(op, v, times, n);
                self.set(r, n, x);
                3 + times as i32 / 4
            }
            _ => self.nothing(b, from),
        }
    }

    /// Instructions that begin with something in memory, to be read.
    fn source(&mut self, b: &mut impl Bus, from: u32, first: u8, a: u32, n: u32) -> i32 {
        let op = self.byte(b);
        let long = |a: i32, l: i32| if n == 4 { l } else { a };
        let other = short(op, n);
        match op {
            0x04 if n < 4 => {
                let v = self.read(b, a, n);
                self.push(b, n, v);
                6
            }
            0x06 | 0x07 if n == 1 => {
                // A digit from A, round through memory.
                let v = self.read(b, a, 1);
                let x = self.get(0xE0, 1);
                let (x, v) = if op == 6 { (x & 0xF0 | v >> 4, v << 4 | x & 15) } else { (x & 0xF0 | v & 15, v >> 4 | x << 4) };
                self.set(0xE0, 1, x);
                self.write(b, a, 1, v);
                self.flags(S | Z | H | V | N, self.sign(x, 1) | Self::parity(x, 1));
                14
            }
            0x10..=0x13 if n < 4 && matches!(first & 0xF, 3 | 5) && first < 0xA0 => {
                let (to, by) = (if first & 7 == 3 { (0xE8, 0xEC) } else { (0xF0, 0xF4) }, if op & 2 == 0 { n } else { n.wrapping_neg() });
                let (d, s) = (self.get(to.0, 4), self.get(to.1, 4));
                let v = self.read(b, s, n);
                self.write(b, d, n, v);
                self.set(to.0, 4, d.wrapping_add(by));
                self.set(to.1, 4, s.wrapping_add(by));
                let left = self.get(0xE4, 2).wrapping_sub(1) & 0xFFFF;
                self.set(0xE4, 2, left);
                self.flags(H | V | N, if left != 0 { V } else { 0 });
                self.repeat(op, left != 0, 8, 7)
            }
            0x14..=0x17 if n < 4 && first & 0x4F < 8 => {
                let v = self.read(b, a, n);
                let c = self.f & C;
                self.sub(self.get(0xE0, n), v, 0, n);
                let code = short(first & 7, 4);
                self.set(code, 4, if op & 2 == 0 { a.wrapping_add(n) } else { a.wrapping_sub(n) });
                let left = self.get(0xE4, 2).wrapping_sub(1) & 0xFFFF;
                self.set(0xE4, 2, left);
                self.flags(V | C, c | if left != 0 { V } else { 0 });
                self.repeat(op, left != 0 && self.f & Z == 0, 6, 6)
            }
            0x19 if n < 4 => {
                let to = self.number(b, 2);
                let v = self.read(b, a, n);
                self.write(b, to, n, v);
                8
            }
            0x20..=0x27 => {
                let v = self.read(b, a, n);
                self.set(other, n, v);
                long(4, 6)
            }
            0x30..=0x37 if n < 4 => {
                let v = self.read(b, a, n);
                self.write(b, a, n, self.get(other, n));
                self.set(other, n, v);
                6
            }
            0x38..=0x3F if n < 4 => {
                let x = self.number(b, n);
                let v = self.read(b, a, n);
                let v = self.alu(op, v, x, n);
                if op == 0x3F {
                    return 4 + n as i32;
                }
                self.write(b, a, n, v);
                6 + n as i32
            }
            0x40..=0x5F if n < 4 => {
                let v = self.read(b, a, n);
                let word = n as i32 - 1;
                let to = if n == 1 { short(op & 7, 1) & !1 } else { short(op & 7, 4) };
                if op < 0x50 { self.multiply(to, v, n, op & 8 != 0) } else { self.divide(to, v, n, op & 8 != 0) }
                match op >> 3 { 8 => 13 + 3 * word, 9 => 11 + 3 * word, 10 => 16 + 8 * word, _ => 19 + 8 * word }
            }
            0x60..=0x6F if n < 4 => {
                let v = self.read(b, a, n);
                let v = self.step_by(v, (op as u32 - 1 & 7) + 1, op & 8 != 0, n);
                self.write(b, a, n, v);
                6
            }
            0x78..=0x7F if n < 4 => {
                let v = self.read(b, a, n);
                let v = self.shift(op, v, 1, n);
                self.write(b, a, n, v);
                6
            }
            0x80.. => {
                let v = self.read(b, a, n);
                let x = self.get(other, n);
                if op & 8 == 0 {
                    let x = self.alu(op >> 4, x, v, n);
                    self.set(other, n, x);
                } else {
                    let v = self.alu(op >> 4, v, x, n);
                    if op >> 4 != 0xF {
                        self.write(b, a, n, v);
                        return long(6, 10);
                    }
                }
                long(4, 6)
            }
            _ => self.nothing(b, from),
        }
    }

    /// The end of one go of a block instruction.
    fn repeat(&mut self, op: u8, more: bool, once: i32, each: i32) -> i32 {
        if op & 1 == 0 {
            return once;
        }
        self.mid = more;
        each + !more as i32
    }

    /// Instructions that begin with somewhere in memory to write to, or go to.
    fn destination(&mut self, b: &mut impl Bus, from: u32, first: u8, a: u32) -> i32 {
        let op = self.byte(b);
        let taken = |yes: bool, t: i32| if yes { t } else { 4 };
        match op {
            0x00 | 0x02 => {
                let n = 1 + (op >> 1) as u32;
                let v = self.number(b, n);
                self.write(b, a, n, v);
                4 + n as i32
            }
            0x04 | 0x06 => {
                let n = (op >> 1) as u32 - 1;
                let v = self.pop(b, n);
                self.write(b, a, n, v);
                7
            }
            0x14 | 0x16 => {
                let n = (op >> 1) as u32 - 9;
                let s = self.number(b, 2);
                let v = self.read(b, s, n);
                self.write(b, a, n, v);
                8
            }
            0x20..=0x27 | 0x30..=0x37 => {
                let n = if op < 0x30 { 2 } else { 4 };
                self.set(short(op, n), n, a);
                4
            }
            0x28..=0x2C => {
                let i = self.get(0xE0, 1) & 15;
                // (A byte's all there is.)
                if i < 8 {
                    let v = self.read(b, a, 1);
                    if let Some(x) = self.bit(op & 7, v, i) {
                        self.write(b, a, 1, x);
                    }
                }
                if op == 0x2C { 7 } else { 6 }
            }
            0x40..=0x47 | 0x50..=0x57 | 0x60..=0x67 => {
                let n = 1 << (op >> 4 & 3);
                self.write(b, a, n, self.get(short(op, n), n));
                if n == 4 { 6 } else { 4 }
            }
            0x80..=0xCF => {
                let v = self.read(b, a, 1);
                let kind = op - 0x80 >> 3;
                match self.bit(kind, v, op as u32 & 7) {
                    Some(x) => {
                        self.write(b, a, 1, x);
                        7
                    }
                    None => 6,
                }
            }
            0xD0..=0xDF => {
                let yes = self.condition(op);
                if yes {
                    self.go(a);
                }
                taken(yes, 7)
            }
            0xE0..=0xEF => {
                let yes = self.condition(op);
                if yes {
                    self.push(b, 4, self.pc);
                    self.go(a);
                }
                taken(yes, 12)
            }
            0xF0..=0xFF if first == 0xB0 => {
                let yes = self.condition(op);
                if yes {
                    let to = self.pop(b, 4);
                    self.go(to);
                }
                taken(yes, 12)
            }
            _ => self.nothing(b, from),
        }
    }

    /// Whether an unpacked state makes sense.
    pub fn check(&self, s: &mut State) {
        if self.bank > 3 || self.mask > 7 {
            s.fail();
        }
    }
}

impl Cpu {
    pub fn sync_all(&mut self, s: &mut State) {
        self.sync(s);
        self.check(s);
        self.bank &= 3;
    }
}
