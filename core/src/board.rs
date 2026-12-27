//! Everything the processors are plugged into: memory and what's in it, and
//! the things the main processor has built in to it. Time's counted in the
//! main processor's clocks, at their fastest.

use crate::cart::Cart;
use crate::cpu;
use crate::flash::Flash;
use crate::rtc::Rtc;
use crate::sound::{Sound, LEFT, RIGHT};
use crate::state::{State, Sync};
use crate::video::{Video, LINE, LINES};
use crate::z80::{self, Z80};
use std::sync::Arc;

pub const HZ: u64 = 6_144_000;
/// Clocks in one of the Z80's.
const Z: u64 = 2;
/// Clocks in the quickest of what the timers can count.
const TICK: u64 = 128;
/// Clocks for a bit at 19,200 a second, ten of them to a byte, and for reading a voltage.
const SERIAL: u64 = 3200;
const CONVERT: u64 = 320;

pub const RAM: u32 = 0x4000;
pub const SOUND: u32 = 0x7000;
pub const VIDEO: u32 = 0x8000;
pub const CART: u32 = 0x20_0000;
pub const CART2: u32 = 0x80_0000;
pub const BIOS: u32 = 0xFF_0000;

/// A stretch of memory the debugger's interested in.
pub struct Watch {
    pub id: u32,
    pub from: u32,
    pub length: u32,
    pub read: bool,
    pub write: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Who {
    Main,
    Z80,
    Dma,
}
/// Something that touched it.
pub struct Seen {
    pub id: u32,
    pub address: u32,
    pub size: u8,
    pub was: u32,
    pub value: u32,
    pub write: bool,
    pub who: Who,
}

/// What can interrupt, by the number that micro DMA knows each by: a quarter of its vector.
pub mod source {
    pub const NMI: u8 = 0x08;
    pub const WATCHDOG: u8 = 0x09;
    pub const ALARM: u8 = 0x0A;
    pub const VBLANK: u8 = 0x0B;
    pub const Z80: u8 = 0x0C;
    pub const TIMER0: u8 = 0x10;
    pub const RECEIVED: u8 = 0x18;
    pub const SENT: u8 = 0x19;
    pub const CONVERTED: u8 = 0x1C;
    pub const DMA0: u8 = 0x1D;
}
/// Which source has each half of the registers from 70h, the low one first.
const LEVELS: [[u8; 2]; 11] = [[0x0A, 0x1C], [0x0B, 0x0C], [0x0D, 0x0E], [0x10, 0x11], [0x12, 0x13], [0x14, 0x15], [0x16, 0x17], [0x18, 0x19], [0x1A, 0x1B], [0x1D, 0x1E], [0x1F, 0x20]];

pub struct Board {
    pub cart: Arc<Cart>,
    pub bios: Arc<[u8]>,
    pub flash: Flash,
    pub ram: Box<[u8; 0x3000]>,
    /// The Z80's, which both processors can see.
    pub zram: Box<[u8; 0x1000]>,
    /// What was last written to each of the registers up to FFh.
    pub io: [u8; 256],

    pub video: Video,
    pub sound: Sound,
    pub rtc: Rtc,
    pub z80: Z80,
    pub z_now: u64,
    pub z_on: bool,
    z_interrupt: bool,
    z_nmi: bool,
    /// The byte the processors pass to and fro.
    pub mail: u8,

    pub now: u64,
    /// The next time there's anything to do for a timer, or anything else in here.
    event: u64,
    tick: u64,
    prescaler: u16,
    pub counters: [u8; 4],
    buffers: [u8; 2],
    pub flips: [bool; 2],
    /// A bit for everything that's asked to interrupt.
    pub pending: u64,
    pub levels: [u8; 0x21],
    watched: u64,
    sending: u64,
    converting: u64,
    second: u64,
    waits: u32,
    copying: bool,

    /// The joystick and buttons: up, down, left, right, A, B, Option.
    pub buttons: u8,

