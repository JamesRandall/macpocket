//! The TLCS-900/H's instructions as text that the assembler understands.

use crate::cpu::short;
use crate::isa::{control_name, register_name, ALU, CARRY, CC, MULDIV, SHIFTS};

pub struct Instruction {
    pub bytes: Vec<u8>,
    pub text: String,
    /// Where it goes, if it's a jump or a call to somewhere that can be told.
    pub target: Option<u32>,
    /// What it uses, and how many bytes of it, if it says the address outright.
    pub address: Option<(u32, u32)>,
    pub is_call: bool,
}
impl Instruction {
    pub fn length(&self) -> u32 {
        self.bytes.len() as u32
    }
}

struct Reader<'a> {
    peek: &'a dyn Fn(u32) -> u8,
    name: &'a dyn Fn(u32) -> Option<String>,
    pc: u32,
    bytes: Vec<u8>,
    target: Option<u32>,
    address: Option<(u32, u32)>,
    is_call: bool,
}

/// Somewhere in memory: as text, and what its address is if that's known.
struct Mem {
    text: String,
    at: Option<u32>,
}

/// Comes before how far a register goes, until it's known whether that has to be said.
const STEP: char = '\u{1}';

/// A number, as this shows them.
pub fn number(v: u32) -> String {
    if v < 10 { v.to_string() } else { format!("${v:x}") }
}
fn offset(d: i32) -> String {
    if d < 0 { format!("-{}", number(d.unsigned_abs())) } else { format!("+{}", number(d as u32)) }
}

