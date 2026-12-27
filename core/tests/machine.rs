//! The whole console, running little programs written for these tests.

use pocket_core::board::HZ;
use pocket_core::cart::Cart;
use pocket_core::console::buttons;
use pocket_core::session::Session;
use pocket_core::video::{HEIGHT, LINE, LINES, WIDTH};
use pocket_core::{asm, expr::Nothing, Console, Setup};
use serde_json::json;
use std::sync::Arc;

/// A program from lines divided by bars. A label starts with a colon.
fn source(s: &str) -> String {
    s.split('|').map(|l| l.trim()).map(|l| l.strip_prefix(':').map_or(format!("  {l}\n"), |l| format!("{l}\n"))).collect()
}
fn build(s: &str) -> Vec<u8> {
    asm::assemble(&source(s), None, &Nothing).and_then(|p| p.rom()).unwrap_or_else(|e| panic!("{s}: {e}"))
}
fn with(setup: Setup, s: &str) -> Console {
    Console::new(Arc::new(Cart::new(&build(s)).unwrap()), setup)
}
fn console(s: &str) -> Console {
    with(Setup::default(), s)
}
fn frames(c: &mut Console, n: u64) {
    let to = c.board.video.frame_number + n;
    while c.board.video.frame_number < to && !c.crashed() {
        c.run(u64::MAX);
    }
}
/// Runs until it gets to a loop to itself.
fn finish(c: &mut Console) {
    for _ in 0..40_000_000 {
        if c.cpu.pc >= 0x20_0000 && c.cpu.pc < 0x40_0000 && c.board.peek16(c.cpu.pc) == 0xFE68 {
            return;
        }
        c.step();
    }
    panic!("It never finished: it’s at {:06X}.", c.cpu.pc);
}
fn dot(c: &Console, x: usize, y: usize) -> u32 {
    let p = c.board.video.frame.pixels[y * WIDTH + x];
    // (As the console has it: 0BGR.)
    p >> 4 & 15 | (p >> 12 & 15) << 4 | (p >> 20 & 15) << 8
}

/// Patting the watchdog each frame, as every game has to; and a stop at the end.
const TICK: &str = "ld xwa,tick | ld ($6FCC),xwa | jr start2 |:tick: ld ($6F),$4E | inc 1,($5000) | reti |:start2:";

#[test]
fn starts_a_game_with_everything_as_it_should_be() {
    let c = &mut console("ld ($4000),xsp | push sr | pop ($4004) |:stay: jr stay");
    finish(c);
    let b = &c.board;
    assert_eq!((b.peek32(0x4000), b.peek8(0x6F91), b.peek8(0x6F87), b.peek16(0x6F80), b.peek8(0x6F83), b.peek8(0x6C58), b.peek8(0x6C59)), (0x6C00, 0x10, 1, 0x3FF, 0x40, 3, 0));
    assert_eq!((b.peek8(0x6E) & 0xF0, b.peek8(0x8000), c.cpu.mask), (0xF0, 0xC0, 0));
    assert!(c.seconds() < 0.2, "{}", c.seconds());
    let c = &mut with(Setup { colour: false, english: false, ..Setup::default() }, "nop |:stay: jr stay");
    finish(c);
    assert_eq!((c.board.peek8(0x6F91), c.board.peek8(0x6F87)), (0, 0));
}

#[test]
fn a_frame_is_as_long_as_it_should_be() {
    let c = &mut console(&format!("{TICK} ld ($5000),0 |:stay: jr stay"));
    frames(c, 20);
    let (from, n) = (c.board.now, c.board.peek8(0x5000));
    frames(c, 60);
    assert_eq!(c.board.peek8(0x5000), n + 60);
    let each = (c.board.now - from) as f64 / 60.0;
    assert!((each - (LINE * LINES as u64) as f64).abs() < 5.0, "{each}");
    assert_eq!((c.board.refresh_rate() * 100.0).round(), 5995.0);
}