    // Not the machine's.
    pub watches: Vec<Watch>,
    pub seen: Vec<Seen>,
}

impl Board {
    pub fn new(cart: Arc<Cart>, bios: Arc<[u8]>, colour: bool, time: i64) -> Board {
        let mut b = Board {
            flash: Flash::new(&cart), cart, bios, ram: vec![0; 0x3000].into_boxed_slice().try_into().unwrap(), zram: vec![0; 0x1000].into_boxed_slice().try_into().unwrap(), io: [0; 256],
            video: Video::new(colour), sound: Sound::default(), rtc: Rtc::new(time), z80: Z80::default(), z_now: 0, z_on: false, z_interrupt: false, z_nmi: false, mail: 0xFE,
            now: 0, event: 0, tick: u64::MAX, prescaler: 0, counters: [0; 4], buffers: [0; 2], flips: [false; 2], pending: 0, levels: [0; 0x21], watched: 0, sending: u64::MAX, converting: u64::MAX, second: HZ, waits: 0, copying: false,
            buttons: 0, watches: vec![], seen: vec![],
        };
        // (The console's sound memory has anything in it when it's switched on. This is always the same anything.)
        let mut x = 0x2F6E_2B1u32;
        b.zram.iter_mut().for_each(|v| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            *v = x as u8;
        });
        b.reset_registers();
        b
    }
    fn reset_registers(&mut self) {
        self.io.fill(0);
        self.io[0x6E] = 0x80;
        (self.io[0xB2], self.io[0xB8], self.io[0xB9]) = (1, 0xAA, 0xAA);
        (self.tick, self.sending, self.converting, self.watched) = (u64::MAX, u64::MAX, u64::MAX, self.now);
        self.schedule();
    }
    pub fn refresh_rate(&self) -> f64 {
        HZ as f64 / LINE as f64 / LINES as f64
    }
    pub fn seconds(&self) -> i64 {
        (self.now / HZ) as i64
    }

    // MARK: Time

    fn schedule(&mut self) {
        self.event = self.video.event.min(self.tick).min(self.sending).min(self.converting).min(self.watchdog()).min(self.second);
    }
    #[inline]
    fn advance(&mut self, clocks: u64) {
        self.now += clocks;
        if self.now >= self.event {
            self.catch();
        }
    }
    /// Does everything that's due.
    #[cold]
    fn catch(&mut self) {
        loop {
            let next = self.event;
            if next > self.now {
                break;
            }
            if self.video.event <= next && self.video.run(next) {
                if std::mem::take(&mut self.video.blank) && self.video.mem[0] & 0x80 != 0 {
                    self.request(source::VBLANK);
                }
                if std::mem::take(&mut self.video.pulse) && self.video.mem[0] & 0x40 != 0 && self.io[0x24] & 3 == 0 {
                    self.count(0);
                }
            }
            if self.tick <= next {
                self.tick += TICK;
                self.prescaler = self.prescaler.wrapping_add(1);
                self.beat();
            }
            if self.sending <= next {
                self.sending = u64::MAX;
                self.request(source::SENT);
            }
            if self.converting <= next {
                self.converting = u64::MAX;
                self.io[0x6D] = self.io[0x6D] & 0x3F | 0x80;
                self.request(source::CONVERTED);
            }
            if self.watchdog() <= next {
                self.watched = next;
                self.request(source::WATCHDOG);
            }
            if self.second <= next {
                self.second += HZ;
                if self.rtc.rings((next / HZ) as i64) {
                    self.request(source::ALARM);
                }
            }
            self.schedule();
        }
    }
    /// When it'll have been too long since the program last said it was all right.
    pub fn watchdog(&self) -> u64 {
        let m = self.io[0x6E];
        if m & 0x80 == 0 { u64::MAX } else { self.watched + (1 << (16 + (m >> 5 & 3) * 2)) }
    }

    /// As if the program had just said that it's all right.
    pub fn write_watchdog(&mut self) {
        self.write_io(0x6F, 0x4E);
    }

    pub fn request(&mut self, source: u8) {
        self.pending |= 1 << source;
    }

    // MARK: Timers