impl Reader<'_> {
    fn byte(&mut self) -> u8 {
        let v = (self.peek)(self.pc + self.bytes.len() as u32 & 0xFF_FFFF);
        self.bytes.push(v);
        v
    }
    fn take(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |v, i| v | (self.byte() as u32) << (i * 8))
    }
    fn immediate(&mut self, n: u32) -> String {
        number(self.take(n))
    }
    fn here(&self) -> u32 {
        self.pc + self.bytes.len() as u32
    }
    fn place(&self, a: u32) -> String {
        (self.name)(a).unwrap_or_else(|| format!("${a:x}"))
    }
    fn go(&mut self, a: u32) -> String {
        let a = a & 0xFF_FFFF;
        self.target = Some(a);
        self.place(a)
    }
    fn near(&mut self, n: u32) -> String {
        let d = if n == 1 { self.byte() as i8 as u32 } else { self.take(2) as i16 as u32 };
        self.go(self.here().wrapping_add(d))
    }

    fn memory(&mut self, op: u8) -> Option<Mem> {
        let mem = |text: String| Some(Mem { text, at: None });
        if op & 0x40 == 0 {
            let r = register_name(short(op & 7, 4), 4)?;
            return if op & 8 == 0 { mem(format!("({r})")) } else { let d = self.byte() as i8 as i32; mem(format!("({r}{})", offset(d))) };
        }
        match op & 7 {
            n @ 0..=2 => {
                let a = self.take(n as u32 + 1);
                Some(Mem { text: format!("({})", self.place(a)), at: Some(a) })
            }
            3 => {
                let r = self.byte();
                match r & 3 {
                    0 => mem(format!("({})", register_name(r, 4)?)),
                    1 => {
                        let d = self.take(2) as i16 as i32;
                        mem(format!("({}{})", register_name(r & 0xFC, 4)?, offset(d)))
                    }
                    3 if r == 0x13 => {
                        let d = self.take(2) as i16 as u32;
                        let a = self.here().wrapping_add(d) & 0xFF_FFFF;
                        Some(Mem { text: format!("(pc:{})", self.place(a)), at: Some(a) })
                    }
                    3 if r & !4 == 3 => {
                        let (base, i) = (self.byte(), self.byte());
                        mem(format!("({}+{})", register_name(base, 4)?, register_name(i, if r == 3 { 1 } else { 2 })?))
                    }
                    _ => None,
                }
            }
            n @ (4 | 5) => {
                let r = self.byte();
                let by = match r & 3 { 0 => 1, 1 => 2, 2 => 4, _ => return None };
                let r = register_name(r & 0xFC, 4)?;
                mem(if n == 4 { format!("(-{r}{STEP}{by})") } else { format!("({r}+{STEP}{by})") })
            }
            _ => None,
        }
    }

    fn whole(&mut self) -> Option<String> {
        let op = self.byte();
        let r = |n: u32| register_name(short(op, n), n).unwrap();
        Some(match op {
            0x00 => "nop".into(),
            0x02 => "push    sr".into(),
            0x03 => "pop     sr".into(),
            0x05 => "halt".into(),
            0x06 => match self.byte() {
                7 => "di".into(),
                n @ 0..=6 => format!("ei      {n}"),
                _ => return None,
            },
            0x07 => "reti".into(),
            0x08 | 0x0A => {
                let n = if op == 8 { 1 } else { 2 };
                let a = self.byte() as u32;
                self.address = Some((a, n));
                let v = self.immediate(n);
                format!("{}({}),{v}", if n == 1 { "ld      " } else { "ldw     " }, self.place(a))
            }
            0x09 => format!("push    {}", self.immediate(1)),
            0x0B => format!("pushw   {}", self.immediate(2)),
            0x0C => "incf".into(),
            0x0D => "decf".into(),
            0x0E => "ret".into(),
            0x0F => format!("retd    {}", offset(self.take(2) as i16 as i32).trim_start_matches('+')),
            0x10..=0x13 => ["rcf", "scf", "ccf", "zcf"][op as usize & 3].into(),
            0x14 => "push    a".into(),
            0x15 => "pop     a".into(),
            0x16 => "ex      f,f'".into(),
            0x17 => match self.byte() { n @ 0..=3 => format!("ldf     {n}"), _ => return None },
            0x18 => "push    f".into(),
            0x19 => "pop     f".into(),
            0x1A | 0x1B => {
                let a = self.take(op as u32 - 0x18);
                format!("jp      {}", self.go(a))
            }
            0x1C | 0x1D => {
                self.is_call = true;
                let a = self.take(op as u32 - 0x1A);
                format!("call    {}", self.go(a))
            }
            0x1E => {
                self.is_call = true;
                format!("calr    {}", self.near(2))
            }
            0x20..=0x27 => format!("ld      {},{}", r(1), self.immediate(1)),
            0x28..=0x2F => format!("push    {}", r(2)),
            0x30..=0x37 => format!("ld      {},{}", r(2), self.immediate(2)),
            0x38..=0x3F => format!("push    {}", r(4)),
            0x40..=0x47 => {
                let v = self.take(4);
                // (An address, more often than not.)
                format!("ld      {},{}", r(4), if v > 0xFF { self.place(v) } else { number(v) })
            }
            0x48..=0x4F => format!("pop     {}", r(2)),
            0x58..=0x5F => format!("pop     {}", r(4)),
            0x60..=0x7F => {
                let to = self.near(if op < 0x70 { 1 } else { 2 });
                let cc = if op & 15 == 8 { String::new() } else { format!("{},", CC[op as usize & 15]) };
                format!("{}{cc}{to}", if op < 0x70 { "jr      " } else { "jrl     " })
            }
            0xF8.. => {
                self.is_call = true;
                format!("swi     {}", op & 7)
            }
            0xF7 => {
                let l: [u8; 5] = std::array::from_fn(|_| self.byte());
                if (l[0], l[2], l[4]) != (0, 0, 0) {
                    return None;
                }
                self.address = Some((l[1] as u32, 1));
                format!("ldx     ({}),{}", self.place(l[1] as u32), number(l[3] as u32))
            }
            0xC7 | 0xD7 | 0xE7 => {
                let code = self.byte();
                let n = 1 << (op >> 4 & 3);
                let name = register_name(code, n)?;
                self.register(code, n, &name)?
            }
            0xC8..=0xEF if op & 8 != 0 => {
                let n = 1 << (op >> 4 & 3);
                self.register(short(op, n), n, &register_name(short(op, n), n)?)?
            }
            0x80..=0xF5 => {
                let m = self.memory(op)?;
                let (text, n) = if op & 0x30 == 0x30 { self.destination(op, &m)? } else { let n = 1 << (op >> 4 & 3); (self.source(op, &m, n)?, n) };
                // (How far it goes is only said if it isn't by the size of what's there.)
                let text = if text.contains(STEP) { text.replace(&format!("{STEP}{n}"), "").replace(STEP, ":") } else { text };
                self.address = m.at.filter(|_| n > 0).map(|a| (a, n));
                text
            }
            _ => return None,
        })
    }

    fn register(&mut self, code: u8, n: u32, r: &str) -> Option<String> {
        let op = self.byte();
        let other = || register_name(short(op, n), n).unwrap();
        // Something twice as big, that this is part of.
        let pair = |c: u8| register_name(if n == 1 { c & !1 } else { c & !3 }, n * 2);
        let odd = |c: u8| n > 1 || c & 1 == 0;
        Some(match op {
            0x03 => format!("ld      {r},{}", self.immediate(n)),
            0x04 => format!("push    {r}"),
            0x05 => format!("pop     {r}"),
            0x06 if n < 4 => format!("cpl     {r}"),
            0x07 if n < 4 => format!("neg     {r}"),
            0x08..=0x0B if n < 4 && odd(code) => format!("{:<8}{},{}", MULDIV[op as usize & 3], pair(code)?, self.immediate(n)),
            0x0C if n == 4 => format!("link    {r},{}", offset(self.take(2) as i16 as i32).trim_start_matches('+')),
            0x0D if n == 4 => format!("unlk    {r}"),
            0x0E if n == 2 => format!("bs1f    a,{r}"),
            0x0F if n == 2 => format!("bs1b    a,{r}"),
            0x10 if n == 1 => format!("daa     {r}"),
            0x12 if n > 1 => format!("extz    {r}"),
            0x13 if n > 1 => format!("exts    {r}"),
            0x14 if n > 1 => format!("paa     {r}"),
            0x16 if n == 2 => format!("mirr    {r}"),
            0x19 if n == 2 => format!("mula    {}", pair(code)?),
            0x1C if n < 4 => format!("djnz    {r},{}", self.near(1)),
            0x20..=0x24 if n < 4 => format!("{:<8}{},{r}", CARRY[op as usize & 7], self.bit(n)?),
            0x28..=0x2C if n < 4 => format!("{:<8}a,{r}", CARRY[op as usize & 7]),
            0x2E => format!("ldc     {},{r}", { let c = self.byte(); control_name(c, n)? }),
            0x2F => format!("ldc     {r},{}", { let c = self.byte(); control_name(c, n)? }),
            0x30..=0x34 if n < 4 => format!("{:<8}{},{r}", ["res", "set", "chg", "bit", "tset"][op as usize & 7], self.bit(n)?),
            0x38..=0x3A | 0x3C..=0x3E if n == 2 => {
                let by = 1u32 << (op & 3);
                let whole = self.take(2) + by;
                if !whole.is_power_of_two() || whole < 2 * by {
                    return None;
                }
                format!("{}{by}   {},{r}", if op & 4 == 0 { "minc" } else { "mdec" }, number(whole))
            }
            0x40..=0x5F if n < 4 => {
                let c = if n == 1 { short(op, 1) } else { short(op, 4) };
                if n == 1 && op & 1 == 0 {
                    return None;
                }
                format!("{:<8}{},{r}", MULDIV[op as usize >> 3 & 3], pair(c)?)
            }
            0x60..=0x6F => format!("{:<8}{},{r}", if op & 8 == 0 { "inc" } else { "dec" }, (op - 1 & 7) + 1),
            0x70..=0x7F if n < 4 => format!("scc     {},{r}", CC[op as usize & 15]),
            0x88..=0x8F => format!("ld      {},{r}", other()),
            0x98..=0x9F => format!("ld      {r},{}", other()),
            0xA8..=0xAF => format!("ld      {r},{}", op & 7),
            0xB8..=0xBF if n < 4 => format!("ex      {},{r}", other()),
            0xC8..=0xCF => {
                let v = self.immediate(n);
                format!("{:<8}{r},{v}", ALU[op as usize & 7])
            }
            0xD8..=0xDF if n < 4 => format!("cp      {r},{}", op & 7),
            0x80..=0xF7 if op & 8 == 0 => format!("{:<8}{},{r}", ALU[op as usize >> 4 & 7], other()),
            0xE8..=0xEF => {
                let k = self.byte();
                if k > 15 {
                    return None;
                }
                format!("{:<8}{},{r}", SHIFTS[op as usize & 7], if k == 0 { 16 } else { k })
            }
            0xF8..=0xFF => format!("{:<8}a,{r}", SHIFTS[op as usize & 7]),
            _ => return None,
        })
    }
    fn bit(&mut self, n: u32) -> Option<u8> {
        Some(self.byte()).filter(|b| (*b as u32) < n * 8)
    }

    fn source(&mut self, first: u8, m: &Mem, n: u32) -> Option<String> {
        let op = self.byte();
        let m = &m.text;
        let other = || register_name(short(op, n), n).unwrap();
        let w = if n == 2 { "w" } else { "" };
        let sized = |s: &str| format!("{:<8}", format!("{s}{w}"));
        Some(match op {
            0x04 if n < 4 => format!("{}{m}", sized("push")),
            0x06 if n == 1 => format!("rld     a,{m}"),
            0x07 if n == 1 => format!("rrd     a,{m}"),
            0x10..=0x13 if n < 4 && matches!(first & 0xF, 3 | 5) && first < 0xA0 => {
                let s = if op & 2 == 0 { '+' } else { '-' };
                let (d, f) = if first & 7 == 3 { ("xde", "xhl") } else { ("xix", "xiy") };
                format!("{}({d}{s}),({f}{s})", sized(["ldi", "ldir", "ldd", "lddr"][op as usize & 3]))
            }
            0x14..=0x17 if n < 4 && first & 0x4F < 8 => format!("{}{},{}{})", sized(["cpi", "cpir", "cpd", "cpdr"][op as usize & 3]), if n == 1 { "a" } else { "wa" }, m.trim_end_matches(')'), if op & 2 == 0 { '+' } else { '-' }),
            0x19 if n < 4 => {
                let a = self.take(2);
                format!("{}({}),{m}", sized("ld"), self.place(a))
            }
            0x20..=0x27 => format!("ld      {},{m}", other()),
            0x30..=0x37 if n < 4 => format!("ex      {m},{}", other()),
            0x38..=0x3F if n < 4 => {
                let v = self.immediate(n);
                format!("{}{m},{v}", sized(ALU[op as usize & 7]))
            }
            0x40..=0x5F if n < 4 => {
                if n == 1 && op & 1 == 0 {
                    return None;
                }
                let c = if n == 1 { short(op, 1) } else { short(op, 4) };
                format!("{:<8}{},{m}", MULDIV[op as usize >> 3 & 3], register_name(c, n * 2)?)
            }
            0x60..=0x6F if n < 4 => format!("{}{},{m}", sized(if op & 8 == 0 { "inc" } else { "dec" }), (op - 1 & 7) + 1),
            0x78..=0x7F if n < 4 => format!("{}{m}", sized(SHIFTS[op as usize & 7])),
            0x80.. => {
                let name = ALU[op as usize >> 4 & 7];
                if op & 8 == 0 { format!("{name:<8}{},{m}", other()) } else { format!("{name:<8}{m},{}", other()) }
            }
            _ => return None,
        })
    }

    /// And how many bytes it uses there: none, if it's only the address.
    fn destination(&mut self, first: u8, m: &Mem) -> Option<(String, u32)> {
        let op = self.byte();
        let t = &m.text;
        let cc = |op: u8| if op & 15 == 8 { String::new() } else { format!("{},", CC[op as usize & 15]) };
        Some(match op {
            0x00 => (format!("ld      {t},{}", self.immediate(1)), 1),
            0x02 => (format!("ldw     {t},{}", self.immediate(2)), 2),
            0x04 => (format!("pop     {t}"), 1),
            0x06 => (format!("popw    {t}"), 2),
            0x14 | 0x16 => {
                let a = self.take(2);
                let n = if op == 0x14 { 1 } else { 2 };
                (format!("{}{t},({})", if n == 1 { "ld      " } else { "ldw     " }, self.place(a)), n)
            }
            0x20..=0x27 | 0x30..=0x37 => {
                let n = if op < 0x30 { 2 } else { 4 };
                (format!("lda     {},{t}", register_name(short(op, n), n)?), 0)
            }
            0x28..=0x2C => (format!("{:<8}a,{t}", CARRY[op as usize & 7]), 1),
            0x40..=0x47 | 0x50..=0x57 | 0x60..=0x67 => {
                let n = 1 << (op >> 4 & 3);
                (format!("ld      {t},{}", register_name(short(op, n), n)?), n)
            }
            0x80..=0xCF => {
                let k = (op - 0x80 >> 3) as usize;
                (format!("{:<8}{},{t}", if k < 5 { CARRY[k] } else { ["tset", "res", "set", "chg", "bit"][k - 5] }, op & 7), 1)
            }
            0xD0..=0xDF => {
                self.target = m.at;
                (format!("jp      {}{t}", cc(op)), 0)
            }
            0xE0..=0xEF => {
                self.target = m.at;
                self.is_call = true;
                (format!("call    {}{t}", cc(op)), 0)
            }
            0xF0..=0xFF if first == 0xB0 => (format!("ret     {}", CC[op as usize & 15]), 0),
            _ => return None,
        })
    }
}

/// The instruction at an address. What isn't one is a byte of data.
pub fn disassemble(pc: u32, peek: &dyn Fn(u32) -> u8, name: &dyn Fn(u32) -> Option<String>) -> Instruction {
    let mut r = Reader { peek, name, pc, bytes: vec![], target: None, address: None, is_call: false };
    match r.whole() {
        Some(text) => Instruction { bytes: r.bytes, text, target: r.target, address: r.address, is_call: r.is_call },
        None => {
            let b = peek(pc & 0xFF_FFFF);
            Instruction { bytes: vec![b], text: format!("db      ${b:02x}"), target: None, address: None, is_call: false }
        }
    }
}