#[test]
fn the_watchdog_switches_it_off() {
    let c = &mut console("ld xwa,tick | ld ($6FCC),xwa |:stay: jr stay |:tick: reti");
    c.run(1);
    while !c.crashed() && c.seconds() < 3.0 {
        c.step();
    }
    assert!((0.67..0.85).contains(&c.seconds()), "{}", c.seconds());
    assert_eq!(c.cpu.vector, 0x24);
    // And so does an instruction that isn't one, and asking.
    for (s, v) in [("db 1", 8), ("ld rw3,0 | swi 1", 4)] {
        let c = &mut console(s);
        frames(c, 60);
        assert!(c.crashed(), "{s}");
        assert_eq!(c.cpu.vector, v, "{s}");
    }
}

#[test]
fn timers_count() {
    // 48 kHz over 48, a thousand times a second; and another counting ten of those.
    let c = &mut console(&format!(
        "{TICK} ld xwa,one | ld ($6FD4),xwa | ld xwa,two | ld ($6FD8),xwa | ldw ($5002),0 | ldw ($5004),0 | ld ($24),1 | ld ($22),48 | ld ($23),10 | ld ($73),$99 | ld ($20),$83 |:stay: jr stay |:one: incw 1,($5002) | reti |:two: incw 1,($5004) | reti"
    ));
    c.run(HZ / 4);
    finish(c);
    let (a, b) = (c.board.peek16(0x5002), c.board.peek16(0x5004));
    let from = c.board.now;
    while c.board.now < from + HZ {
        c.step();
    }
    assert!((999..=1001).contains(&(c.board.peek16(0x5002) - a)) && (99..=101).contains(&(c.board.peek16(0x5004) - b)), "{} {}", c.board.peek16(0x5002) - a, c.board.peek16(0x5004) - b);
    // Two as one, of sixteen bits: 3 kHz over 1000.
    let c = &mut console(&format!("{TICK} ld xwa,one | ld ($6FE0),xwa | ldw ($5002),0 | ld ($28),$43 | ld ($26),1000&255 | ld ($27),1000/256 | ld ($74),$90 | ld ($20),$8C |:stay: jr stay |:one: incw 1,($5002) | reti"));
    finish(c);
    let from = c.board.now;
    while c.board.now < from + 2 * HZ {
        c.step();
    }
    assert_eq!(c.board.peek16(0x5002), 6);
}

#[test]
fn a_timer_counts_the_lines() {
    let c = &mut console(&format!("{TICK} ld xwa,one | ld ($6FD4),xwa | ld ($24),0 | ld ($22),1 | ld ($73),9 | ld ($20),$81 | ldw ($5002),0 | ld xix,$5100 |:stay: jr stay |:one: incw 1,($5002) | ld a,($8009) | ld (xix+),a | reti"));
    frames(c, 10);
    let n = c.board.peek16(0x5002);
    frames(c, 1);
    assert_eq!(c.board.peek16(0x5002) - n, 152);
    // The first of them comes as the first line's being got ready, and none before the last.
    let lines: Vec<u8> = (0..1000).map(|i| c.board.peek8(0x5100 + i)).skip_while(|v| *v != 0).take(153).collect();
    assert_eq!((lines[0], lines[1], lines[151], lines[152]), (0, 1, 151, 0));
    // With the pulses off, there are none.
    let c = &mut console(&format!("{TICK} ld xwa,one | ld ($6FD4),xwa | ld ($8000),$80 | ld ($24),0 | ld ($22),1 | ld ($73),9 | ldw ($5002),0 | ld ($20),$81 |:stay: jr stay |:one: incw 1,($5002) | reti"));
    frames(c, 10);
    assert_eq!(c.board.peek16(0x5002), 0);
}