    /// A tick of the slowest clock they've got a part of, sent to those that want it.
    fn beat(&mut self) {
        let every = |n: u16| self.prescaler & (n - 1) == 0;
        let low = [false, true, every(4), every(16)];
        let high = [false, true, every(16), every(256)];
        for p in 0..2 {
            let m = self.io[[0x24, 0x28][p]];
            if low[m as usize & 3] {
                self.count(p * 2);
            }
            if m >> 6 & 1 == 0 && high[m as usize >> 2 & 3] || m >> 6 == 3 && high[m as usize >> 2 & 3] {
                self.count(p * 2 + 1);
            }
        }
    }
    fn running(&self, n: usize) -> bool {
        self.io[0x20] >> n & 1 != 0
    }
    pub fn limit(&self, n: usize) -> u8 {
        self.io[[0x22, 0x23, 0x26, 0x27][n]]
    }
    /// One more for a timer. They're in pairs, that can work together.
    fn count(&mut self, n: usize) {
        if !self.running(n) {
            return;
        }
        let p = n / 2;
        let m = self.io[[0x24, 0x28][p]];
        let (one, other) = (self.limit(p * 2), self.limit(p * 2 + 1));
        let c = self.counters[n].wrapping_add(1);
        self.counters[n] = c;
        let done = source::TIMER0 + n as u8;
        match m >> 6 {
            // Sixteen bits, the other timer counting how many times this one's been round.
            1 if n & 1 == 0 => {
                if c == 0 && self.running(n + 1) {
                    self.counters[n + 1] = self.counters[n + 1].wrapping_add(1);
                }
                if c == one && self.counters[n + 1] == other {
                    (self.counters[n], self.counters[n + 1]) = (0, 0);
                    self.request(done + 1);
                    self.flip(p, true, true);
                }
            }
            // A pulse, as wide as one says and as often as the other.
            2 if n & 1 == 0 => {
                if c == one {
                    self.request(done);
                    self.flip(p, true, true);
                }
                if c == other {
                    self.counters[n] = 0;
                    self.request(done + 1);
                    self.flip(p, true, true);
                    self.reload(p);
                }
            }
            3 if n & 1 == 0 => {
                if c == one {
                    self.request(done);
                    self.flip(p, true, true);
                }
                if c == (1u16 << (5 + (m >> 4 & 3)) as u32).wrapping_sub(1) as u8 {
                    self.counters[n] = 0;
                    self.flip(p, true, true);
                    self.reload(p);
                }
            }
            1 | 2 => {}
            _ => {
                if c == self.limit(n) {
                    self.counters[n] = 0;
                    self.request(done);
                    self.flip(p, n & 1 != 0, false);
                    if n & 1 == 0 && m >> 2 & 3 == 0 {
                        self.count(n + 1);
                    }
                }
            }
        }
    }
    /// Turns a pair's output over, if this is the timer that does.
    fn flip(&mut self, p: usize, second: bool, either: bool) {
        let c = self.io[0x25] >> (p * 4);
        if c & 2 != 0 && (either || (c & 1 != 0) == second) {
            self.set_flip(p, !self.flips[p]);
        }
    }
    fn set_flip(&mut self, p: usize, on: bool) {
        // The second pair's is wired to the Z80, which it interrupts.
        if p == 1 && on && !self.flips[1] {
            self.catch_up();
            self.z_interrupt = true;
        }
        self.flips[p] = on;
    }
    fn reload(&mut self, p: usize) {
        if self.io[0x29] >> p & 1 != 0 {
            self.io[[0x22, 0x26][p]] = self.buffers[p];
        }
    }

    // MARK: Registers

