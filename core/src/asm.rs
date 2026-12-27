//! An assembler for the TLCS-900/H, in the manner of Toshiba's: macros,
//! sections, conditions, local labels, and jumps that find their own size.
//! Anything between Z80 and ENDZ80 is for the sound processor.

use crate::cpu::short;
use crate::expr::Scope;
use crate::isa::{self, ALU, CARRY, SHIFTS};
use crate::z80asm;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Kind {
    #[default]
    Code,
    Data,
    Bss,
}
#[derive(Clone, Debug, Default)]
pub struct Section {
    pub name: String,
    pub kind: Kind,
    pub data: Vec<u8>,
    /// Beyond the data, for BSS.
    pub size: u32,
    /// Where it has to be, if it's been told.
    pub org: Option<u32>,
    /// Where it is.
    pub base: u32,
}
#[derive(Clone, Debug)]
pub struct Line {
    pub address: u32,
    pub bytes: Vec<u8>,
    pub file: usize,
    pub line: u32,
    pub source: String,
}
#[derive(Clone, Debug, Default)]
pub struct Program {
    pub sections: Vec<Section>,
    pub lines: Vec<Line>,
    /// Names, what they are, and whether that's a place rather than a number.
    pub labels: Vec<(String, u32, bool)>,
    pub files: Vec<String>,
    /// Lines of the Z80's, by where they'll be in its memory: address, length, file and line.
    pub sound: Vec<(u32, u32, usize, u32)>,
    /// What the cartridge's header should say.
    pub title: String,
    pub grey: bool,
}
/// Where the main processor sees the Z80's memory, and where things go that aren't told.
pub const SOUND: u32 = 0x7000;
const ROM: u32 = 0x20_0000;
const RAM: u32 = 0x4000;
/// A cartridge's header.
const HEADER: u32 = 0x40;

impl Program {
    /// The cartridge it makes. Without a header, it's given one.
    pub fn rom(&self) -> Res<Vec<u8>> {
        let mut out = vec![];
        for s in self.sections.iter().filter(|s| !s.data.is_empty()) {
            let at = match s.base >> 21 {
                1 => s.base - ROM,
                4 => s.base - 0x80_0000 + 0x20_0000,
                _ if s.data.iter().all(|b| *b == 0) => continue,
                _ => return Err(format!("There can’t be anything at ${:X}: a cartridge is from $200000 to $3FFFFF. (What’s in memory to begin with has to be copied there.)", s.base)),
            } as usize;
            let end = at + s.data.len();
            if end > 4 << 20 {
                return Err("It’s too big for a cartridge.".into());
            }
            if out.len() < end {
                out.resize(end, 0xFF);
            }
            out[at..end].copy_from_slice(&s.data);
        }
        if out.is_empty() {
            return Err("There’s nothing in it.".into());
        }
        if !self.whole() {
            let start = self.labels.iter().find(|l| l.0.eq_ignore_ascii_case("start")).map_or(ROM + HEADER, |l| l.1);
            let mut h = [0u8; HEADER as usize];
            h[..28].copy_from_slice(b"MADE WITH MACPOCKET         ");
            h[28..32].copy_from_slice(&start.to_le_bytes());
            h[0x23] = if self.grey { 0 } else { 0x10 };
            h[0x24..0x30].fill(b' ');
            for (o, c) in h[0x24..0x30].iter_mut().zip(self.title.bytes()) {
                *o = c;
            }
            out[..HEADER as usize].copy_from_slice(&h);
        }
        Ok(out)
    }
    /// Whether it says what's at the very start of the cartridge.
    fn whole(&self) -> bool {
        self.sections.iter().any(|s| s.org == Some(ROM) && s.data.len() >= HEADER as usize)
    }
    /// Gives every section that hasn't been told where to be somewhere: one after another, on the cartridge or in memory.
    fn settle(&self) -> Vec<u32> {
        let (mut rom, mut ram) = (if self.whole() { ROM } else { ROM + HEADER }, RAM);
        self.sections.iter().map(|s| {
            let size = (s.data.len() as u32).max(s.size) + 1 & !1;
            let at = s.org.unwrap_or(if s.kind == Kind::Bss { ram } else { rom });
            if (RAM..0x7000).contains(&at) { ram = at + size } else if at >= ROM { rom = at + size }
            at
        }).collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Val {
    v: i64,
    /// It's somewhere, and not just a number.
    place: bool,
    unknown: bool,
}

/// Somewhere in memory.
#[derive(Clone, Debug)]
enum Mem {
    /// A register, and how far from it.
    By(u8, String),
    Index(u8, u8, u32),
    /// A register that's moved first, or after: by so much, or as much as is being used.
    Before(u8, Option<u32>),
    After(u8, Option<u32>),
    At(String, Option<u32>),
    Relative(String),
}
#[derive(Clone, Debug)]
struct Operand {
    text: String,
    reg: Option<(u8, u32)>,
    mem: Option<Mem>,
}

/// A line, and where it's from.
#[derive(Clone)]
struct Src {
    file: usize,
    line: u32,
    text: Rc<str>,
}

struct Macro {
    body: Vec<Src>,
}

struct Asm<'a> {
    scope: &'a dyn Scope,
    p: Program,
    current: usize,
    old: HashMap<String, Val>,
    new: HashMap<String, Val>,
    /// Which of those can't be changed.
    sets: HashSet<String>,
    order: Vec<String>,
    global: String,
    macros: HashMap<String, Rc<Macro>>,
    cache: HashMap<PathBuf, Vec<Src>>,
    expansions: u32,
    rs: i64,
    /// How long each thing that can be of more than one length has had to be, by their number in order.
    lengths: HashMap<u32, u8>,
    /// How many instructions there have been, and how many lengths this one's chosen.
    statements: u32,
    choices: u32,
    /// Where each section was, the last time through.
    bases: Vec<u32>,
    last: bool,
    /// Names for registers.
    aliases: HashMap<String, String>,
    code: Vec<u8>,
    depth: u32,
    stop: bool,
    /// Leaving a macro early.
    leave: bool,
    /// Rows of dots waiting to be tiles, and how many it takes.
    rows: Vec<Vec<u8>>,
    tall: usize,
    grew: bool,
    /// The address of the statement being assembled.
    here: Val,
    lines_left: u32,
}

type Res<T> = Result<T, String>;

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '@' | '$')
}

/// Follows quotes along a line. (The mark in F' and WA' isn't one.)
#[derive(Default)]
struct Quotes {
    open: Option<char>,
    before: Option<char>,
}
impl Quotes {
    /// Whether this character's plain, and not in quotes.
    fn plain(&mut self, c: char) -> bool {
        let was = self.before.replace(c);
        match self.open {
            Some(q) => {
                if q == c {
                    self.open = None;
                }
                false
            }
            None if c == '"' || c == '\'' && !was.is_some_and(|w| w.is_ascii_alphanumeric()) => {
                self.open = Some(c);
                false
            }
            None => true,
        }
    }
}

/// Cuts at commas that aren't inside anything.
fn split(s: &str) -> Vec<String> {
    let mut out = vec![];
    let (mut depth, mut quotes, mut from) = (0, Quotes::default(), 0);
    for (i, c) in s.char_indices() {
        if !quotes.plain(c) {
            continue;
        }
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(s[from..i].trim().to_string());
                from = i + 1;
            }
            _ => {}
        }
    }
    let t = s[from..].trim();
    if !t.is_empty() || !out.is_empty() {
        out.push(t.to_string());
    }
    out
}
/// Whether a bracket at the start is closed only at the end.
fn enclosed(s: &str) -> bool {
    let (mut depth, mut quotes) = (0, Quotes::default());
    for (i, c) in s.char_indices() {
        if !quotes.plain(c) {
            continue;
        }
        match c { '(' => depth += 1, ')' => depth -= 1, _ => {} }
        if depth == 0 {
            return i > 0 && i == s.len() - 1;
        }
    }
    false
}

/// A code that fits in an instruction's first byte.
fn small(code: u8, bytes: u32) -> Option<u8> {
    (0..8).find(|n| short(*n, bytes) == code)
}
fn size_bits(n: u32) -> u8 {
    (n.trailing_zeros() as u8) << 4
}

fn memory(s: &str) -> Res<Mem> {
    let s = s.trim();
    let wide = |s: &str| isa::register(s.trim()).filter(|r| r.1 == 4).map(|r| r.0);
    // How long an address is to be, or how far a register goes.
    let (s, tail) = match s.rsplit_once(':') {
        Some((a, n)) if n.trim().chars().all(|c| c.is_ascii_digit()) => (a.trim(), Some(n.trim().parse::<u32>().map_err(|_| "That number’s too big.")?)),
        _ => (s, None),
    };
    let by = |n: Option<u32>| match n { None | Some(1 | 2 | 4) => Ok(n), _ => Err("A register can go by 1, 2 or 4.".to_string()) };
    if let Some(r) = s.strip_prefix('-').and_then(wide) {
        return Ok(Mem::Before(r, by(tail)?));
    }
    if let Some(r) = s.strip_suffix('+').and_then(wide) {
        return Ok(Mem::After(r, by(tail)?));
    }
    if let Some((a, b)) = s.split_once(':').filter(|x| x.0.trim().eq_ignore_ascii_case("pc")) {
        let _ = a;
        return Ok(Mem::Relative(b.trim().into()));
    }
    let end = s.find(|c: char| !(c.is_ascii_alphanumeric() || c == '\'')).unwrap_or(s.len());
    if let Some(r) = wide(&s[..end]) {
        let rest = s[end..].trim();
        if rest.is_empty() {
            return Ok(Mem::By(r, "0".into()));
        }
        if let Some(i) = rest.strip_prefix('+').and_then(|i| isa::register(i.trim())) {
            return if i.1 == 4 { Err("What’s added to a register has to be a byte or a word.".into()) } else { Ok(Mem::Index(r, i.0, i.1)) };
        }
        if rest.starts_with(['+', '-']) {
            return Ok(Mem::By(r, format!("0{rest}")));
        }
        return Err(format!("“({s})” isn’t somewhere in memory."));
    }
    if isa::register(s).is_some() {
        return Err(format!("“({s})” needs a whole register, like (xhl)."));
    }
    if !matches!(tail, None | Some(8 | 16 | 24)) {
        return Err("An address can be of 8, 16 or 24 bits.".into());
    }
    Ok(Mem::At(s.into(), tail))
}

