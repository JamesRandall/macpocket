//! That the three things that know the TLCS-900/H's instructions agree about
//! all of them: the processor, the disassembler and the assembler.

use pocket_core::cpu::{Bus, Cpu, SP};
use pocket_core::{asm, disasm, expr::Nothing};

/// Memory, and nothing else.
struct Flat(Vec<u8>);
impl Bus for Flat {
    fn fetch(&mut self, a: u32) -> u8 { self.0[a as usize & 0xFFFF] }
    fn fetch_time(&self, _: u32) -> i32 { 1 }
    fn read(&mut self, a: u32, n: u32) -> u32 { (0..n).fold(0, |v, i| v | (self.0[(a + i) as usize & 0xFFFF] as u32) << (i * 8)) }
    fn write(&mut self, a: u32, n: u32, v: u32) { (0..n).for_each(|i| self.0[(a + i) as usize & 0xFFFF] = (v >> (i * 8)) as u8) }
    fn pass(&mut self, _: u32) {}
    fn waited(&mut self) -> u32 { 0 }
    fn interrupt(&self) -> Option<(u8, u8)> { None }
    fn acknowledge(&mut self, _: u8) {}
    fn dma(&self) -> Option<usize> { None }
    fn dma_begin(&mut self) {}
    fn dma_done(&mut self, _: usize, _: bool) {}
    fn wait(&mut self) {}
}

/// Every first byte, with every second and enough of the rest: some bytes that mean something, some that don't.
fn all(mut f: impl FnMut(&[u8])) {
    let mut x = 0x1234_5678u32;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x as u8
    };
    for first in 0..=255u8 {
        for second in 0..=255u8 {
            for third in 0..=255u8 {
                // (What the third byte is matters only where there's more to come before the instruction itself.)
                if !(0x80..0xF6).contains(&first) && third % 32 != 0 {
                    continue;
                }
                let mut b = [first, second, third, 0, 0, 0, 0, 0];
                b[3..].iter_mut().for_each(|b| *b = next());
                if third & 1 != 0 {
                    b[4] = 0;
                }
                f(&b);
                // (A register that something's added to has another two bytes before what's to be done with it.)
                if matches!(first, 0xC3 | 0xD3 | 0xE3 | 0xF3) {
                    b[1] = [3, 7][second as usize & 1];
                    b[2] = 0xE0 | second & 0x1C;
                    b[3] = 0xE0 | next() & 0x1C;
                    b[4] = third;
                    f(&b);
                }
            }
        }
    }
}

#[test]
fn the_processor_and_the_disassembler_agree() {
    let mut mem = Flat(vec![0; 0x1_0000]);
    let (mut done, mut undefined) = (0, 0);
    all(|b| {
        if b[0] == 6 && b[1] > 7 || b[0] == 0x17 && b[1] > 3 {
            // (The book doesn't say what these do with a number that's too big.)
            return;
        }
        mem.0[0x1000..0x1008].copy_from_slice(b);
        let i = disasm::disassemble(0x1000, &|a| mem.0[a as usize], &|_| None);
        let mut c = Cpu::default();
        c.r.iter_mut().enumerate().for_each(|(i, r)| *r = 0x4000 + i as u32 * 0x100);
        c.pc = 0x1000;
        c.step(&mut mem);
        let not = i.text.starts_with("db ");
        if not && c.undefined == 0 {
            // There's an instruction there, but with a register or a number that there isn't. The processor does something with
            // it; nobody says what the real one does.
            let by_code = matches!(b[0], 0xC3..=0xC5 | 0xC7 | 0xD3..=0xD5 | 0xD7 | 0xE3..=0xE5 | 0xE7 | 0xF3..=0xF5 | 0xF7);
            let op = if b[0] >= 0xC8 && b[0] & 8 != 0 { b[1] } else { [b[1], b[2]][(b[0] >= 0x88) as usize] };
            assert!(by_code || matches!(op, 0x08..=0x0B | 0x19..=0x5E | 0xE8..=0xEF) || b[0] >= 0xC0, "{b:02X?} does something");
            return;
        }
        assert_eq!(c.undefined != 0, not, "{b:02X?}: {}", i.text);
        done += 1;
        undefined += not as u32;
        let goes = i.target.is_some() || i.is_call || ["ret", "jp", "swi", "halt"].iter().any(|n| i.text.starts_with(n));
        if !not && !goes && !c.mid {
            assert_eq!(c.pc, 0x1000 + i.length(), "{b:02X?}: {}", i.text);
        }
    });
    assert!(done > 1_000_000 && undefined > 1000, "{done} {undefined}");
}

#[test]
fn the_assembler_reads_what_the_disassembler_writes() {
    let at = 0x20_1000;
    let mut texts = std::collections::BTreeMap::new();
    all(|b| {
        let i = disasm::disassemble(at, &|a| b[(a - at) as usize], &|_| None);
        // One of each sort is enough: with these registers, or these numbers.
        texts.entry((b[0], if b[0] >= 0x80 { b[i.bytes.len().min(6) - 1] } else { b[1] & 0xF1 }, i.length(), i.text.split_whitespace().next().unwrap().to_string())).or_insert(i);
    });
    let mut bad = vec![];
    let n = texts.len();
    for i in texts.into_values().filter(|i| !i.text.starts_with("db ")) {
        match asm::assemble(&i.text, Some(at), &Nothing) {
            Err(e) => bad.push(format!("{:02X?} {}: {e}", i.bytes, i.text)),
            Ok(p) => {
                // It can be put another way that's no longer: but it has to mean the same.
                let made = &p.sections[0].data;
                let again = disasm::disassemble(at, &|a| made.get((a - at) as usize).copied().unwrap_or(0), &|_| None);
                // (To jump to an address in brackets is only to jump to it.)
                let plain = |t: &str| { let t = t.replace("+0)", ")"); if t.starts_with("jp ") || t.starts_with("call ") { t.replace(['(', ')'], "") } else { t } };
                if made.len() > i.bytes.len() || again.length() as usize != made.len() || plain(&again.text) != plain(&i.text) {
                    bad.push(format!("{:02X?} {}: {made:02X?} {}", i.bytes, i.text, again.text));
                }
            }
        }
    }
    assert!(n > 20_000, "{n}");
    assert!(bad.is_empty(), "{} of {n} wrong:\n{}", bad.len(), bad.iter().step_by(bad.len() / 60 + 1).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn a_stack_is_a_stack() {
    let mut mem = Flat(vec![0; 0x1_0000]);
    mem.0[0x1000..0x1004].copy_from_slice(&[0x38, 0x59, 0x28, 0x4A]);
    let mut c = Cpu::default();
    (c.pc, c.r[SP], c.r[0]) = (0x1000, 0x5000, 0x1234_5678);
    (0..4).for_each(|_| c.step(&mut mem));
    assert_eq!((c.r[SP], c.r[1], c.r[2] & 0xFFFF), (0x5000, 0x1234_5678, 0x5678));
}