#[test]
fn colours_change_as_the_line_is_shown() {
    // The background, from a table, by micro DMA with every line: what's sent at line k shows at the one before.
    let c = &mut console(&format!(
        "{TICK} ld ($8118),$80 | ldw ($83E0),0 | ld xwa,again | ld ($6FCC),xwa | ld xix,$5100 | ld wa,0 | ld bc,152 |:fill: ld (xix+),wa | inc 1,wa | djnz bc,fill | ld ($24),0 | ld ($22),1 | ld ($73),0 | ld ($20),$81 |:stay: jr stay |:again: ld ($6F),$4E | ld ($73),0 | push xwa | ld xwa,$5100 | ldc dmas0,xwa | ld xwa,$83E0 | ldc dmad0,xwa | ld wa,152 | ldc dmac0,wa | ld a,9 | ldc dmam0,a | ld ($7C),$10 | pop xwa | reti"
    ));
    frames(c, 12);
    for y in [0, 1, 70, 149] {
        assert_eq!(dot(c, 100, y), y as u32 + 2, "{y}");
        assert_eq!(dot(c, 0, y), y as u32 + 1, "{y}");
    }
}

#[test]
fn planes_scroll_and_have_an_order() {
    // Tile 1 is all colour 1, and 2 has a dot at its top left.
    let set = "ld xix,$A010 | ld b,8 |:one: ldw (xix+),$5555 | djnz b,one | ldw (xix),$C000 | ldw ($8282),$00F | ldw ($8306),$0F0 | ldw ($8302),$F00 | ldw ($820A),$0FF | ld ($8118),$80 | ldw ($83E0),$123 ";
    let c = &mut console(&format!("{TICK} {set} | ldw ($9000),1 | ldw ($9000+2*33),$8001 | ldw ($9800),2 | ldw ($9802),1 | ldw ($9804),$C002 |:stay: jr stay"));
    frames(c, 10);
    assert_eq!([dot(c, 0, 0), dot(c, 7, 7), dot(c, 8, 0), dot(c, 8, 8), dot(c, 23, 7), dot(c, 16, 7), dot(c, 0, 8)], [0x00F, 0x00F, 0xF00, 0x00F, 0x0F0, 0x123, 0x123]);
    // Which plane's in front, and scrolling that goes round.
    c.board.poke8(0x8030, 0x80);
    c.board.poke8(0x8034, 0xFC);
    c.board.poke8(0x8035, 0xF8);
    frames(c, 2);
    assert_eq!([dot(c, 0, 0), dot(c, 4, 8), dot(c, 12, 8), dot(c, 11, 8)], [0x00F, 0x0F0, 0xF00, 0x00F]);
    // The window, and what's round it.
    for (a, v) in [(0x8002, 8), (0x8003, 4), (0x8004, 20), (0x8005, 10), (0x8012, 3)] {
        c.board.poke8(a, v);
    }
    c.board.poke8(0x83F6, 0x54);
    c.board.poke8(0x83F7, 0x06);
    frames(c, 2);
    assert_eq!([dot(c, 7, 8), dot(c, 12, 8), dot(c, 27, 13), dot(c, 28, 13), dot(c, 27, 14), dot(c, 27, 3)], [0x654, 0xF00, 0x123, 0x654, 0x654, 0x654]);
}

#[test]
fn sprites_and_their_chains() {
    let c = &mut console(&format!(
        "{TICK} ld xix,$A010 | ld b,8 |:one: ldw (xix+),$5555 | djnz b,one | ldw ($8202),$00F | ldw ($820A),$0F0 | ldw ($8282),$F00 | ldw ($9000+2*4),1 | ld ($8C01),1 | ld ($8C02),1
         | ld xix,$8800 | ld xiy,list | ld bc,16 | ldir (xix+),(xiy+) |:stay: jr stay |:list: db 1,$18,10,20, 1,$1E,8,1, 1,$08,34,0, 1,$10,38,2"
    ));
    frames(c, 10);
    // The second's 8 across and 1 down from the first. The third's behind the plane, and the fourth behind the front one, but in front of the other.
    assert_eq!([dot(c, 10, 20), dot(c, 17, 27), dot(c, 18, 20), dot(c, 18, 21), dot(c, 25, 28), dot(c, 26, 21), dot(c, 34, 1), dot(c, 39, 1), dot(c, 45, 9), dot(c, 40, 1)], [0x00F, 0x00F, 0, 0x0F0, 0x0F0, 0, 0xF00, 0xF00, 0x00F, 0x0F0]);
    let v = pocket_core::inspect::sprites(c);
    assert_eq!((&v[1]["x"], &v[1]["y"], &v[1]["chained"], &v[4]["visible"]), (&json!(18), &json!(21), &json!(true), &json!(false)));
    // Everything moved at once.
    c.board.poke8(0x8020, 5);
    c.board.poke8(0x8021, 0xFF);
    frames(c, 2);
    assert_eq!([dot(c, 15, 19), dot(c, 14, 19)], [0x00F, 0]);
}