    fn read_io(&mut self, a: u8) -> u8 {
        if a == 0xBC {
            self.catch_up();
        }
        self.peek_io(a)
    }
    fn peek_io(&self, a: u8) -> u8 {
        match a {
            0x50 => 0xFF,
            0x53 => self.io[0x53] | 0x40,
            // How charged the batteries are: always very.
            0x60 | 0x62 | 0x64 | 0x66 => 0xFF,
            0x61 | 0x63 | 0x65 | 0x67 => 0xFF,
            0x70..=0x7A => {
                let bit = |s: u8| (self.pending >> s & 1) as u8;
                let [low, high] = LEVELS[a as usize - 0x70];
                bit(low) << 3 | bit(high) << 7
            }
            0x25 => self.io[0x25] | 0xCC,
            0x90..=0x9A => self.rtc.read(a - 0x90, self.seconds()),
            0xB0 => self.buttons,
            // The power button isn't pressed, the clock's battery's good, and nobody's on the other end of the cable.
            0xB1 => 0x07,
            0xB3 => 0x04,
            0xB6 => 0x05,
            0xBC => self.mail,
            _ => self.io[a as usize],
        }
    }

    fn write_io(&mut self, a: u8, v: u8) {
        let was = std::mem::replace(&mut self.io[a as usize], v);
        match a {
            0x20 => {
                (0..4).filter(|n| v >> n & 1 == 0).for_each(|n| self.counters[n] = 0);
                if v & 0x80 == 0 {
                    (self.tick, self.prescaler) = (u64::MAX, 0);
                } else if was & 0x80 == 0 {
                    self.tick = self.now + TICK;
                }
                self.schedule();
            }
            0x22 | 0x26 => {
                let p = (a == 0x26) as usize;
                self.buffers[p] = v;
                if self.io[0x29] >> p & 1 != 0 {
                    self.io[a as usize] = was;
                }
            }
            0x25 => {
                for p in 0..2 {
                    match v >> (p * 4 + 2) & 3 { 0 => self.set_flip(p, !self.flips[p]), 1 => self.set_flip(p, true), 2 => self.set_flip(p, false), _ => {} }
                }
            }
            0x50 => {
                // (Nobody's there to say they're ready, if it's to wait until they are.)
                if self.io[0x52] & 0x40 == 0 {
                    self.sending = self.now + SERIAL;
                    self.schedule();
                }
                self.io[0x51] |= 0x80;
            }
            0x6D if v & 4 != 0 => {
                self.io[0x6D] = v & 0x3B | 0x40;
                self.converting = self.now + CONVERT;
                self.schedule();
            }
            0x6E => {
                // (Switching it off takes the word as well.)
                if was & 0x80 != 0 && v & 0x80 == 0 {
                    self.io[0x6E] = v | 0x80;
                }
                self.schedule();
            }
            0x6F => {
                match v {
                    0x4E => self.watched = self.now,
                    0xB1 => self.io[0x6E] &= 0x7F,
                    _ => {}
                }
                self.schedule();
            }
            0x70..=0x7A => {
                for (i, s) in LEVELS[a as usize - 0x70].into_iter().enumerate() {
                    let v = v >> (i * 4);
                    self.levels[s as usize] = v & 7;
                    if v & 8 == 0 {
                        self.pending &= !(1 << s);
                    }
                }
            }
            0x90..=0x9A => self.rtc.write(a - 0x90, v, self.seconds()),
            // The sound chip's within reach when the Z80's off.
            0xA0 | 0xA1 if !self.z_on => self.sound.write(self.now, if a == 0xA1 { LEFT } else { RIGHT }, v),
            0xA2 | 0xA3 => self.sound.write_dac(self.now, if a == 0xA2 { LEFT } else { RIGHT }, v),
            0xB8 => {
                self.catch_up();
                if matches!(v, 0x55 | 0xAA) {
                    self.sound.switch(self.now, v == 0x55);
                }
            }
            0xB9 => {
                self.catch_up();
                if v == 0x55 && !self.z_on {
                    self.z80.reset();
                    (self.z_on, self.z_interrupt, self.z_nmi, self.z_now) = (true, false, false, self.now);
                } else if v == 0xAA {
                    self.z_on = false;
                }
            }
            0xBA => {
                self.catch_up();
                self.z_nmi = true;
            }
            0xBC => {
                self.catch_up();
                self.mail = v;
            }
            _ => {}
        }
    }

