//! The whole machine.

use crate::bios;
use crate::board::{Board, HZ, RAM};
use crate::cart::Cart;
use crate::cpu::Cpu;
use crate::state::{State, Sync};
use std::sync::Arc;

/// Why the machine stopped running.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stop {
    /// It ran as long as it was asked to.
    Done,
    /// A frame finished.
    Frame,
    /// The debugger stopped it.
    Debugger,
}

/// What the console is, and what its owner chose when they set it up.
#[derive(Clone)]
pub struct Setup {
    pub colour: bool,
    pub english: bool,
    /// The colours that a colour console shows grey games in: 0 to 4.
    pub theme: u8,
    /// What time it is where they are, in seconds since 1970.
    pub time: i64,
    /// A console's own BIOS, in place of ours.
    pub bios: Option<Arc<[u8]>>,
}
impl Default for Setup {
    fn default() -> Setup {
        // (The day that the colour one came out.)
        Setup { colour: true, english: true, theme: 0, time: 921_758_400, bios: None }
    }
}

pub struct Console {
    pub cpu: Cpu,
    pub board: Board,
    pub setup: Setup,
}

const MAGIC: &[u8; 8] = b"MACPOKT\x01";
/// Where the system keeps what was chosen.
const LANGUAGE: usize = 0x6F87 - RAM as usize;
const KIND: usize = 0x6F91 - RAM as usize;
const THEME: usize = 0x6F94 - RAM as usize;

impl Console {
    pub fn new(cart: Arc<Cart>, setup: Setup) -> Console {
        let mut c = Console { cpu: Cpu::default(), board: Self::board(&cart, &setup), setup };
        c.cpu.reset(&mut c.board);
        c
    }
    fn board(cart: &Arc<Cart>, s: &Setup) -> Board {
        let mut b = Board::new(cart.clone(), s.bios.clone().unwrap_or_else(bios::ours), s.colour, s.time);
        if s.bios.is_none() {
            (b.ram[LANGUAGE], b.ram[KIND], b.ram[THEME]) = (s.english as u8, if s.colour { 0x10 } else { 0 }, s.theme.min(4));
        }
        b
    }

    /// Off and on again. What's saved on the cartridge stays, and time's gone by.
    pub fn power_cycle(&mut self) {
        self.setup.time = self.board.rtc.base + self.board.seconds();
        let cart = self.board.cart.clone();
        let mut b = Self::board(&cart, &self.setup);
        std::mem::swap(&mut b.flash, &mut self.board.flash);
        b.flash.quiet();
        if self.setup.bios.is_some() {
            // (The console's memory has a battery of its own, and a real BIOS keeps what it was told in there.)
            std::mem::swap(&mut b.ram, &mut self.board.ram);
        }
        self.keep(&mut b);
        self.board = b;
        self.cpu = Cpu::default();
        self.cpu.reset(&mut self.board);
    }
    /// What the user's set, rather than the machine.
    fn keep(&self, b: &mut Board) {
        b.buttons = self.board.buttons;
        b.sound.muted = self.board.sound.muted;
        b.video.hidden = self.board.video.hidden;
        b.video.log_changes = self.board.video.log_changes;
    }

    /// Starts again with what's in memory still there. (The console has no button for it: it's as if the batteries had slipped.)
    pub fn reset(&mut self) {
        let ram = self.board.ram.clone();
        let sound = self.board.zram.clone();
        self.power_cycle();
        (self.board.ram, self.board.zram) = (ram, sound);
    }

    pub fn seconds(&self) -> f64 {
        self.board.now as f64 / HZ as f64
    }
    /// It's switched itself off: or stopped where nothing will ever wake it.
    pub fn crashed(&self) -> bool {
        self.cpu.halted && self.cpu.mask == 7
    }

    // MARK: Running

    /// One instruction, or an interrupt, or one thing that the DMA copies.
    #[inline]
    pub fn step(&mut self) {
        self.cpu.step(&mut self.board);
        // (Nothing the Z80 does is noticed sooner than this, unless it's looked at.)
        if self.board.now > self.board.z_now + 512 {
            self.board.catch_up();
        }
    }

    /// Runs until `target`, in clocks since it was switched on, or until a frame finishes.
    pub fn run(&mut self, target: u64) -> Stop {
        while self.board.now < target {
            self.step();
            if self.board.video.frame_ready {
                self.board.video.frame_ready = false;
                return Stop::Frame;
            }
        }
        Stop::Done
    }

    /// Brings everything up to now, so the sound's all there to be taken.
    pub fn settle(&mut self) {
        self.board.catch_up();
        self.board.sound.run(self.board.now);
    }
    /// Makes the picture be as it is this moment, for when it's stopped partway down one.
    pub fn compose(&mut self) {
        self.board.video.compose_now(self.board.now);
    }
    pub fn take_audio(&mut self, into: &mut Vec<i16>) {
        into.append(&mut self.board.sound.output);
    }

    // MARK: Save states

    fn sync(&mut self, s: &mut State) {
        self.cpu.sync_all(s);
        self.board.sync(s);
    }

    /// Everything but the cartridge's ROM and the BIOS.
    pub fn save_state(&mut self) -> Vec<u8> {
        let mut s = State::saver();
        s.bytes(&mut MAGIC.clone());
        let mut id = self.board.cart.id;
        id.sync(&mut s);
        self.board.video.colour.sync(&mut s);
        self.sync(&mut s);
        s.finish()
    }

    /// Goes back to a saved state. If it can't, the machine's as it was.
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        let mut magic = [0u8; 8];
        let mut id = 0u32;
        let mut colour = false;
        let mut s = State::loader(data);
        s.bytes(&mut magic);
        id.sync(&mut s);
        colour.sync(&mut s);
        if &magic != MAGIC {
            return Err(if magic[..7] == MAGIC[..7] { "This state is from a different version of MacPocket.".into() } else { "This isn’t a MacPocket state.".into() });
        }
        if id != self.board.cart.id {
            return Err("This state was saved with a different cartridge.".into());
        }
        if colour != self.board.video.colour {
            return Err(format!("This state was saved on the {} console: choose that one in Settings to go back to it.", if colour { "colour" } else { "grey" }));
        }
        let before = self.save_state();
        self.sync(&mut s);
        if !s.complete() {
            let mut b = State::loader(&before[13..]);
            self.sync(&mut b);
            return Err("This state is damaged.".into());
        }
        Ok(())
    }
}

/// The buttons, by their bits.
pub const BUTTONS: [&str; 7] = ["up", "down", "left", "right", "a", "b", "option"];
/// Buttons' names as bits.
pub fn buttons(names: &[&str]) -> Result<u8, String> {
    names.iter().try_fold(0, |v, n| BUTTONS.iter().position(|b| b.eq_ignore_ascii_case(n)).map(|i| v | 1 << i).ok_or(format!("“{n}” isn’t a button. They’re: {}.", BUTTONS.join(", "))))
}