#[test]
fn too_much_writing_costs_sprites() {
    // Writes to video memory all the way down the picture: the last sprites in the list go, and it says so.
    let c = &mut console(&format!(
        "{TICK} ld xix,$A010 | ld b,8 |:one: ldw (xix+),$5555 | djnz b,one | ldw ($8202),$00F | ld xix,$8800+63*4 | ld (xix),1 | ld (xix+1),$18 | ld (xix+2),10 | ld (xix+3),20 | ld ($8800),1 | ld ($8801),$18 | ld ($8802),30 | ld ($8803),20 | ld ($5010),0 |:go: cp ($5010),0 | jr z,go | ld xde,$9800 | ld wa,0 |:busy: ld (xde),wa | ld (xde),wa | ld (xde),wa | ld (xde),wa | ld (xde),wa | ld (xde),wa | jr busy"
    ));
    frames(c, 8);
    assert_eq!([dot(c, 12, 22), dot(c, 32, 22), c.board.peek8(0x8010) as u32 & 0x80], [0x00F, 0x00F, 0]);
    c.board.poke8(0x5010, 1);
    frames(c, 3);
    assert_eq!([dot(c, 12, 22), dot(c, 32, 22)], [0, 0x00F]);
    while c.board.video.line != 100 {
        c.step();
    }
    assert_eq!(c.board.peek8(0x8010) & 0x80, 0x80);
}

#[test]
fn grey_games_on_both_consoles() {
    let s = format!("grey | {TICK} ld xix,$A010 | ld b,8 |:one: ldw (xix+),$5555 | djnz b,one | ld ($8109),7 | ld ($810D),3 | ldw ($9000),1 | ldw ($9002),$2001 |:stay: jr stay");
    let c = &mut with(Setup { colour: false, ..Setup::default() }, &s);
    frames(c, 10);
    let shade = |c: &Console, x| c.board.video.frame.pixels[x] & 0xFF;
    assert_eq!([shade(c, 0), shade(c, 8), shade(c, 16)], [255 - 7 * 36, 255 - 3 * 36, 255]);
    // In colour, they're the ones that were chosen: a different set each.
    let mut seen = std::collections::HashSet::new();
    for theme in 0..5 {
        let c = &mut with(Setup { theme, ..Setup::default() }, &s);
        frames(c, 10);
        assert_eq!(dot(c, 0, 0), c.board.peek16(0x83A0 + 14) as u32);
        assert_eq!(dot(c, 8, 0), c.board.peek16(0x83B0 + 6) as u32);
        assert!(c.board.video.greys());
        seen.insert([dot(c, 0, 0), dot(c, 8, 0)]);
    }
    assert_eq!(seen.len(), 5);
}

