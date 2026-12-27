//! The sound chip, a T6W28, which is an SN76489 with a side for each ear;
//! and the two converters that play samples.

use crate::state::{State, Sync};
use crate::sync_fields;
use std::sync::OnceLock;

/// Samples a second, as heard: exactly 128 of the processor's clocks each.
pub const RATE: u64 = 48_000;
/// Clocks in one of the chip's steps: four to a sample.
const STEP: u64 = 32;
const STEPS: u64 = 4;

pub const VOICES: [&str; 6] = ["Tone 1", "Tone 2", "Tone 3", "Noise", "Left DAC", "Right DAC"];

/// Its two sides. The left's three tones are what's heard in both ears; the right's third only sets the noise's pitch.
pub const LEFT: usize = 0;
pub const RIGHT: usize = 1;

#[derive(Clone)]
pub struct Chip {
    pub periods: [u16; 3],
    pub noise_period: u16,
    pub noise: u8,
    /// Each side's volumes: 15 is silent.
    pub quiet: [[u8; 4]; 2],
    counters: [u16; 4],
    high: [bool; 4],
    pub shift: u16,
    latch: [u8; 2],
}
sync_fields!(Chip { periods, noise_period, noise, quiet, counters, high, shift, latch });

/// Two decibels a step.
const LOUD: [i32; 16] = [1000, 794, 631, 501, 398, 316, 251, 200, 158, 126, 100, 79, 63, 50, 40, 0];

impl Default for Chip {
    fn default() -> Self {
        Chip { periods: [0; 3], noise_period: 0, noise: 0, quiet: [[15; 4]; 2], counters: [0; 4], high: [false; 4], shift: 0x4000, latch: [0; 2] }
    }
}

impl Chip {
    pub fn write(&mut self, side: usize, v: u8) {
        if v & 0x80 != 0 {
            self.latch[side] = v >> 4 & 7;
        }
        let i = (self.latch[side] >> 1) as usize;
        if self.latch[side] & 1 != 0 {
            self.quiet[side][i] = v & 15;
        } else if i == 3 {
            if side == RIGHT {
                self.noise = v & 7;
                self.shift = 0x4000;
            }
        } else {
            let p = match (side, i) { (LEFT, _) => &mut self.periods[i], (_, 2) => &mut self.noise_period, _ => return };
            *p = if v & 0x80 != 0 { *p & 0x3F0 | v as u16 & 15 } else { *p & 15 | (v as u16 & 0x3F) << 4 };
        }
    }

    /// Sixteen of the Z80's clocks.
    fn step(&mut self) {
        for i in 0..3 {
            self.counters[i] = self.counters[i].saturating_sub(1);
            if self.counters[i] == 0 {
                self.counters[i] = self.periods[i];
                // (Too fast to hear, it's just on. Programs play samples that way.)
                self.high[i] = self.periods[i] < 2 || !self.high[i];
            }
        }
        self.counters[3] = self.counters[3].saturating_sub(1);
        if self.counters[3] == 0 {
            self.counters[3] = match self.noise & 3 { 3 => self.noise_period.max(1), n => 0x10 << n };
            self.high[3] = !self.high[3];
            if self.high[3] {
                let into = if self.noise & 4 != 0 { (self.shift ^ self.shift >> 1) & 1 } else { self.shift & 1 };
                self.shift = self.shift >> 1 | into << 14;
            }
        }
    }
    fn level(&self, side: usize, muted: u16) -> i32 {
        (0..4).filter(|i| muted >> i & 1 == 0 && if *i == 3 { self.shift & 1 != 0 } else { self.high[*i] }).map(|i| LOUD[self.quiet[side][i] as usize]).sum()
    }
    /// What a voice plays, in hertz.
    pub fn hz(&self, i: usize) -> f64 {
        let n = if i < 3 { self.periods[i] } else { match self.noise & 3 { 3 => self.noise_period, n => 0x10 << n } };
        crate::board::HZ as f64 / 64.0 / n.max(1) as f64 / if i == 3 { 16.0 } else { 1.0 }
    }
}

