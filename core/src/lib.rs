//! A Neo Geo Pocket, grey or colour: no windows, clocks or threads. The same
//! things done to it at the same times always have the same results.

#![allow(clippy::precedence)]

pub mod asm;
pub mod bios;
pub mod board;
pub mod cart;
pub mod console;
pub mod cpu;
pub mod debug;
pub mod disasm;
pub mod expr;
pub mod flash;
pub mod inspect;
pub mod isa;
pub mod names;
pub mod png;
pub mod rewind;
pub mod rtc;
pub mod session;
pub mod sound;
pub mod state;
pub mod symbols;
pub mod video;
pub mod z80;
pub mod z80asm;
pub mod z80dis;

pub use console::{Console, Setup, Stop};