#[test]
fn the_two_processors() {
    // The Z80 adds one to what it's sent, and interrupts to say it's done; and counts a timer's interrupts, and the NMIs.
    let c = &mut console(&format!(
        "{TICK} ld xwa,done | ld ($6FD0),xwa | ld ($5010),0 | ld xhl,code | ld xde,$7000 | ld bc,codeend-code | ldir | ld ($B8),$55 | ld ($B9),$55 | ld ($5011),0 | ld b,200 |:wait: djnz b,wait | ld ($BC),41 | ld ($BA),0 | ld ($28),4 | ld ($27),48 | ld ($25),$B0 | ld ($20),$88 |:stay: jr stay
         |:done: inc 1,($5010) | reti
         |:code: |z80 | di | ld sp,$1000 | im 1 | ei | jp main | ds $38-$,0 | push hl | ld hl,($f00) | inc hl | ld ($f00),hl | pop hl | ei | ret | ds $66-$,0 | push af | ld a,($8000) | inc a | ld ($8000),a | ld ($c000),a | pop af | retn |:main: ld hl,0 | ld ($f00),hl |:here: jr here | endz80 |:codeend: even"
    ));
    c.run(HZ / 2);
    finish(c);
    let from = c.board.now;
    let n = c.board.peek16(0x7F00);
    while c.board.now < from + HZ {
        c.step();
    }
    c.settle();
    assert_eq!((c.board.peek8(0xBC), c.board.peek8(0x5010)), (42, 1));
    // (The timer turns its output over a thousand times a second, and only going up interrupts.)
    let n = c.board.peek16(0x7F00) - n;
    assert!((499..=501).contains(&n), "{n}");
}

/// How often a sound goes round, by how often it goes up through the middle.
fn pitch(s: &[i16]) -> f64 {
    let ups = s.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
    ups as f64 * 48_000.0 / s.len() as f64
}
fn listen(c: &mut Console, seconds: f64) -> (Vec<i16>, Vec<i16>) {
    c.settle();
    c.board.sound.output.clear();
    let to = c.board.now + (HZ as f64 * seconds) as u64;
    while c.board.now < to {
        c.step();
    }
    c.settle();
    let o = std::mem::take(&mut c.board.sound.output);
    (o.iter().step_by(2).copied().collect(), o.iter().skip(1).step_by(2).copied().collect())
}

#[test]
fn sounds() {
    // Written straight to the chip, with the Z80 off: 440 Hz, in the left ear only.
    let c = &mut console(&format!("{TICK} ld ($B8),$55 | ld ($A1),$80|(218&15) | ld ($A1),218/16 | ld ($A1),$92 | ld ($A0),$9F |:stay: jr stay").replace("$80|(218&15)", "$80+(218&15)"));
    finish(c);
    listen(c, 0.5);
    let (l, r) = listen(c, 1.0);
    assert_eq!(l.len(), 48_000);
    assert!((pitch(&l) - 440.4).abs() < 1.5, "{}", pitch(&l));
    assert!(l.iter().any(|v| *v > 1000) && r.iter().all(|v| v.abs() < 4), "{:?} {:?}", l.iter().max(), r.iter().max());
    // Silenced, it's silent.
    c.board.sound.muted = 1;
    listen(c, 0.2);
    assert!(listen(c, 0.2).0.iter().all(|v| v.abs() < 40));
    // Samples, whether or not the chip's on.
    let c = &mut console(&format!("{TICK} ld a,$40 |:loop: ld ($A3),a | xor a,$C0 | ld b,87 |:wait: djnz b,wait | jr loop"));
    c.run(HZ / 2);
    let (l, r) = listen(c, 0.5);
    assert!(r.iter().any(|v| *v > 500) && l.iter().all(|v| v.abs() < 4), "{:?} {:?}", l.iter().max(), r.iter().max());
}