    /// Brings the Z80 up to now.
    pub fn catch_up(&mut self) {
        if !self.z_on {
            self.z_now = self.z_now.max(self.now);
            return;
        }
        if self.z_now >= self.now {
            return;
        }
        let mut z = std::mem::take(&mut self.z80);
        while self.z_now < self.now {
            z.step(&mut Lines(self));
        }
        self.z80 = z;
    }

    // MARK: Memory

    /// The cartridge's as a file, for the chips to be read over.
    #[inline]
    fn cart8(&mut self, a: u32) -> u8 {
        if self.flash.busy() || self.flash.chips[0].naming || self.flash.chips[1].naming {
            return self.flash.read(&self.cart.rom, a, self.now);
        }
        self.flash.offset(a).map_or(0xFF, |i| self.flash.byte(&self.cart.rom, i))
    }
    #[inline]
    fn read8(&mut self, a: u32) -> u8 {
        match a >> 12 {
            0 if a < 0x100 => self.read_io(a as u8),
            4..=6 => self.ram[(a - RAM) as usize],
            7 => {
                self.catch_up();
                self.zram[(a - SOUND) as usize]
            }
            8..=0xB => self.video.peek((a - VIDEO) as usize, self.now),
            0x200..=0x3FF | 0x800..=0x9FF => self.cart8(a),
            0xFF0.. => self.bios[(a - BIOS) as usize],
            _ => 0,
        }
    }
    #[inline]
    fn write8(&mut self, a: u32, v: u8) {
        match a >> 12 {
            0 if a < 0x100 => self.write_io(a as u8, v),
            4..=6 => self.ram[(a - RAM) as usize] = v,
            7 => {
                self.catch_up();
                self.zram[(a - SOUND) as usize] = v;
            }
            8..=0xB => self.video.write((a - VIDEO) as usize, v, self.now, self.copying),
            0x200..=0x3FF | 0x800..=0x9FF => self.flash.write(&self.cart.rom, a, v, self.now),
            _ => {}
        }
    }

    fn z_read(&mut self, a: u16) -> u8 {
        match a >> 12 { 0 => self.zram[a as usize], 8 => self.mail, _ => 0xFF }
    }
    fn z_write(&mut self, a: u16, v: u8, now: u64) {
        match a >> 12 {
            0 => self.zram[a as usize] = v,
            4 => self.sound.write(now, if a & 1 != 0 { LEFT } else { RIGHT }, v),
            8 => self.mail = v,
            0xC => self.request(source::Z80),
            _ => {}
        }
    }

    // MARK: For debuggers

    /// The one address that everything repeated is known by. (Nothing worth the name is, here, but for a small cartridge.)
    pub fn canonical(&self, a: u32) -> u32 {
        let a = a & 0xFF_FFFF;
        match (a >> 21, self.flash.offset(a)) { (1, Some(i)) => CART + i as u32, _ => a }
    }
    pub fn is_memory(&self, a: u32) -> bool {
        let a = a & 0xFF_FFFF;
        (RAM..0xC000).contains(&a) || a >= BIOS || self.is_rom(a)
    }
    pub fn is_rom(&self, a: u32) -> bool {
        self.flash.offset(a & 0xFF_FFFF).is_some()
    }