const TAPS: usize = 48;

/// Four steps to a sample, without what's too high for it folding back.
fn filter() -> &'static [i32; TAPS] {
    static F: OnceLock<[i32; TAPS]> = OnceLock::new();
    F.get_or_init(|| {
        let one = |i: usize| {
            let x = i as f64 - (TAPS as f64 - 1.0) / 2.0;
            let cut = 0.2;
            let s = (std::f64::consts::PI * x * cut).sin() / (std::f64::consts::PI * x);
            let w = std::f64::consts::PI * x / (TAPS as f64 / 2.0);
            s * (0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos())
        };
        let total: f64 = (0..TAPS).map(one).sum();
        std::array::from_fn(|i| (one(i) / total * 32768.0).round() as i32)
    })
}

#[derive(Clone)]
pub struct Sound {
    pub chip: Chip,
    /// What the converters were last given: 128 is the middle.
    pub dac: [u8; 2],
    /// Whether it's switched on.
    pub on: bool,
    next: u64,
    count: u8,
    recent: [(i32, i32); TAPS],
    at: u8,
    /// What's left after taking out how far from the middle it all sits.
    held: (i64, i64),

    // Not the machine's.
    pub muted: u16,
    /// Stereo, at `RATE`.
    pub output: Vec<i16>,
}

impl Default for Sound {
    fn default() -> Self {
        Sound { chip: Chip::default(), dac: [0x80; 2], on: false, next: STEP, count: 0, recent: [(0, 0); TAPS], at: 0, held: (0, 0), muted: 0, output: vec![] }
    }
}

impl Sound {
    /// Plays everything up to a moment.
    pub fn run(&mut self, now: u64) {
        while self.next <= now {
            self.next += STEP;
            let dac = |i: usize| if self.muted >> (4 + i) & 1 == 0 { (self.dac[i] as i32 - 0x80) * 24 } else { 0 };
            let (l, r) = if self.on { (self.chip.level(LEFT, self.muted), self.chip.level(RIGHT, self.muted)) } else { (0, 0) };
            self.recent[self.at as usize] = (l + dac(0), r + dac(1));
            self.at = ((self.at as usize + 1) % TAPS) as u8;
            self.chip.step();
            self.count += 1;
            if self.count as u64 >= STEPS {
                self.count = 0;
                self.put();
            }
        }
    }

    fn put(&mut self) {
        let (mut l, mut r) = (0i64, 0i64);
        for (i, k) in filter().iter().enumerate() {
            let (a, b) = self.recent[(self.at as usize + i) % TAPS];
            l += a as i64 * *k as i64;
            r += b as i64 * *k as i64;
        }
        let level = |v: i64, held: &mut i64| {
            // The output has a capacitor in the way, which lets only changes through.
            *held += (v - *held) >> 11;
            ((v - *held) * 5 >> 15).clamp(-32768, 32767) as i16
        };
        let out = [level(l, &mut self.held.0), level(r, &mut self.held.1)];
        if self.output.len() < RATE as usize * 8 {
            self.output.extend(out);
        }
    }

    pub fn write(&mut self, now: u64, side: usize, v: u8) {
        self.run(now);
        self.chip.write(side, v);
    }
    pub fn write_dac(&mut self, now: u64, side: usize, v: u8) {
        self.run(now);
        self.dac[side] = v;
    }
    pub fn switch(&mut self, now: u64, on: bool) {
        self.run(now);
        self.on = on;
        if !on {
            self.chip = Chip::default();
        }
    }
}

impl Sync for Sound {
    fn sync(&mut self, s: &mut State) {
        self.chip.sync(s);
        self.dac.sync(s);
        self.on.sync(s);
        self.next.sync(s);
        self.count.sync(s);
        self.recent.sync(s);
        self.at.sync(s);
        self.held.sync(s);
        if s.loading() && self.at as usize >= TAPS {
            s.fail();
            self.at = 0;
        }
    }
}