#[test]
fn saves() {
    // By the BIOS: a block wiped, and 256 bytes written, and read back.
    let program = format!("{TICK} ld xhl,$5100 | ld b,0 |:fill: ld (xhl+),b | djnz b,fill | ld ra3,0 | ld rb3,$21 | ld rw3,8 | swi 1 | ld ($5010),ra3 | ld ra3,0 | ld rbc3,1 | ld xhl3,$5100 | ld xde3,$1FA000 | ld rw3,6 | swi 1 | ld ($5011),ra3 | ld a,($3FA001) | ld ($5012),a |:stay: jr stay").replace("ld ($5010),ra3", "ld a,ra3 | ld ($5010),a").replace("ld ($5011),ra3", "ld a,ra3 | ld ($5011),a");
    let c = &mut console(&program);
    c.run(1);
    finish(c);
    assert_eq!([c.board.peek8(0x5010), c.board.peek8(0x5011), c.board.peek8(0x5012)], [0, 0, 255]);
    assert_eq!((c.board.peek8(0x3F_A0FF), c.board.peek8(0x3F_A100)), (1, 0xFF));
    // What's kept is only what's changed, and it's there when it's switched off and on.
    let kept = c.board.flash.save();
    assert!(kept.len() < 9000);
    c.power_cycle();
    assert_eq!(c.board.peek8(0x3F_A001), 255);
    let mut fresh = console(&program);
    assert_eq!(fresh.board.peek8(0x3F_A001), 0xFF);
    assert!(fresh.board.flash.load(&kept) && !fresh.board.flash.load(b"nonsense"));
    assert_eq!(fresh.board.peek8(0x3F_A0FF), 1);
    // By hand, as homebrew does it: what the chip says it is, and that it can't turn a 0 back into a 1.
    let c = &mut console(&format!(
        "{TICK} jr go |:cmd macro | ld ($205555),$AA | ld ($202AAA),$55 | ld ($205555),\\1 | endm |:go: ld xhl,code | ld xde,$4100 | ld bc,codeend-code | ldir | call $4100 |:stay: jr stay |:code: cmd $90 | ld wa,($200000) | ld ($5010),wa | ld ($200000),$F0 | cmd $A0 | ld ($3F0000),$0F | ld b,100 |:w1: djnz b,w1 | cmd $A0 | ld ($3F0000),$FC | ld b,100 |:w2: djnz b,w2 | ld a,($3F0000) | ld ($5012),a | ld ($200000),$F0 | ld a,($3F0000) | ld ($5013),a | ret |:codeend: even"
    ));
    finish(c);
    assert_eq!(c.board.peek16(0x5010), 0x2F98);
    assert_eq!(c.board.peek8(0x3F_0000) & 0x0F, 0x0C);
}

#[test]
fn what_the_bios_does() {
    // The time, to memory: five seconds after it was switched on at 23:59:58 on New Year's Eve.
    let setup = Setup { time: 1_798_761_598, ..Setup::default() };
    let c = &mut with(setup, &format!("{TICK} ld a,0 |:wait: cp ($5000),250 | jr nz,wait | ld xhl3,$5010 | ld rw3,2 | swi 1 | ld ra3,$13 | ld rw3,5 | swi 1 |:stay: jr stay"));
    finish(c);
    let t: Vec<u8> = (0..7).map(|i| c.board.peek8(0x5010 + i)).collect();
    assert_eq!((&t[..5], t[5] >> 4, t[6]), (&[0x27, 1, 1, 0, 0][..], 0, 0x35));
    // The letters: an A's where 'A' is, in colour 3 on colour 1; and a space's plain.
    let row = |c: &Console, n: u32, y: u32| c.board.peek16(0xA000 + n * 16 + y * 2);
    assert_eq!((row(c, 65, 0), row(c, 65, 3), row(c, 32, 0)), (0b01_01_01_11_11_11_01_01, 0b01_11_11_11_11_11_11_01, 0x5555));
    // The speed, a priority, and an alarm that goes off at the next minute.
    let setup = Setup { time: 1_798_761_598 - 120, ..Setup::default() };
    let c = &mut with(setup, &format!("{TICK} ld xwa,rang | ld ($6FC8),xwa | ld ($5010),0 | ld rc3,0 | ld rb3,2 | ld rw3,4 | swi 1 | ld rc3,0 | ld rb3,2 | ld rw3,1 | swi 1 | ld qc3,$31 | ld rb3,$23 | ld rc3,$58 | ldf 3 | ld w,9 | add w,w | add w,w | ld xix,$FFFE00 | ld xix,(xix+w) | call xix |:stay: jr stay |:rang: inc 1,($5010) | reti"));
    finish(c);
    assert_eq!((c.board.peek8(0x80), c.board.levels[0x0A], c.board.peek8(0x5010)), (2, 2, 0));
    c.run(1);
    let from = c.board.now;
    while c.board.now < from + 4 * HZ {
        c.step();
    }
    assert_eq!(c.board.peek8(0x5010), 1);
    // Buttons, a frame late at most.
    c.board.buttons = buttons(&["left", "a", "option"]).unwrap();
    frames(c, 2);
    assert_eq!(c.board.peek8(0x6F82), 0x54);
}