    /// What's at an address, without anything noticing.
    pub fn peek8(&self, a: u32) -> u8 {
        let a = a & 0xFF_FFFF;
        match a >> 12 {
            0 if a < 0x100 => self.peek_io(a as u8),
            4..=6 => self.ram[(a - RAM) as usize],
            7 => self.zram[(a - SOUND) as usize],
            8..=0xB => self.video.peek((a - VIDEO) as usize, self.now),
            0xFF0.. => self.bios[(a - BIOS) as usize],
            _ => self.flash.offset(a).map_or(if a < CART { 0 } else { 0xFF }, |i| self.flash.byte(&self.cart.rom, i)),
        }
    }
    pub fn peek16(&self, a: u32) -> u16 {
        self.peek8(a) as u16 | (self.peek8(a.wrapping_add(1)) as u16) << 8
    }
    pub fn peek32(&self, a: u32) -> u32 {
        self.peek16(a) as u32 | (self.peek16(a.wrapping_add(2)) as u32) << 16
    }
    /// Puts a byte in memory, the cartridge's included.
    pub fn poke8(&mut self, a: u32, v: u8) -> bool {
        let a = a & 0xFF_FFFF;
        match a >> 12 {
            0 if a < 0x100 => self.write_io(a as u8, v),
            4..=6 => self.ram[(a - RAM) as usize] = v,
            7 => self.zram[(a - SOUND) as usize] = v,
            8..=0xB => {
                self.video.write((a - VIDEO) as usize, v, self.now, false);
            }
            0xFF0.. => Arc::make_mut(&mut self.bios)[(a - BIOS) as usize] = v,
            _ => return self.patch(a, v),
        }
        true
    }
    /// Changes the ROM, for as long as the cartridge is in. It isn't something to be saved.
    pub fn patch(&mut self, a: u32, v: u8) -> bool {
        let Some(i) = self.flash.offset(a) else { return false };
        if self.flash.byte(&self.cart.rom, i) != v {
            let c = Arc::make_mut(&mut self.cart);
            if i >= c.rom.len() {
                c.rom.resize(i + 1, 0xFF);
            }
            c.rom[i] = v;
            // (Where the game's saved over it, that's what's there.)
            self.flash.patch(i, v);
        }
        true
    }

    /// Tells the debugger about an access to something it's watching. Writes come here before they happen.
    #[cold]
    fn watch(&mut self, a: u32, size: u32, v: u32, write: bool, who: Who) {
        let a = self.canonical(a);
        for n in 0..self.watches.len() {
            let w = &self.watches[n];
            if (if write { w.write } else { w.read }) && a < w.from + w.length && w.from < a + size {
                let was = (0..size).fold(0, |v, i| v | (self.peek8(a + i) as u32) << (i * 8));
                self.seen.push(Seen { id: w.id, address: a, size: size as u8, was, value: v, write, who });
            }
        }
    }
    fn who(&self) -> Who {
        if self.copying { Who::Dma } else { Who::Main }
    }
}

impl cpu::Bus for Board {
    #[inline]
    fn fetch(&mut self, a: u32) -> u8 {
        match a >> 12 { 0x200..=0x3FF | 0x800..=0x9FF => self.cart8(a), 4..=6 => self.ram[(a - RAM) as usize], _ => self.peek8(a) }
    }
    /// The cartridge has eight wires for data, and is waited for; memory inside has sixteen, and isn't.
    #[inline]
    fn fetch_time(&self, a: u32) -> i32 {
        if (CART..BIOS).contains(&a) { 4 } else { 1 }
    }
    #[inline]
    fn read(&mut self, a: u32, bytes: u32) -> u32 {
        if (VIDEO..0xC000).contains(&a) {
            self.waits += self.video.touch((a - VIDEO) as usize, (bytes + 1) / 2);
        }
        let v = (0..bytes).fold(0, |v, i| v | (self.read8(a + i & 0xFF_FFFF) as u32) << (i * 8));
        if !self.watches.is_empty() {
            self.watch(a, bytes, v, false, self.who());
        }
        v
    }
    #[inline]
    fn write(&mut self, a: u32, bytes: u32, v: u32) {
        if (VIDEO..0xC000).contains(&a) {
            self.waits += self.video.touch((a - VIDEO) as usize, (bytes + 1) / 2);
        }
        if !self.watches.is_empty() {
            self.watch(a, bytes, v, true, self.who());
        }
        (0..bytes).for_each(|i| self.write8(a + i & 0xFF_FFFF, (v >> (i * 8)) as u8));
    }
    #[inline]
    fn pass(&mut self, clocks: u32) {
        // It can be told to go slower, by halves; and nothing else does.
        self.advance((clocks as u64) << (self.io[0x80] & 7).min(4));
    }
    fn waited(&mut self) -> u32 {
        std::mem::take(&mut self.waits)
    }
    #[inline]
    fn interrupt(&self) -> Option<(u8, u8)> {
        if self.pending == 0 {
            return None;
        }
        let dma = [self.io[0x7C], self.io[0x7D], self.io[0x7E], self.io[0x7F]];
        let mut best: Option<(u8, u8)> = None;
        let mut left = self.pending;
        while left != 0 {
            let s = left.trailing_zeros() as u8;
            left &= left - 1;
            let level = if s <= source::WATCHDOG { 7 } else if dma.contains(&s) { 0 } else { self.levels[s as usize] % 7 };
            if level > best.map_or(0, |b| b.0) {
                best = Some((level, s * 4));
            }
        }
        best
    }
    fn acknowledge(&mut self, vector: u8) {
        self.pending &= !(1 << (vector / 4));
    }
    #[inline]
    fn dma(&self) -> Option<usize> {
        if self.pending == 0 {
            return None;
        }
        (0..4).find(|n| {
            let s = self.io[0x7C + n] & 0x1F;
            s != 0 && self.pending >> s & 1 != 0
        })
    }
    fn dma_begin(&mut self) {
        self.copying = true;
    }
    fn dma_done(&mut self, n: usize, last: bool) {
        self.copying = false;
        self.pending &= !(1 << (self.io[0x7C + n] & 0x1F));
        if last {
            self.io[0x7C + n] = 0;
            self.request(source::DMA0 + n as u8);
        }
    }
    fn wait(&mut self) {
        self.now = self.now.max(self.event);
        self.catch();
    }
}