fn operand(s: &str) -> Res<Operand> {
    let s = s.trim();
    if s.is_empty() {
        return Err("There’s an operand missing.".into());
    }
    let s = s.strip_prefix('#').unwrap_or(s);
    let mem = if s.starts_with('(') && enclosed(s) { Some(memory(&s[1..s.len() - 1])?) } else { None };
    Ok(Operand { text: s.into(), reg: isa::register(s), mem })
}

impl Asm<'_> {
    // MARK: Expressions

    fn eval(&self, s: &str) -> Res<Val> {
        let c: Vec<char> = s.chars().collect();
        let mut at = 0;
        let v = self.binary(&c, &mut at, 0)?;
        skip(&c, &mut at);
        if at < c.len() {
            return Err(format!("“{}” doesn’t make sense.", s.trim()));
        }
        Ok(v)
    }
    /// A plain number that has to be known now.
    fn number(&self, s: &str) -> Res<i64> {
        let v = self.eval(s)?;
        if v.unknown && self.last {
            return Err(format!("“{s}” isn’t known here."));
        }
        Ok(v.v)
    }

    fn binary(&self, c: &[char], at: &mut usize, min: u8) -> Res<Val> {
        let mut a = self.unary(c, at)?;
        loop {
            skip(c, at);
            let two: String = c[*at..(*at + 2).min(c.len())].iter().collect();
            let (op, p): (&str, u8) = match two.as_str() {
                "||" => ("||", 1),
                "&&" => ("&&", 2),
                "==" => ("=", 5),
                "<>" | "!=" => ("!=", 5),
                "<=" => ("<=", 6),
                ">=" => (">=", 6),
                "<<" => ("<<", 9),
                ">>" => (">>", 9),
                "//" => ("%", 8),
                _ => match c.get(*at) {
                    Some('=') => ("=", 5),
                    Some('<') => ("<", 6),
                    Some('>') => (">", 6),
                    Some('+') => ("+", 7),
                    Some('-') => ("-", 7),
                    Some('*') => ("*", 8),
                    Some('/') => ("/", 8),
                    Some('%') => ("%", 8),
                    Some('&') => ("&", 10),
                    Some('|' | '!') => ("|", 10),
                    Some('^') => ("^", 10),
                    _ => return Ok(a),
                },
            };
            if p <= min {
                return Ok(a);
            }
            *at += if two.starts_with(op) || op.len() == 2 || matches!(two.as_str(), "==" | "//") { if op.len() == 2 || matches!(two.as_str(), "==" | "//") { 2 } else { 1 } } else { 1 };
            let b = self.binary(c, at, p)?;
            let truth = |b: bool| if b { -1 } else { 0 };
            let unknown = a.unknown || b.unknown;
            let place = match op { "+" => a.place || b.place, "-" => a.place && !b.place, _ => false };
            let (x, y) = (a.v, b.v);
            let v = match op {
                "||" => truth(x != 0 || y != 0),
                "&&" => truth(x != 0 && y != 0),
                "=" => truth(x == y),
                "!=" => truth(x != y),
                "<=" => truth(x <= y),
                ">=" => truth(x >= y),
                "<" => truth(x < y),
                ">" => truth(x > y),
                "<<" => x.wrapping_shl(y as u32 & 63),
                ">>" => ((x as u32) >> (y as u32 & 31)) as i64,
                "+" => x.wrapping_add(y),
                "-" => x.wrapping_sub(y),
                "*" => x.wrapping_mul(y),
                "/" | "%" if y == 0 => {
                    if unknown { 0 } else { return Err("That divides by zero.".into()) }
                }
                "/" => x / y,
                "%" => x % y,
                "&" => x & y,
                "|" => x | y,
                _ => x ^ y,
            };
            a = Val { v, place, unknown };
        }
    }

    fn unary(&self, c: &[char], at: &mut usize) -> Res<Val> {
        skip(c, at);
        let Some(&k) = c.get(*at) else { return Err("There’s something missing.".into()) };
        let plain = |v: i64| Ok(Val { v, ..Default::default() });
        let digits = |at: &mut usize, radix: u32| -> Res<Val> {
            let from = *at;
            let mut v: i64 = 0;
            while let Some(d) = c.get(*at).and_then(|c| if *c == '_' { Some(99) } else { c.to_digit(radix) }) {
                if d != 99 {
                    v = v.wrapping_mul(radix as i64).wrapping_add(d as i64);
                }
                *at += 1;
            }
            if *at == from { Err("There’s a number missing.".into()) } else { Ok(Val { v, ..Default::default() }) }
        };
        match k {
            '-' | '~' | '+' => {
                *at += 1;
                let v = self.unary(c, at)?;
                plain(match k {
                    '-' => -v.v,
                    '~' => !v.v,
                    _ => v.v,
                }).map(|r| Val { unknown: v.unknown, place: k == '+' && v.place, ..r })
            }
            '(' => {
                *at += 1;
                let v = self.binary(c, at, 0)?;
                skip(c, at);
                if c.get(*at) != Some(&')') {
                    return Err("There’s a “)” missing.".into());
                }
                *at += 1;
                Ok(v)
            }
            '$' if c.get(*at + 1).is_some_and(|c| c.is_ascii_hexdigit()) => {
                *at += 1;
                digits(at, 16)
            }
            '%' => {
                *at += 1;
                digits(at, 2)
            }
            '*' | '$' => {
                *at += 1;
                Ok(self.here)
            }
            '\'' | '"' => {
                *at += 1;
                let mut v = 0;
                while let Some(&x) = c.get(*at) {
                    *at += 1;
                    if x == k {
                        return plain(v);
                    }
                    v = v << 8 | x as i64 & 0xFF;
                }
                Err("There’s a quote missing.".into())
            }
            '0' if matches!(c.get(*at + 1), Some('x' | 'X')) => {
                *at += 2;
                digits(at, 16)
            }
            _ if k.is_ascii_digit() => {
                // (`1$` is a local label.)
                let end = (*at..c.len()).find(|i| !c[*i].is_ascii_digit()).unwrap_or(c.len());
                if c.get(end) == Some(&'$') {
                    let n: String = c[*at..=end].iter().collect();
                    *at = end + 1;
                    return self.label(&n);
                }
                // (0FFh is Toshiba's way of putting it, and 101b.)
                let stop = (*at..c.len()).find(|i| !c[*i].is_ascii_alphanumeric()).unwrap_or(c.len());
                for (mark, radix) in [('h', 16), ('b', 2)] {
                    if c[stop - 1].eq_ignore_ascii_case(&mark) && stop - 1 > *at && c[*at..stop - 1].iter().all(|c| c.is_digit(radix)) {
                        let v = digits(at, radix);
                        *at = stop;
                        return v;
                    }
                }
                digits(at, 10)
            }
            _ if is_name(k) => {
                let from = *at;
                while c.get(*at).is_some_and(|c| is_name(*c)) {
                    *at += 1;
                }
                let n: String = c[from..*at].iter().collect();
                self.label(&n)
            }
            _ => Err(format!("Didn’t expect “{k}”.")),
        }
    }

    fn full(&self, n: &str) -> String {
        if n.starts_with('.') || n.ends_with('$') { format!("{}{n}", self.global) } else { n.into() }
    }
    fn label(&self, n: &str) -> Res<Val> {
        let f = self.full(n);
        if let Some(v) = self.new.get(&f).or_else(|| self.old.get(&f)) {
            return Ok(*v);
        }
        if n.eq_ignore_ascii_case("__rs") {
            return Ok(Val { v: self.rs, ..Default::default() });
        }
        if let Some(v) = self.scope.name(n) {
            return Ok(Val { v, ..Default::default() });
        }
        if self.last {
            return Err(format!("There’s nothing called “{n}”."));
        }
        Ok(Val { unknown: true, ..Default::default() })
    }
    fn define(&mut self, name: &str, v: Val, set: bool) -> Res<()> {
        let f = self.full(name);
        if let Some(was) = self.new.get(&f) {
            if !(set && self.sets.contains(&f)) && *was != v {
                return Err(format!("“{name}” is already something else."));
            }
        } else {
            self.order.push(f.clone());
        }
        if set {
            self.sets.insert(f.clone());
        }
        self.new.insert(f, v);
        Ok(())
    }

    // MARK: Putting out code

    fn section(&mut self) -> &mut Section {
        &mut self.p.sections[self.current]
    }
    fn offset(&self) -> u32 {
        let s = &self.p.sections[self.current];
        if s.kind == Kind::Bss { s.size } else { s.data.len() as u32 }
    }
    fn position(&self) -> Val {
        let s = &self.p.sections[self.current];
        Val { v: s.base as i64 + self.offset() as i64, place: true, unknown: false }
    }
    fn space(&mut self, n: u32, fill: u8) -> Res<()> {
        if n > 8 << 20 || self.offset() + n > 8 << 20 {
            return Err("That’s far too big.".into());
        }
        let s = self.section();
        if s.kind == Kind::Bss { s.size += n } else { s.data.resize(s.data.len() + n as usize, fill) }
        Ok(())
    }
    fn bytes(&mut self, b: &[u8]) -> Res<()> {
        let s = self.section();
        if s.kind == Kind::Bss {
            if b.iter().any(|b| *b != 0) {
                return Err("There can’t be anything in a BSS section but space.".into());
            }
            s.size += b.len() as u32;
        } else {
            s.data.extend(b);
        }
        Ok(())
    }
    /// A number that has to fit in so many bytes.
    fn fitting(&self, e: &str, n: u32) -> Res<u32> {
        let v = self.number(e)?;
        let (low, high) = match n { 1 => (-0x80, 0xFF), 2 => (-0x8000, 0xFFFF), 3 => (0, 0xFF_FFFF), _ => (-0x8000_0000, 0xFFFF_FFFF) };
        if self.last && !(low..=high).contains(&v) {
            return Err(format!("{v} doesn’t fit in {}.", match n { 1 => "a byte", 2 => "a word", 3 => "24 bits", _ => "a long word" }));
        }
        Ok(v as u32)
    }
    fn value(&mut self, e: &str, n: u32) -> Res<()> {
        let v = self.fitting(e, n)?;
        self.bytes(&v.to_le_bytes()[..n as usize])
    }

    fn put(&mut self, v: u32, n: u32) {
        self.code.extend(&v.to_le_bytes()[..n as usize]);
    }
    /// Of the lengths something could be, the one it's to be: never shorter than it's had to be before, or it might never settle.
    fn length(&mut self, want: u8) -> u8 {
        let i = self.statements * 8 + self.choices;
        self.choices += 1;
        let had = self.lengths.entry(i).or_insert(0);
        if want > *had {
            *had = want;
            self.grew = true;
        }
        *had
    }

    /// The byte an instruction starts with, for somewhere in memory, and what follows it. `n` is how much is used there; none, if it's only to be written to or gone to.
    fn mem(&mut self, m: &Mem, n: Option<u32>, step: u32) -> Res<()> {
        let bits = n.map_or(0x30, size_bits);
        let by = |b: &Option<u32>| b.unwrap_or(step).trailing_zeros() as u8;
        match m {
            Mem::By(r, d) => {
                let v = self.number(d)?;
                if self.last && !(-0x8000..=0x7FFF).contains(&v) {
                    return Err(format!("{v} is too far from the register."));
                }
                let little = small(*r, 4);
                let want = if v == 0 && little.is_some() { 0 } else if (-128..128).contains(&v) && little.is_some() { 1 } else if v == 0 { 2 } else { 3 };
                match self.length(want) {
                    0 => self.code.push(0x80 | bits | little.unwrap()),
                    1 => self.code.extend([0x88 | bits | little.unwrap(), v as u8]),
                    2 => self.code.extend([0xC3 | bits, *r]),
                    _ => {
                        self.code.extend([0xC3 | bits, r | 1]);
                        self.put(v as u32, 2);
                    }
                }
            }
            Mem::Index(r, i, size) => self.code.extend([0xC3 | bits, if *size == 1 { 3 } else { 7 }, *r, *i]),
            Mem::Before(r, b) => self.code.extend([0xC4 | bits, r | by(b)]),
            Mem::After(r, b) => self.code.extend([0xC5 | bits, r | by(b)]),
            Mem::At(e, long) => {
                let v = self.fitting(e, 3)?;
                let k = match long {
                    Some(l) => {
                        self.fitting(e, l / 8)?;
                        l / 8 - 1
                    }
                    None => self.length(if v < 0x100 { 0 } else if v < 0x1_0000 { 1 } else { 2 }) as u32,
                };
                self.code.push(0xC0 | bits | k as u8);
                self.put(v, k + 1);
            }
            Mem::Relative(e) => {
                self.code.extend([0xC3 | bits, 0x13]);
                let d = self.distance(e, 2)?;
                self.put(d, 2);
            }
        }
        Ok(())
    }
    /// How far something is from the end of the offset about to be put out, of so many bytes.
    fn distance(&self, e: &str, n: u32) -> Res<u32> {
        let d = self.far(e)? - n as i64;
        if self.last && !(if n == 1 { -0x80..=0x7F } else { -0x8000..=0x7FFF }).contains(&d) {
            return Err(format!("“{e}” is too far away to be reached from here."));
        }
        Ok(d as u32)
    }
    fn far(&self, e: &str) -> Res<i64> {
        let v = self.eval(e)?;
        if v.unknown && !self.last {
            return Ok(1);
        }
        Ok(v.v - self.here.v - self.code.len() as i64)
    }
    /// The first byte or two of an instruction that begins with a register.
    fn reg(&mut self, (code, n): (u8, u32)) {
        match small(code, n) {
            Some(r) => self.code.push(0xC8 | size_bits(n) | r),
            None => self.code.extend([0xC7 | size_bits(n), code]),
        }
    }

    // MARK: Instructions

    fn instruction(&mut self, name: &str, size: Option<u8>, text: &str) -> Res<()> {
        let parts = split(&self.unalias(text));
        self.code.clear();
        self.statements += 1;
        self.choices = 0;
        // The size can be said with a dot, or as Toshiba do.
        let mut size = match size { None => None, Some(b'b') => Some(1), Some(b'w') => Some(2), Some(b'l') => Some(4), Some(_) => return Err("A size is .b, .w or .l.".into()) };
        let mut name = match name {
            "cal" => "calr",
            // (CPL turns a register over. With two operands, it's CP of long words.)
            "cpl" if parts.len() == 2 => {
                size = Some(4);
                "cp"
            }
            _ => name,
        };
        if !NAMES.contains(&name) {
            for (end, n) in [("b", 1), ("w", 2), ("l", 4)] {
                if let Some(base) = name.strip_suffix(end).filter(|b| size.is_none() && SIZED.contains(b)) {
                    (name, size) = (base, Some(n));
                    break;
                }
            }
            if !NAMES.contains(&name) {
                return Err(format!("“{name}” isn’t an instruction."));
            }
        }
        let mut ops: Vec<Operand> = parts.iter().map(|p| operand(p)).collect::<Res<_>>()?;
        if !self.encode(name, size, &mut ops)? {
            return Err(match size {
                Some(s) => format!("“{name}”, as {}, doesn’t come with those operands.", ["bytes", "words", "", "long words"][s as usize - 1]),
                None => format!("“{name}” doesn’t come with those operands."),
            });
        }
        if self.p.sections[self.current].kind == Kind::Bss {
            return Err("There can’t be code in a BSS section.".into());
        }
        let b = std::mem::take(&mut self.code);
        self.bytes(&b)
    }

    /// True if there's such an instruction, with it in `code`.
    fn encode(&mut self, name: &str, size: Option<u32>, ops: &mut Vec<Operand>) -> Res<bool> {
        let word = |o: &Operand, w: &str| o.text.eq_ignore_ascii_case(w);
        let one = match name { "nop" => 0x00, "halt" => 0x05, "di" => 0x06, "reti" => 0x07, "incf" => 0x0C, "decf" => 0x0D, "rcf" => 0x10, "scf" => 0x11, "ccf" => 0x12, "zcf" => 0x13, _ => 0xFF };
        if one != 0xFF {
            self.code.push(one);
            if name == "di" {
                self.code.push(7);
            }
            return Ok(ops.is_empty());
        }
        // A few come with something understood.
        match (name, ops.len()) {
            ("inc" | "dec", 1) => ops.insert(0, operand("1")?),
            ("djnz", 1) => ops.insert(0, operand("b")?),
            ("ldi" | "ldir" | "ldd" | "lddr" | "swi", 0) => {}
            ("cpi" | "cpir" | "cpd" | "cpdr", 0) => {
                ops.push(operand(if size == Some(2) { "wa" } else { "a" })?);
                ops.push(operand(if name.starts_with("cpi") { "(xhl+)" } else { "(xhl-)" })?);
            }
            _ if ops.is_empty() && name != "ret" => return Ok(false),
            _ => {}
        }
        // A register has a size, and what's said has to agree with it.
        let sized = |r: Option<(u8, u32)>| r.is_none_or(|r| size.is_none_or(|s| s == r.1));
        let a = ops.first().cloned();
        let b = ops.get(1).cloned();
        let (ra, rb) = (a.as_ref().and_then(|o| o.reg), b.as_ref().and_then(|o| o.reg));
        let (ma, mb) = (a.as_ref().and_then(|o| o.mem.clone()), b.as_ref().and_then(|o| o.mem.clone()));
        let ta = a.as_ref().map_or(String::new(), |o| o.text.clone());
        let tb = b.as_ref().map_or(String::new(), |o| o.text.clone());
        let two = ops.len() == 2;
        let alu = ALU.iter().position(|n| *n == name).map(|i| i as u8);
        let accumulator = |r: Option<(u8, u32)>| r == Some((0xE0, 1));
        // Something small in the instruction itself.
        let quick = |s: &Self, e: &str, low: i64, high: i64| -> Res<u8> {
            let v = s.number(e)?;
            if s.last && !(low..=high).contains(&v) { Err(format!("{v} is out of range: it’s {low} to {high}.")) } else { Ok(v as u8) }
        };
        match name {
            "ld" if two => match (ra, ma, rb, mb) {
                (Some(r), _, Some(q), _) if r.1 == q.1 && sized(ra) => {
                    if let Some(n) = small(r.0, r.1) {
                        self.reg(q);
                        self.code.push(0x88 | n);
                    } else if let Some(n) = small(q.0, q.1) {
                        self.reg(r);
                        self.code.push(0x98 | n);
                    } else {
                        return Err("One of the registers has to be of this bank.".into());
                    }
                }
                (Some(r), _, None, Some(m)) if sized(ra) => {
                    self.mem(&m, Some(r.1), r.1)?;
                    let Some(n) = small(r.0, r.1) else { return Err("Memory goes to and from registers of this bank.".into()) };
                    self.code.push(0x20 | n);
                }
                (Some(r), _, None, None) if sized(ra) => {
                    let known = self.eval(&tb)?;
                    let v = self.fitting(&tb, r.1)?;
                    let little = !known.unknown && !known.place && known.v < 8 && known.v >= 0;
                    // (A byte's as short either way.)
                    let short = small(r.0, r.1);
                    let k = self.length(if little && !(r.1 == 1 && short.is_some()) { 0 } else { 1 });
                    match (k, short) {
                        (0, _) => {
                            self.reg(r);
                            self.code.push(0xA8 | v as u8 & 7);
                        }
                        (_, Some(n)) => {
                            self.code.push(match r.1 { 1 => 0x20, 2 => 0x30, _ => 0x40 } | n);
                            self.put(v, r.1);
                        }
                        _ => {
                            self.reg(r);
                            self.code.push(3);
                            self.put(v, r.1);
                        }
                    }
                }
                (None, Some(m), Some(r), _) if sized(rb) => {
                    self.mem(&m, None, r.1)?;
                    let Some(n) = small(r.0, r.1) else { return Err("Memory goes to and from registers of this bank.".into()) };
                    self.code.push(0x40 | size_bits(r.1) | n);
                }
                (None, Some(m), None, Some(f)) if size != Some(4) => {
                    let n = size.unwrap_or(1);
                    let near = |s: &Self, m: &Mem| match m { Mem::At(e, _) => s.eval(e).ok().filter(|v| v.v < 0x1_0000 || !s.last).map(|_| e.clone()), _ => None };
                    // (The way that's shorter, if either would do.)
                    let low = |s: &Self, m: &Mem| matches!(m, Mem::At(e, _) if s.eval(e).is_ok_and(|v| !v.unknown && v.v < 0x100));
                    if let Some(e) = near(self, &m).filter(|_| !low(self, &m) || low(self, &f) || near(self, &f).is_none()) {
                        self.mem(&f, Some(n), n)?;
                        self.code.push(0x19);
                        let v = self.fitting(&e, 2)?;
                        self.put(v, 2);
                    } else if let Some(e) = near(self, &f) {
                        self.mem(&m, None, n)?;
                        self.code.push(if n == 1 { 0x14 } else { 0x16 });
                        let v = self.fitting(&e, 2)?;
                        self.put(v, 2);
                    } else {
                        return Err("One of the two has to be an address below $10000.".into());
                    }
                }
                (None, Some(m), None, None) if size != Some(4) => {
                    let n = size.unwrap_or(1);
                    let v = self.fitting(&tb, n)?;
                    let low = match &m { Mem::At(e, None | Some(8)) => self.eval(e)?, _ => Val { v: 256, ..Default::default() } };
                    if self.length((low.v > 255 || low.unknown && self.last) as u8) == 0 {
                        self.code.extend([if n == 1 { 8 } else { 10 }, low.v as u8]);
                    } else {
                        self.mem(&m, None, n)?;
                        self.code.push(if n == 1 { 0 } else { 2 });
                    }
                    self.put(v, n);
                }
                _ => return Ok(false),
            },
            "ldx" if two && ma.is_some() => {
                let Some(Mem::At(e, _)) = ma else { return Ok(false) };
                let (at, v) = (self.fitting(&e, 1)?, self.fitting(&tb, 1)?);
                self.code.extend([0xF7, 0, at as u8, 0, v as u8, 0]);
            }
            "lda" if two && ra.is_some_and(|r| r.1 > 1) => {
                let m = match mb { Some(m) => m, None => memory(&tb)? };
                self.mem(&m, None, 1)?;
                let r = ra.unwrap();
                let Some(n) = small(r.0, r.1) else { return Ok(false) };
                self.code.push(if r.1 == 2 { 0x20 } else { 0x30 } | n);
            }
            "ldar" if two && ra.is_some_and(|r| r.1 > 1) => {
                self.code.extend([0xF3, 0x13]);
                let d = self.distance(&tb, 2)?;
                self.put(d, 2);
                let r = ra.unwrap();
                let Some(n) = small(r.0, r.1) else { return Ok(false) };
                self.code.push(if r.1 == 2 { 0x20 } else { 0x30 } | n);
            }
            "ldc" if two => {
                let (r, c, op) = if let Some(r) = rb { (r, isa::control(&ta), 0x2E) } else if let Some(r) = ra { (r, isa::control(&tb), 0x2F) } else { return Ok(false) };
                let Some(c) = c.filter(|c| c.1 == r.1) else { return Ok(false) };
                self.reg(r);
                self.code.extend([op, c.0]);
            }
            "ex" if two => {
                if word(&ops[0], "f") {
                    self.code.push(0x16);
                    return Ok(tb.eq_ignore_ascii_case("f'"));
                }
                match (ra, ma, rb, mb) {
                    (Some(r), _, Some(q), _) if r.1 == q.1 && r.1 < 4 => {
                        let (n, other) = match (small(r.0, r.1), small(q.0, q.1)) { (Some(n), _) => (n, q), (_, Some(n)) => (n, r), _ => return Ok(false) };
                        self.reg(other);
                        self.code.push(0xB8 | n);
                    }
                    (Some(r), _, _, Some(m)) | (_, Some(m), Some(r), _) if r.1 < 4 => {
                        self.mem(&m, Some(r.1), r.1)?;
                        let Some(n) = small(r.0, r.1) else { return Ok(false) };
                        self.code.push(0x30 | n);
                    }
                    _ => return Ok(false),
                }
            }
            "push" | "pop" if ops.len() == 1 => {
                let pop = name == "pop";
                match (ra, ma) {
                    _ if word(&ops[0], "sr") => self.code.push(2 | pop as u8),
                    _ if word(&ops[0], "f") => self.code.push(0x18 | pop as u8),
                    _ if accumulator(ra) => self.code.push(0x14 | pop as u8),
                    (Some(r), _) if sized(ra) => match small(r.0, r.1) {
                        Some(n) if r.1 > 1 => self.code.push(if r.1 == 2 { 0x28 } else { 0x38 } + if pop { 0x20 } else { 0 } | n),
                        _ => {
                            self.reg(r);
                            self.code.push(4 | pop as u8);
                        }
                    },
                    (_, Some(m)) if size != Some(4) => {
                        let n = size.unwrap_or(1);
                        self.mem(&m, (!pop).then_some(n), n)?;
                        self.code.push(if pop && n == 2 { 6 } else { 4 });
                    }
                    (None, None) if !pop && size != Some(4) => {
                        let n = size.unwrap_or(1);
                        let v = self.fitting(&ta, n)?;
                        self.code.push(if n == 1 { 9 } else { 11 });
                        self.put(v, n);
                    }
                    _ => return Ok(false),
                }
            }
            _ if alu.is_some() && two => {
                let k = alu.unwrap();
                match (ra, ma, rb, mb) {
                    (Some(r), _, Some(q), _) if r.1 == q.1 => {
                        let Some(n) = small(r.0, r.1) else { return Err("The first register has to be of this bank.".into()) };
                        self.reg(q);
                        self.code.push(0x80 | k << 4 | n);
                    }
                    (Some(r), _, None, Some(m)) if sized(ra) => {
                        self.mem(&m, Some(r.1), r.1)?;
                        let Some(n) = small(r.0, r.1) else { return Ok(false) };
                        self.code.push(0x80 | k << 4 | n);
                    }
                    (None, Some(m), Some(r), _) if sized(rb) => {
                        self.mem(&m, Some(r.1), r.1)?;
                        let Some(n) = small(r.0, r.1) else { return Ok(false) };
                        self.code.push(0x88 | k << 4 | n);
                    }
                    (Some(r), _, None, None) if sized(ra) => {
                        let v = self.fitting(&tb, r.1)?;
                        self.reg(r);
                        if k == 7 && r.1 < 4 && self.length((v > 7) as u8) == 0 {
                            self.code.push(0xD8 | v as u8);
                        } else {
                            self.code.push(0xC8 | k);
                            self.put(v, r.1);
                        }
                    }
                    (None, Some(m), None, None) if size != Some(4) => {
                        let n = size.unwrap_or(1);
                        self.mem(&m, Some(n), n)?;
                        self.code.push(0x38 | k);
                        let v = self.fitting(&tb, n)?;
                        self.put(v, n);
                    }
                    _ => return Ok(false),
                }
            }
            "inc" | "dec" if two && ra.is_none() => {
                let v = quick(self, &ta, 1, 8)? & 7;
                let op = if name == "inc" { 0x60 } else { 0x68 } | v;
                match (rb, mb) {
                    (Some(r), _) if sized(rb) => self.reg(r),
                    (_, Some(m)) if size != Some(4) => self.mem(&m, Some(size.unwrap_or(1)), size.unwrap_or(1))?,
                    _ => return Ok(false),
                }
                self.code.push(op);
            }
            "cpl" | "neg" | "extz" | "exts" | "paa" | "daa" | "mirr" | "unlk" if ops.len() == 1 && sized(ra) => {
                let Some(r) = ra else { return Ok(false) };
                let (op, ok) = match name { "cpl" => (6, r.1 < 4), "neg" => (7, r.1 < 4), "extz" => (0x12, r.1 > 1), "exts" => (0x13, r.1 > 1), "paa" => (0x14, r.1 > 1), "daa" => (0x10, r.1 == 1), "mirr" => (0x16, r.1 == 2), _ => (0x0D, r.1 == 4) };
                self.reg(r);
                self.code.push(op);
                return Ok(ok);
            }
            "link" if two && ra.is_some_and(|r| r.1 == 4) => {
                self.reg(ra.unwrap());
                self.code.push(0x0C);
                let v = self.fitting(&tb, 2)?;
                self.put(v, 2);
            }
            "mula" if ops.len() == 1 && ra.is_some_and(|r| r.1 == 4) => {
                self.reg((ra.unwrap().0, 2));
                self.code.push(0x19);
            }
            "mul" | "muls" | "div" | "divs" if two => {
                let Some(r) = ra.filter(|r| r.1 > 1) else { return Ok(false) };
                let k = isa::MULDIV.iter().position(|n| *n == name).unwrap() as u8;
                let n = r.1 / 2;
                // (WA goes by the number of A, which is half of it.)
                let Some(low) = small(r.0, n) else {
                    if rb.is_none() && mb.is_none() {
                        self.reg((r.0, n));
                        self.code.push(8 | k);
                        let v = self.fitting(&tb, n)?;
                        self.put(v, n);
                        return Ok(true);
                    }
                    return Ok(false);
                };
                match (rb, mb) {
                    (Some(q), _) if q.1 == n => {
                        self.reg(q);
                        self.code.push(0x40 | k << 3 | low);
                    }
                    (None, Some(m)) => {
                        self.mem(&m, Some(n), n)?;
                        self.code.push(0x40 | k << 3 | low);
                    }
                    (None, None) => {
                        self.reg((r.0, n));
                        self.code.push(8 | k);
                        let v = self.fitting(&tb, n)?;
                        self.put(v, n);
                    }
                    _ => return Ok(false),
                }
            }
            "bs1f" | "bs1b" if two && accumulator(ra) && rb.is_some_and(|r| r.1 == 2) => {
                self.reg(rb.unwrap());
                self.code.push(if name == "bs1f" { 0x0E } else { 0x0F });
            }
            "minc1" | "minc2" | "minc4" | "mdec1" | "mdec2" | "mdec4" if two && rb.is_some_and(|r| r.1 == 2) => {
                let by = (name.as_bytes()[4] - b'0') as i64;
                let v = self.number(&ta)?;
                if self.last && (v <= by || v > 0x8000 || v & (v - 1) != 0) {
                    return Err("It has to go round in a power of two, that’s more than it goes by.".into());
                }
                self.reg(rb.unwrap());
                self.code.push(if name.starts_with("mi") { 0x38 } else { 0x3C } | by.trailing_zeros() as u8);
                self.put((v - by) as u32, 2);
            }
            _ if two && (CARRY.contains(&name) || matches!(name, "bit" | "res" | "set" | "chg" | "tset")) => {
                let k = CARRY.iter().position(|n| *n == name).or_else(|| ["tset", "res", "set", "chg", "bit"].iter().position(|n| *n == name).map(|i| i + 5)).unwrap() as u8;
                let by_a = accumulator(ra) && k < 5;
                if ra.is_some() && !by_a {
                    return Ok(false);
                }
                match (rb, mb) {
                    (Some(r), _) if r.1 < 4 && sized(rb) => {
                        let i = if by_a { 0 } else { quick(self, &ta, 0, r.1 as i64 * 8 - 1)? };
                        self.reg(r);
                        self.code.push(if k < 5 { (if by_a { 0x28 } else { 0x20 }) | k } else { [0x34, 0x30, 0x31, 0x32, 0x33][k as usize - 5] });
                        if !by_a {
                            self.code.push(i);
                        }
                    }
                    (None, Some(m)) if size.unwrap_or(1) == 1 => {
                        self.mem(&m, None, 1)?;
                        if by_a {
                            self.code.push(0x28 | k);
                        } else {
                            let i = quick(self, &ta, 0, 7)?;
                            self.code.push(0x80 + k * 8 + i);
                        }
                    }
                    _ => return Ok(false),
                }
            }
            _ if SHIFTS.contains(&name) => {
                let k = SHIFTS.iter().position(|n| *n == name).unwrap() as u8;
                if let (Some(m), 1) = (&ma, ops.len()) {
                    let n = size.unwrap_or(1);
                    self.mem(m, Some(n), n)?;
                    self.code.push(0x78 | k);
                    return Ok(n < 4);
                }
                let (times, r) = if two { (Some(&ta), rb) } else { (None, ra) };
                let Some(r) = r.filter(|_| sized(r)) else { return Ok(false) };
                if two && accumulator(ra) {
                    self.reg(r);
                    self.code.push(0xF8 | k);
                    return Ok(true);
                }
                let v = match times { Some(t) => quick(self, t, 1, 16)? & 15, None => 1 };
                self.reg(r);
                self.code.extend([0xE8 | k, v]);
            }
            "rld" | "rrd" if two && accumulator(ra) && mb.is_some() => {
                self.mem(&mb.unwrap(), Some(1), 1)?;
                self.code.push(if name == "rld" { 6 } else { 7 });
            }
            "ldi" | "ldir" | "ldd" | "lddr" => {
                let k = ["ldi", "ldir", "ldd", "lddr"].iter().position(|n| *n == name).unwrap() as u8;
                let tidy = |s: &str| s.replace(' ', "").to_ascii_lowercase();
                let sign = if k < 2 { '+' } else { '-' };
                let index = match (tidy(&ta), tidy(&tb)) {
                    (a, b) if a.is_empty() || a == format!("(xde{sign})") && b == format!("(xhl{sign})") => false,
                    (a, b) if a == format!("(xix{sign})") && b == format!("(xiy{sign})") => true,
                    _ => return Ok(false),
                };
                if size == Some(4) {
                    return Ok(false);
                }
                self.code.extend([(0x83 | size_bits(size.unwrap_or(1))) + index as u8 * 2, 0x10 | k]);
            }
            "cpi" | "cpir" | "cpd" | "cpdr" if two => {
                let k = ["cpi", "cpir", "cpd", "cpdr"].iter().position(|n| *n == name).unwrap() as u8;
                let t = tb.trim_matches(['(', ')']).trim();
                let r = t.strip_suffix(if k < 2 { '+' } else { '-' }).and_then(|r| isa::register(r.trim())).filter(|r| r.1 == 4).and_then(|r| small(r.0, 4));
                let (Some(r), Some((0xE0, n @ (1 | 2)))) = (r, ra) else { return Ok(false) };
                if !sized(ra) {
                    return Ok(false);
                }
                self.code.extend([0x80 | size_bits(n) | r, 0x14 | k]);
            }
            "ei" if ops.len() == 1 => {
                let v = quick(self, &ta, 0, 7)?;
                self.code.extend([6, v]);
            }
            "ldf" if ops.len() == 1 => {
                let v = quick(self, &ta, 0, 3)?;
                self.code.extend([0x17, v]);
            }
            "swi" => {
                let v = if ops.is_empty() { 7 } else { quick(self, &ta, 0, 7)? };
                self.code.push(0xF8 | v);
            }
            "scc" if two && rb.is_some_and(|r| r.1 < 4) => {
                let Some(cc) = isa::condition(&ta) else { return Ok(false) };
                self.reg(rb.unwrap());
                self.code.push(0x70 | cc);
            }
            "ret" => match ops.len() {
                0 => self.code.push(0x0E),
                1 => {
                    let Some(cc) = isa::condition(&ta) else { return Ok(false) };
                    self.code.extend([0xB0, 0xF0 | cc]);
                }
                _ => return Ok(false),
            },
            "retd" if ops.len() == 1 => {
                self.code.push(0x0F);
                let v = self.fitting(&ta, 2)?;
                self.put(v, 2);
            }
            "calr" if ops.len() == 1 => {
                self.code.push(0x1E);
                let d = self.distance(&ta, 2)?;
                self.put(d, 2);
            }
            "djnz" if two && ra.is_some_and(|r| r.1 < 4) => {
                self.reg(ra.unwrap());
                self.code.push(0x1C);
                let d = self.distance(&tb, 1)?;
                self.put(d, 1);
            }
            "jr" | "jrl" | "jp" | "call" if ops.len() < 3 => {
                let (cc, to) = if two { (isa::condition(&ta), &ops[1]) } else { (Some(8), &ops[0]) };
                let Some(cc) = cc else { return Err(format!("“{ta}” isn’t a condition.")) };
                let e = to.text.clone();
                match name {
                    "jr" | "jrl" => {
                        // (A jump too far for a short one is made a long one.)
                        let d = self.far(&e)? - 2;
                        if self.length((name == "jrl" || !(-128..128).contains(&d)) as u8) == 0 {
                            self.code.push(0x60 | cc);
                            let d = self.distance(&e, 1)?;
                            self.put(d, 1);
                        } else {
                            self.code.push(0x70 | cc);
                            let d = self.distance(&e, 2)?;
                            self.put(d, 2);
                        }
                    }
                    _ => {
                        let call = name == "call";
                        // (A register in brackets or out of them is somewhere to go. An address is as good either way.)
                        let mem = match (&to.mem, to.reg) { (Some(m), _) => Some(m.clone()), (_, Some(r)) if r.1 == 4 => Some(Mem::By(r.0, "0".into())), _ => None };
                        let plain = match &mem { None => Some(e.clone()), Some(Mem::At(e, None)) => Some(e.clone()), _ => None };
                        if let Some(e) = plain.filter(|_| cc == 8) {
                            let v = self.fitting(&e, 3)?;
                            let k = self.length((v > 0xFFFF) as u8);
                            self.code.push(if call { 0x1C } else { 0x1A } + k);
                            self.put(v, 2 + k as u32);
                        } else {
                            self.mem(&mem.unwrap_or(Mem::At(e, None)), None, 1)?;
                            self.code.push(if call { 0xE0 } else { 0xD0 } | cc);
                        }
                    }
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    // MARK: Lines

    fn load(&mut self, path: &Path) -> Res<Vec<Src>> {
        if let Some(s) = self.cache.get(path) {
            return Ok(s.clone());
        }
        let b = std::fs::read(path).map_err(|e| format!("“{}” can’t be read: {e}.", path.display()))?;
        let text: String = match String::from_utf8(b) {
            Ok(s) => s,
            Err(e) => e.into_bytes().iter().map(|b| *b as char).collect(),
        };
        let l = self.lines_of(&text, &path.to_string_lossy());
        self.cache.insert(path.into(), l.clone());
        Ok(l)
    }
    fn lines_of(&mut self, text: &str, name: &str) -> Vec<Src> {
        let file = self.p.files.iter().position(|f| f == name).unwrap_or_else(|| {
            self.p.files.push(name.into());
            self.p.files.len() - 1
        });
        text.lines().enumerate().map(|(i, l)| Src { file, line: i as u32 + 1, text: l.trim_end().into() }).collect()
    }
    fn beside(&self, s: &Src, name: &str) -> PathBuf {
        let p = Path::new(name);
        if p.is_absolute() {
            return p.into();
        }
        let dir = Path::new(&self.p.files[s.file]).parent().unwrap_or(Path::new("")).to_path_buf();
        let direct = dir.join(p);
        if direct.exists() {
            return direct;
        }
        // (Many of these were written where names' case didn't matter.)
        let mut at = dir;
        for part in p.components() {
            let want = part.as_os_str().to_string_lossy().to_lowercase();
            let found = std::fs::read_dir(if at.as_os_str().is_empty() { Path::new(".") } else { &at }).ok().and_then(|mut d| d.find_map(|e| e.ok().filter(|e| e.file_name().to_string_lossy().to_lowercase() == want)));
            at = match found {
                Some(e) => e.path(),
                None => at.join(part),
            };
        }
        at
    }

    fn run(&mut self, l: &[Src], at_line: Option<(usize, u32)>) -> Res<()> {
        self.depth += 1;
        if self.depth > 100 {
            return Err("Macros or includes are nested too deeply.".into());
        }
        // (Whether each condition we're in was true, and whether any part of it's been.)
        let mut conditions: Vec<(bool, bool)> = vec![];
        let mut i = 0;
        while i < l.len() && !self.stop && !self.leave {
            let s = &l[i];
            i += 1;
            let place = at_line.unwrap_or((s.file, s.line));
            let r = self.line(s, l, &mut i, &mut conditions, place);
            if let Err(e) = r {
                if e.starts_with('\u{1}') {
                    return Err(e);
                }
                let f = &self.p.files[place.0];
                let f = f.rsplit('/').next().unwrap();
                return Err(format!("\u{1}{f}{}line {}: {e}", if f.is_empty() { "" } else { ", " }, place.1));
            }
            self.lines_left = self.lines_left.checked_sub(1).ok_or("That goes on for ever.")?;
        }
        self.depth -= 1;
        Ok(())
    }

    fn line(&mut self, s: &Src, all: &[Src], next: &mut usize, conditions: &mut Vec<(bool, bool)>, place: (usize, u32)) -> Res<()> {
        let t = strip(&s.text);
        if t.trim().is_empty() {
            return Ok(());
        }
        let (label, op, args) = fields(t);
        let op = op.to_ascii_lowercase();
        let live = conditions.iter().all(|c| c.0);
        // Conditions first: they count even where nothing else does.
        match op.as_str() {
            "if" | "ifne" | "ifeq" | "ifgt" | "ifge" | "iflt" | "ifle" | "ifd" | "ifnd" | "ifc" | "ifnc" | "ifb" | "ifnb" => {
                let yes = live && match op.as_str() {
                    "ifd" => self.new.contains_key(&self.full(args)) || self.macros.contains_key(&args.to_ascii_lowercase()),
                    "ifnd" => !(self.new.contains_key(&self.full(args)) || self.macros.contains_key(&args.to_ascii_lowercase())),
                    "ifb" => args.trim().is_empty(),
                    "ifnb" => !args.trim().is_empty(),
                    "ifc" | "ifnc" => {
                        let p = split(args);
                        let same = p.len() == 2 && unquote(&p[0]) == unquote(&p[1]);
                        same == (op == "ifc")
                    }
                    _ => {
                        let v = self.number(args)?;
                        match op.as_str() {
                            "ifeq" => v == 0,
                            "ifgt" => v > 0,
                            "ifge" => v >= 0,
                            "iflt" => v < 0,
                            "ifle" => v <= 0,
                            _ => v != 0,
                        }
                    }
                };
                conditions.push((yes, yes));
                return Ok(());
            }
            "else" | "elseif" => {
                let c = conditions.last_mut().ok_or("There’s no IF for that ELSE.")?;
                *c = (!c.1, true);
                return Ok(());
            }
            "endc" | "endif" => {
                conditions.pop().ok_or("There’s no IF for that ENDC.")?;
                return Ok(());
            }
            _ => {}
        }
        if op == "z80" {
            let from = *next;
            while all.get(*next).is_some_and(|x| !fields(strip(&x.text)).1.eq_ignore_ascii_case("endz80")) {
                *next += 1;
            }
            if *next >= all.len() {
                return Err("There’s no ENDZ80 for it.".into());
            }
            *next += 1;
            return if live { self.sound(&all[from..*next - 1], args, label) } else { Ok(()) };
        }
        // Macros and repeats take what follows them.
        if op == "macro" || op == "rept" {
            let end = if op == "macro" { "endm" } else { "endr" };
            let from = *next;
            let mut deep = 0;
            loop {
                let Some(x) = all.get(*next) else { return Err(format!("There’s no {} for it.", end.to_uppercase())) };
                *next += 1;
                let o = fields(strip(&x.text)).1.to_ascii_lowercase();
                if o == op {
                    deep += 1;
                } else if o == end {
                    if deep == 0 {
                        break;
                    }
                    deep -= 1;
                }
            }
            if !live {
                return Ok(());
            }
            let body = all[from..*next - 1].to_vec();
            if op == "macro" {
                let n = if label.is_empty() { args.split(',').next().unwrap_or("").trim() } else { label };
                if n.is_empty() {
                    return Err("The macro needs a name.".into());
                }
                self.macros.insert(n.to_ascii_lowercase(), Rc::new(Macro { body }));
            } else {
                if !label.is_empty() {
                    self.place_label(label)?;
                }
                let n = self.number(args)?;
                for _ in 0..n.max(0) {
                    self.run(&body, (self.depth > 1).then_some(place))?;
                }
            }
            return Ok(());
        }
        if !live {
            return Ok(());
        }
        self.here = self.position();

        // Things that give a name a value.
        // (SET is an instruction too: with two operands.)
        let set = op == "set" && !label.is_empty() && split(args).len() == 1;
        if op == "equ" || op == "=" || set || op == "==" {
            let v = self.eval(args)?;
            return self.define(label, v, set);
        }
        if op == "equr" || op == "reg" {
            let to = self.unalias(args);
            self.aliases.insert(label.to_ascii_lowercase(), to);
            return Ok(());
        }
        let (name, size) = match op.rsplit_once('.') {
            Some((n, z)) if z.len() == 1 && !n.is_empty() => (n, Some(z.as_bytes()[0])),
            _ => (op.as_str(), None),
        };
        let unit = |s: Option<u8>| match s {
            Some(b'b') => 1,
            Some(b'l') => 4,
            _ => 2,
        };
        // Toshiba's way of saying these.
        let (name, size) = match name {
            "db" | "defb" => ("dc", Some(b'b')),
            "dw" | "defw" => ("dc", Some(b'w')),
            "dl" | "dd" | "defl" => ("dc", Some(b'l')),
            "dsb" | "defs" => ("ds", Some(b'b')),
            "dsw" => ("ds", Some(b'w')),
            "dsl" => ("ds", Some(b'l')),
            "ds" => ("ds", size.or(Some(b'b'))),
            _ => (name, size),
        };
        match name {
            "rs" | "so" => {
                if !label.is_empty() {
                    let v = Val { v: self.rs, ..Default::default() };
                    self.define(label, v, false)?;
                }
                self.rs += self.number(if args.is_empty() { "0" } else { args })? * unit(size);
                return Ok(());
            }
            "rsreset" | "clrso" => {
                self.rs = 0;
                return Ok(());
            }
            "rsset" | "setso" => {
                self.rs = self.number(args)?;
                return Ok(());
            }
            "offset" => return Err("OFFSET isn’t supported: use RSRESET and RS.".into()),
            _ => {}
        }
        if self.macros.contains_key(name) {
            if !label.is_empty() {
                self.place_label(label)?;
            }
            return self.expand(name, size, args, place);
        }
        if matches!(name, "section" | "code" | "data" | "bss" | "org") {
            self.change_section(name, args)?;
            if !label.is_empty() {
                self.place_label(label)?;
            }
            return Ok(());
        }
        if !label.is_empty() {
            self.place_label(label)?;
        }
        let from = self.offset();
        let section = self.current;
        match name {
            "" => return Ok(()),
            // What it's called, and which console it's for.
            "title" => {
                self.p.title = unquote(args).to_uppercase();
                if self.p.title.len() > 12 || !self.p.title.is_ascii() {
                    return Err("A title’s up to 12 plain letters.".into());
                }
                return Ok(());
            }
            "grey" => {
                self.p.grey = true;
                return Ok(());
            }
            "public" | "extern" | "global" | "module" | "list" | "nolist" | "page" | "cpu" | "maximum" | "minimum" => return Ok(()),
            "end" => {
                self.stop = true;
                return Ok(());
            }
            "fail" => return Err(if args.is_empty() { "FAIL.".into() } else { args.into() }),
            "mexit" => {
                self.leave = true;
                return Ok(());
            }
            "include" => {
                let p = self.beside(s, &unquote(args));
                let l = self.load(&p)?;
                return self.run(&l, None);
            }
            "incbin" => {
                let p = split(args);
                let f = self.beside(s, &unquote(p.first().ok_or("Which file?")?));
                let b = std::fs::read(&f).map_err(|e| format!("“{}” can’t be read: {e}.", f.display()))?;
                let skip = match p.get(1) { Some(e) => self.number(e)?.max(0) as usize, None => 0 }.min(b.len());
                let n = match p.get(2) { Some(e) => self.number(e)?.max(0) as usize, None => b.len() }.min(b.len() - skip);
                self.bytes(&b[skip..skip + n])?;
            }
            "even" | "align" => {
                let to = if name == "even" { 2 } else { self.number(args)? };
                if to > 0 {
                    let n = (-self.position().v).rem_euclid(to);
                    self.space(n as u32, 0)?;
                }
            }
            "ds" => {
                let p = split(args);
                let n = self.number(p.first().ok_or("How many?")?)?;
                if n < 0 {
                    return Err("There can’t be less than none.".into());
                }
                self.space(n.saturating_mul(unit(size)).min(u32::MAX as i64) as u32, 0)?;
            }
            "dcb" | "blk" => {
                let p = split(args);
                let n = self.number(p.first().ok_or("How many?")?)?;
                for _ in 0..n.clamp(0, 1 << 22) {
                    self.value(p.get(1).map_or("0", |s| s), unit(size) as u32)?;
                }
            }
            // Colours, as $RRGGBB: each a word, as near as the machine has.
            "rgb" => {
                for e in split(args) {
                    let v = self.number(&e)?;
                    let part = |shift: i64| ((v >> shift & 255) * 15 + 127) / 255;
                    self.bytes(&((part(0) << 8 | part(8) << 4 | part(16)) as u16).to_le_bytes())?;
                }
            }
            // How many, how big, and what about: once round, as bytes or words.
            "sine" => {
                let n = split(args).iter().map(|e| self.number(e)).collect::<Res<Vec<_>>>()?;
                let [count, size_, ..] = n[..] else { return Err("It needs how many, and how big.".into()) };
                for i in 0..count.clamp(1, 4096) {
                    let v = ((i as f64 / count as f64 * std::f64::consts::TAU).sin() * size_ as f64).round() as i64 + n.get(2).copied().unwrap_or(0);
                    self.bytes(&v.to_le_bytes()[..unit(size) as usize])?;
                }
            }
            // Rows of dots, a digit each: every eight make tiles. After SPRITE and how tall, it's
            // that many rows, and the tiles go down and then across.
            "sprite" => self.tall = self.number(args)?.clamp(8, 256) as usize & !7,
            "gfx" => {
                let row: Option<Vec<u8>> = args.trim().trim_matches('"').chars().map(|c| if c == '.' { Some(0) } else { c.to_digit(4).map(|d| d as u8) }).collect();
                let row = row.ok_or("Dots are 1, 2 or 3, or full stops for none.")?;
                let wide = row.len();
                if wide == 0 || wide % 8 != 0 || self.rows.first().is_some_and(|r| r.len() != wide) {
                    return Err("A row’s eight dots, or a multiple of it, and all of a picture’s rows are as long.".into());
                }
                self.rows.push(row);
                if self.rows.len() == self.tall {
                    self.tall = 8;
                    let rows = std::mem::take(&mut self.rows);
                    for (x, block) in (0..wide / 8).flat_map(|x| rows.chunks(8).map(move |b| (x, b))) {
                        for r in block {
                            // (GFX.B is a bit to a dot, for letters.)
                            let one = size == Some(b'b');
                            let v = r[x * 8..x * 8 + 8].iter().fold(0u16, |v, d| if one { v << 1 | (*d != 0) as u16 } else { v << 2 | *d as u16 });
                            self.bytes(&v.to_le_bytes()[..if one { 1 } else { 2 }])?;
                        }
                    }
                }
            }
            "dc" => {
                for e in split(args) {
                    let quoted = e.len() >= 2 && (e.starts_with('"') && e.ends_with('"') || e.starts_with('\'') && e.ends_with('\'')) && !e[1..e.len() - 1].contains(e.chars().next().unwrap());
                    if quoted && (size == Some(b'b') || e.chars().count() > 6) {
                        let mut b: Vec<u8> = e[1..e.len() - 1].chars().map(|c| c as u32 as u8).collect();
                        while b.len() as i64 % unit(size) != 0 {
                            b.push(0);
                        }
                        self.bytes(&b)?;
                    } else {
                        self.value(&e, unit(size) as u32)?;
                    }
                }
            }
            _ => self.instruction(name, size, args)?,
        }
        let made = &self.p.sections[section];
        if self.last && self.current == section && made.data.len() > from as usize {
            let line = Line { address: made.base + from, bytes: made.data[from as usize..].to_vec(), file: place.0, line: place.1, source: s.text.trim_end().to_string() };
            self.p.lines.push(line);
        }
        Ok(())
    }

    /// Some of the other processor's code, to be copied to its memory: `z80` and the address it's for, if that isn't 0.
    fn sound(&mut self, lines: &[Src], at: &str, label: &str) -> Res<()> {
        if !label.is_empty() {
            self.here = self.position();
            self.place_label(label)?;
        }
        let at = if at.is_empty() { 0 } else { self.number(at)? as u16 };
        struct Outer<'a, 'b>(&'a Asm<'b>);
        impl Scope for Outer<'_, '_> {
            fn name(&self, n: &str) -> Option<i64> {
                self.0.label(n).ok().map(|v| v.v)
            }
            fn read(&self, _: u32, _: u32) -> u32 {
                0
            }
        }
        let text: Vec<_> = lines.iter().map(|l| (&*l.text, l.file, l.line)).collect();
        let p = z80asm::block(&text, &self.p.files, at, &Outer(self)).map_err(|e| format!("\u{1}{e}"))?;
        // (It might have brought in some more.)
        let numbers: Vec<usize> = p.files.iter().map(|f| self.p.files.iter().position(|n| n == f).unwrap_or_else(|| {
            self.p.files.push(f.clone());
            self.p.files.len() - 1
        })).collect();
        for l in &p.lines {
            self.bytes(&l.bytes)?;
            if self.last && !l.bytes.is_empty() {
                self.p.sound.push((SOUND + l.address as u32, l.bytes.len() as u32, numbers[l.file], l.line));
            }
        }
        for (n, a) in &p.labels {
            // (Where the main processor finds them.)
            self.define(n, Val { v: SOUND as i64 + *a as i64, place: true, unknown: false }, true)?;
        }
        Ok(())
    }

    /// With the names given to registers put back to what they are.
    fn unalias(&self, text: &str) -> String {
        if self.aliases.is_empty() {
            return text.into();
        }
        let (mut out, mut word, mut quotes) = (String::new(), String::new(), Quotes::default());
        for c in text.chars().chain(['\0']) {
            let plain = quotes.plain(c);
            if plain && (c.is_ascii_alphanumeric() || c == '_') {
                word.push(c);
                continue;
            }
            out += self.aliases.get(&word.to_ascii_lowercase()).unwrap_or(&word);
            word.clear();
            if c != '\0' {
                out.push(c);
            }
        }
        out
    }

    fn place_label(&mut self, label: &str) -> Res<()> {
        let v = self.position();
        let n = label.trim_end_matches(':');
        if !n.starts_with('.') && !n.ends_with('$') {
            self.global = n.into();
        }
        self.define(n, v, false)
    }

    fn change_section(&mut self, op: &str, args: &str) -> Res<()> {
        let p = split(args);
        let (name, kind, org) = match op {
            "org" => {
                let at = self.number(args)? as u32;
                (format!("org{at:x}"), Kind::Code, Some(at))
            }
            "section" => {
                let kind = p.get(1).map(|s| s.to_ascii_lowercase()).unwrap_or("code".into());
                let k = match kind.split('_').next().unwrap() {
                    "code" | "text" => Kind::Code,
                    "data" => Kind::Data,
                    "bss" => Kind::Bss,
                    _ => return Err(format!("“{kind}” isn’t a sort of section: they’re code, data and bss.")),
                };
                let name = unquote(p.first().ok_or("The section needs a name.")?);
                // (One that's been seen before is what it was.)
                let k = if p.len() > 1 { k } else { self.p.sections.iter().find(|s| s.name == name).map_or(k, |s| s.kind) };
                (name, k, None)
            }
            _ => (op.into(), if op.starts_with("code") { Kind::Code } else if op.starts_with("data") { Kind::Data } else { Kind::Bss }, None),
        };
        // (An empty one to begin with isn't worth keeping.)
        let s = &self.p.sections[self.current];
        if self.p.sections.len() == 1 && s.data.is_empty() && s.size == 0 && !self.order.iter().any(|n| self.new[n].place) {
            let base = self.base(0, kind, org);
            self.p.sections[0] = Section { name, kind, org, base, ..Default::default() };
            return Ok(());
        }
        match self.p.sections.iter().position(|s| s.name == name && s.kind == kind && s.org == org) {
            Some(i) => self.current = i,
            None => {
                self.current = self.p.sections.len();
                let base = self.base(self.current, kind, org);
                self.p.sections.push(Section { name, kind, org, base, ..Default::default() });
            }
        }
        Ok(())
    }
    /// Where a section is: or was, the last time through.
    fn base(&self, i: usize, kind: Kind, org: Option<u32>) -> u32 {
        org.or(self.bases.get(i).copied()).unwrap_or(if kind == Kind::Bss { RAM } else { ROM + HEADER })
    }

    fn expand(&mut self, name: &str, size: Option<u8>, args: &str, place: (usize, u32)) -> Res<()> {
        let m = self.macros[name].clone();
        self.expansions += 1;
        let n = self.expansions;
        let args: Vec<String> = split(args).into_iter().map(|a| if a.starts_with('<') && a.ends_with('>') { a[1..a.len() - 1].to_string() } else { a }).collect();
        let body: Vec<Src> = m.body.iter().map(|l| {
            let mut out = String::new();
            let mut c = l.text.chars().peekable();
            while let Some(x) = c.next() {
                if x != '\\' {
                    out.push(x);
                    continue;
                }
                match c.next() {
                    Some('@') => out += &format!("_{n:03}"),
                    Some('0') => out.push(size.unwrap_or(b'w') as char),
                    Some('#') => out += &args.len().to_string(),
                    Some(d) if d.is_ascii_alphanumeric() => {
                        let i = d.to_digit(36).unwrap() as usize;
                        out += args.get(i - 1).map_or("", |s| s);
                    }
                    Some(d) => {
                        out.push('\\');
                        out.push(d);
                    }
                    None => out.push('\\'),
                }
            }
            Src { text: out.into(), ..l.clone() }
        }).collect();
        let r = self.run(&body, Some(place));
        self.leave = false;
        r
    }
}

fn skip(c: &[char], at: &mut usize) {
    while c.get(*at).is_some_and(|c| c.is_whitespace()) {
        *at += 1;
    }
}
fn unquote(s: &str) -> String {
    let t = s.trim();
    t.trim_matches(|c| c == '"' || c == '\'').to_string()
}
/// A line without its comment.
fn strip(t: &str) -> &str {
    let mut quotes = Quotes::default();
    t.char_indices().find(|(_, c)| quotes.plain(*c) && *c == ';').map_or(t, |(i, _)| &t[..i])
}
/// Label, operation, and operands.
fn fields(t: &str) -> (&str, &str, &str) {
    let (label, rest) = if t.starts_with(|c: char| c.is_whitespace()) {
        let r = t.trim_start();
        // (An indented label has a colon.)
        match r.find(|c: char| !is_name(c)) {
            Some(i) if r[i..].starts_with(':') && i > 0 => (&r[..i], r[i..].trim_start_matches(':')),
            _ => ("", r),
        }
    } else {
        let i = t.find(|c: char| !is_name(c) && c != '\\').unwrap_or(t.len());
        (&t[..i], t[i..].trim_start_matches(':'))
    };
    let rest = rest.trim_start();
    if let Some(r) = rest.strip_prefix("==").or(rest.strip_prefix('=')) {
        return (label, "=", r.trim());
    }
    let i = rest.find(char::is_whitespace).unwrap_or(rest.len());
    (label, &rest[..i], rest[i..].trim())
}

fn go(first: &mut dyn FnMut(&mut Asm) -> Res<Vec<Src>>, at: Option<u32>, scope: &dyn Scope) -> Res<Program> {
    let start = |base: u32| Program { sections: vec![Section { name: "code".into(), org: at, base, ..Default::default() }], ..Default::default() };
    let first_base = at.unwrap_or(ROM + HEADER);
    let mut a = Asm {
        scope, p: start(first_base), current: 0, old: HashMap::new(), new: HashMap::new(), sets: HashSet::new(), order: vec![], global: String::new(), macros: HashMap::new(), cache: HashMap::new(), expansions: 0, rs: 0, lengths: HashMap::new(),
        statements: 0, choices: 0, bases: vec![], last: false, aliases: HashMap::new(), code: vec![], depth: 0, stop: false, leave: false, rows: vec![], tall: 8, grew: false, here: Val::default(), lines_left: 20_000_000,
    };
    let lines = first(&mut a).map_err(|e| e.trim_start_matches('\u{1}').to_string())?;
    for pass in 0..200 {
        let files = std::mem::take(&mut a.p.files);
        a.p = Program { files, ..start(at.or(a.bases.first().copied()).unwrap_or(first_base)) };
        a.old = std::mem::take(&mut a.new);
        a.sets.clear();
        a.order.clear();
        a.macros.clear();
        a.global.clear();
        a.aliases.clear();
        a.leave = false;
        (a.rows, a.tall) = (vec![], 8);
        let before = std::mem::take(&mut a.statements);
        (a.current, a.expansions, a.rs, a.depth, a.stop, a.grew) = (0, 0, 0, 0, false, false);
        a.run(&lines, None).map_err(|e| e.trim_start_matches('\u{1}').to_string())?;
        if a.last {
            break;
        }
        // (If it isn't the same instructions, what was learnt about their lengths is about others.)
        let same = a.statements == before;
        if !same {
            a.lengths.clear();
        }
        let bases = a.p.settle();
        a.last = same && !a.grew && a.new == a.old && bases == a.bases;
        a.bases = bases;
        if pass == 198 {
            return Err("It won’t settle down: something’s size depends on itself.".into());
        }
    }
    a.p.labels = a.order.iter().map(|n| (n.clone(), a.new[n].v as u32, a.new[n].place)).collect();
    Ok(a.p)
}

pub fn assemble(text: &str, at: Option<u32>, scope: &dyn Scope) -> Res<Program> {
    // (Without margins, since a line on its own will be typed without one.)
    let known = |w: &str| {
        let w = w.to_ascii_lowercase();
        let n = w.split('.').next().unwrap();
        is_instruction(n) || matches!(n, "dc" | "db" | "dw" | "dl" | "ds" | "dcb" | "even" | "align" | "section" | "include" | "incbin" | "macro" | "endm" | "rept" | "endr" | "org" | "title" | "grey")
    };
    let text: String = text.lines().map(|l| {
        let first = l.split_whitespace().next().unwrap_or("");
        if !l.starts_with(char::is_whitespace) && known(first) { format!(" {l}\n") } else { format!("{l}\n") }
    }).collect();
    go(&mut |a| Ok(a.lines_of(&text, "")), at, scope)
}
pub fn assemble_file(path: &Path, scope: &dyn Scope) -> Res<Program> {
    go(&mut |a| a.load(path), None, scope)
}
/// An instruction's name, with a size on the end or not.
fn is_instruction(n: &str) -> bool {
    NAMES.contains(&n) || n == "cal" || ["b", "w", "l"].iter().any(|e| n.strip_suffix(e).is_some_and(|b| SIZED.contains(&b)))
}

/// Instructions that come in more than one size, which can be said at the end of the name.
const SIZED: [&str; 46] = [
    "ld", "push", "pop", "add", "adc", "sub", "sbc", "and", "or", "xor", "cp", "inc", "dec", "ex", "rlc", "rrc", "rl", "rr", "sla", "sra", "sll", "srl", "ldi", "ldir", "ldd", "lddr", "cpi", "cpir", "cpd", "cpdr", "ldc", "cpl", "neg", "extz", "exts", "paa", "bit",
    "res", "set", "chg", "tset", "ldcf", "stcf", "andcf", "orcf", "xorcf",
];
const NAMES: [&str; 90] = [
    "ld", "push", "pop", "add", "adc", "sub", "sbc", "and", "or", "xor", "cp", "inc", "dec", "ex", "rlc", "rrc", "rl", "rr", "sla", "sra", "sll", "srl", "ldi", "ldir", "ldd", "lddr", "cpi", "cpir", "cpd", "cpdr", "ldc", "cpl", "neg", "extz", "exts", "paa", "bit",
    "res", "set", "chg", "tset", "ldcf", "stcf", "andcf", "orcf", "xorcf", "nop", "halt", "di", "ei", "reti", "incf", "decf", "rcf", "scf", "ccf", "zcf", "ldx", "lda", "ldar", "daa", "mirr", "unlk", "link", "mula", "mul", "muls", "div", "divs", "bs1f", "bs1b",
    "minc1", "minc2", "minc4", "mdec1", "mdec2", "mdec4", "rld", "rrd", "ldf", "swi", "scc", "ret", "retd", "calr", "djnz", "jr", "jrl", "jp", "call",
];