#[test]
fn nobody_on_the_cable() {
    let c = &mut console(&format!("{TICK} ld rw3,16 | swi 1 | ld rb3,$41 | ld rw3,19 | swi 1 | ld rw3,17 | swi 1 | ld rw3,18 | swi 1 | ld b,0 |:w: djnz b,w | ld rw3,20 | swi 1 | ld a,ra3 | ld ($5010),a | ld a,($B1) | ld ($5011),a |:stay: jr stay"));
    finish(c);
    assert_eq!((c.board.peek8(0x5010), c.board.peek8(0x5011) & 4), (1, 4));
}

#[test]
fn the_same_every_time() {
    let text = source(&format!("{TICK} ld xix,$9000 | ld wa,1 |:loop: ld (xix),wa | mul wa,77 | inc 2,xix | and xix,$97FF | or xix,$9000 | inc 1,wa | ld ($B8),$55 | ld ($A1),a | ld ($A0),w | cp ($6F82),0 | jr z,loop | inc 3,wa | jr loop"));
    let dir = std::env::temp_dir().join(format!("macpocket-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("same.asm");
    std::fs::write(&path, text).unwrap();
    let new = || Session::new(&json!({"path": path.to_str().unwrap()})).unwrap();
    let play = |s: &mut Session, from: u32, to: u32| (from..to).for_each(|i| {
        s.input(if i % 7 == 0 { 0x10 } else { 0 });
        s.run(99_999);
    });
    let (mut a, mut b) = (new(), new());
    play(&mut a, 0, 200);
    play(&mut b, 0, 100);
    let half = b.console.save_state();
    play(&mut b, 100, 200);
    assert!(a.console.save_state() == b.console.save_state());
    // From the state, in another.
    let mut c = new();
    c.load_state(&half).unwrap();
    c.input(if 99 % 7 == 0 { 0x10 } else { 0 });
    play(&mut c, 100, 200);
    assert!(a.console.save_state() == c.console.save_state());
    // A damaged one changes nothing.
    let was = c.console.save_state();
    assert!(c.load_state(&half[..half.len() - 9]).is_err() && c.load_state(b"MACPOKT\x02").is_err() && c.load_state(b"").is_err());
    assert!(was == c.console.save_state());
    // Back an instruction, and back a second, and on again to the same place.
    let (at, pc) = (a.console.board.now, a.console.cpu.pc);
    a.command("back", &json!({"count": 5})).unwrap();
    assert!(a.console.board.now < at);
    a.command("step", &json!({"kind": "into", "count": 5})).unwrap();
    a.run(1 << 30);
    assert_eq!((a.console.board.now, a.console.cpu.pc), (at, pc));
    a.command("rewind", &json!({"seconds": 1})).unwrap();
    assert!((at - a.console.board.now) as f64 / HZ as f64 > 0.99);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn both_halves_of_a_big_cartridge() {
    let mut rom = build("ld a,($800000) | ld ($5010),a | ld wa,($6C58) | ld ($5012),wa |:stay: jr stay");
    rom.resize(0x30_0000, 0xFF);
    rom[0x20_0000] = 0x5A;
    let c = &mut Console::new(Arc::new(Cart::new(&rom).unwrap()), Setup::default());
    finish(c);
    assert_eq!((c.board.peek8(0x5010), c.board.peek16(0x5012)), (0x5A, 0x0203));
    assert_eq!(c.board.video.frame.pixels.len(), WIDTH * HEIGHT);
}
