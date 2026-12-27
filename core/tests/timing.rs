//! How long things take, against what's been measured on a real console: the
//! figures are from the NgpCraft wiki's tables (its §38), which were made with
//! test ROMs of their own.

use pocket_core::cart::Cart;
use pocket_core::{asm, expr::Nothing, Console, Setup};
use std::sync::Arc;

fn console() -> Console {
    let mut rom = vec![0u8; 0x8_0000];
    rom[0x1C..0x20].copy_from_slice(&0x20_0040u32.to_le_bytes());
    rom[0x23] = 0x10;
    // (Nothing but a loop.)
    rom[0x40..0x42].copy_from_slice(&[0x68, 0xFE]);
    let mut c = Console::new(Arc::new(Cart::new(&rom).unwrap()), Setup::default());
    while c.cpu.pc != 0x20_0040 {
        c.step();
    }
    c.cpu.mask = 7;
    c
}

/// Clocks for each of these, one after another, at an address: with everything in the registers pointing somewhere in memory.
fn takes(source: &str, times: usize, at: u32, each: u32) -> f64 {
    let mut c = console();
    let text = format!("  rept {times}\n  {}\n  endr\n", source.replace('|', "\n  "));
    let p = asm::assemble(&text, Some(at), &Nothing).unwrap_or_else(|e| panic!("{source}: {e}"));
    for (i, b) in p.sections[0].data.iter().enumerate() {
        assert!(c.board.poke8(at + i as u32, *b));
    }
    for (n, v) in [("xix", 0x6000), ("xiy", 0x6100), ("xde", 0x6200), ("xhl", 0x6300), ("xwa", 0x21), ("xbc", 0x0007_0005), ("xiz", 0x0001_0003)] {
        assert!(pocket_core::debug::set_register(&mut c, n, v));
    }
    c.cpu.pc = at;
    c.board.write_watchdog();
    let end = at + p.sections[0].data.len() as u32;
    let mut from = 0;
    let mut n = 0;
    while c.cpu.pc != end {
        // (Not the first few, while the queue fills.)
        if n == times / 4 * each as usize {
            from = c.board.now;
        }
        let was = c.cpu.instructions;
        c.step();
        n += (c.cpu.instructions - was) as usize;
    }
    (c.board.now - from) as f64 / (times - times / 4) as f64
}

const RAM: u32 = 0x4000;
const ROM: u32 = 0x20_1000;

#[test]
fn as_measured_from_ram() {
    let mut wrong = vec![];
    for (source, each, want) in [
        ("mul wa,c", 1, 22.0), ("mul xwa,bc", 1, 28.0), ("muls wa,c", 1, 18.0), ("muls xwa,bc", 1, 24.0), ("div wa,c", 1, 30.0), ("div xwa,bc", 1, 46.0), ("divs wa,c", 1, 36.0), ("divs xwa,bc", 1, 52.0), ("ld a,b", 1, 4.0), ("ld a,qa", 1, 6.0), ("nop", 1, 4.0),
        ("ld (xde),a", 1, 10.0), ("ld (xde),wa", 1, 10.0), ("bit 3,(xde)", 1, 14.0), ("set 3,(xde)", 1, 16.0), ("ldiw", 1, 18.0),
        // (One at an even address and the next at an odd one: 10 and 12.)
        ("ld (xde+2),wa", 1, 11.0), ("ld wa,(xde+2)", 1, 11.0),
    ] {
        let t = takes(source, 40, RAM, each);
        if (t - want).abs() > 0.01 {
            wrong.push(format!("{source}: {t}, and it should be {want}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn as_measured_from_the_cartridge() {
    // A jump to what's next, with nothing fetched ahead that's any use.
    let p = takes("jp *+4", 40, ROM, 1);
    assert_eq!(p, 20.0);
}

#[test]
fn copying() {
    // So many words, from memory to memory.
    for (at, extra) in [(RAM, 0.0), (ROM, -2.0)] {
        let t = takes("ld bc,100 | ldirw", 12, at, 2) - takes("ld bc,100 | nop", 12, at, 2) + if at == RAM { 4.0 } else { 0.0 };
        assert!((t - 1400.0 - extra).abs() <= 6.0, "{t} at {at:x}");
    }
}