/// The Z80's end.
struct Lines<'a>(&'a mut Board);

impl Lines<'_> {
    #[inline(always)]
    fn seen(&mut self, a: u16, v: u8, write: bool) {
        if !self.0.watches.is_empty() && a < 0x1000 {
            self.0.watch(SOUND + a as u32, 1, v as u32, write, Who::Z80);
        }
    }
}
impl z80::Bus for Lines<'_> {
    #[inline]
    fn fetch(&mut self, a: u16) -> u8 {
        self.0.z_now += 4 * Z;
        self.0.z_read(a)
    }
    #[inline]
    fn read(&mut self, a: u16) -> u8 {
        self.0.z_now += 3 * Z;
        let v = self.0.z_read(a);
        self.seen(a, v, false);
        v
    }
    #[inline]
    fn write(&mut self, a: u16, v: u8) {
        self.0.z_now += 3 * Z;
        self.seen(a, v, true);
        self.0.z_write(a, v, self.0.z_now);
    }
    fn input(&mut self, _: u16) -> u8 {
        self.0.z_now += 4 * Z;
        0xFF
    }
    fn output(&mut self, _: u16, _: u8) {
        self.0.z_now += 4 * Z;
    }
    fn acknowledge(&mut self) -> u8 {
        self.0.z_now += 7 * Z;
        self.0.z_interrupt = false;
        0xFF
    }
    #[inline]
    fn idle(&mut self, t: u32) {
        self.0.z_now += t as u64 * Z;
    }
    #[inline]
    fn interrupting(&self) -> bool {
        self.0.z_interrupt
    }
    #[inline]
    fn nmi(&mut self) -> bool {
        std::mem::take(&mut self.0.z_nmi)
    }
}

impl Sync for Board {
    fn sync(&mut self, s: &mut State) {
        s.bytes(&mut self.ram[..]);
        s.bytes(&mut self.zram[..]);
        s.bytes(&mut self.io);
        self.z80.sync(s);
        self.z_now.sync(s);
        self.z_on.sync(s);
        self.z_interrupt.sync(s);
        self.z_nmi.sync(s);
        self.mail.sync(s);
        self.now.sync(s);
        self.tick.sync(s);
        self.prescaler.sync(s);
        self.counters.sync(s);
        self.buffers.sync(s);
        self.flips.sync(s);
        self.pending.sync(s);
        self.levels.sync(s);
        self.watched.sync(s);
        self.sending.sync(s);
        self.converting.sync(s);
        self.second.sync(s);
        self.waits.sync(s);
        self.buttons.sync(s);
        self.rtc.sync(s);
        self.sound.sync(s);
        self.video.sync(s);
        self.flash.sync(s);
        if s.loading() {
            self.schedule();
        }
    }
}
