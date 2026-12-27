//! The debugger: breakpoints of every sort, stepping, tracing and profiling.
//! None of it changes what the machine does, only when it stops.

use crate::board::{Board, Seen, Watch, Who};
use crate::console::{Console, Stop};
use crate::cpu::{short, SP};
use crate::disasm;
use crate::expr::{self, Scope};
use crate::isa;
use crate::names;
use crate::symbols::Symbols;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Execute,
    Read,
    Write,
    Access,
    /// The main processor takes an interrupt: by its vector, or any (0).
    Interrupt,
    /// Something's gone wrong: an instruction there isn't, or the watchdog. Or an SWI, by its vector.
    Crash,
    /// The picture gets to a line.
    Scanline,
}
pub const KINDS: [(&str, Kind); 7] =
    [("execute", Kind::Execute), ("read", Kind::Read), ("write", Kind::Write), ("access", Kind::Access), ("interrupt", Kind::Interrupt), ("crash", Kind::Crash), ("scanline", Kind::Scanline)];
#[derive(Clone, Debug)]
pub struct Breakpoint {
    pub id: u32,
    pub kind: Kind,
    pub address: u32,
    pub length: u32,
    /// Only when this is true (if it isn't empty).
    pub condition: String,
    /// Write this to the log, and carry on.
    pub log: String,
    /// Let it pass this many times first.
    pub ignore: u32,
    pub hits: u32,
    pub enabled: bool,
}

/// What a step is waiting for.
#[derive(Clone, PartialEq, Debug)]
pub enum Goal {
    Instructions(u64),
    /// An address, with the stack at least this high (so not in a deeper call).
    At { pc: u32, sp: u32 },
    /// The stack above this: the call's returned.
    Out(u32),
    Frame(u64),
    /// A line of the picture, after a time.
    Scanline(u16, u64),
    Interrupt(u64),
    /// Another source line: `over` stays out of calls; `away` is where a call being stepped over returns to.
    Line { file: String, line: u32, over: bool, away: Option<(u32, u32)> },
}

#[derive(Clone, Debug, Default)]
pub struct Reason {
    /// "breakpoint" or "step".
    pub kind: String,
    pub text: String,
    pub breakpoint: Option<u32>,
}

#[derive(Clone, Copy)]
pub struct Traced {
    pub pc: u32,
    pub op: [u8; 8],
    pub at: u64,
    /// The registers after it: XWA to XSP.
    pub r: [u32; 8],
    pub sr: u16,
}

pub struct LogLine {
    pub number: u64,
    pub at: u64,
    pub text: String,
}

#[derive(Default)]
pub struct Quick(u64);
impl Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, b: &[u8]) {
        for b in b {
            self.write_u32(*b as u32);
        }
    }
    fn write_u32(&mut self, v: u32) {
        self.0 = (self.0 ^ v as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23);
    }
}
type Set = HashSet<u32, BuildHasherDefault<Quick>>;
/// Clocks spent on, and times through, each address.
pub type Profile = HashMap<u32, (u64, u32), BuildHasherDefault<Quick>>;

pub struct Debugger {
    pub breakpoints: Vec<Breakpoint>,
    next_id: u32,
    /// Addresses with an execution breakpoint; and ranges of them.
    marked: Set,
    ranges: Vec<(u32, u32)>,
    any_execute: bool,
    any_interrupt: bool,
    any_crash: bool,
    any_line: bool,
    any_watch: bool,
    pub goal: Option<Goal>,
    pub reason: Option<Reason>,
    /// Don't stop at the instruction execution's resuming from (the time it was at).
    pub pass: u64,
    pub trace_on: bool,
    pub trace: VecDeque<Traced>,
    pub trace_size: usize,
    pub profile_on: bool,
    pub profile: Profile,
    pub log: VecDeque<LogLine>,
    pub log_total: u64,
    line_was: u16,
}

const WATCHDOG: u8 = 0x24;

impl Default for Debugger {
    fn default() -> Self {
        Debugger {
            breakpoints: vec![], next_id: 1, marked: Set::default(), ranges: vec![], any_execute: false, any_interrupt: false, any_crash: false, any_line: false, any_watch: false, goal: None, reason: None, pass: u64::MAX,
            trace_on: false, trace: VecDeque::new(), trace_size: 1 << 16, profile_on: false, profile: Profile::default(), log: VecDeque::new(), log_total: 0, line_was: 0,
        }
    }
}

/// Registers, symbols and memory, for expressions.
pub struct View<'a> {
    pub c: &'a Console,
    pub symbols: &'a Symbols,
}
impl Scope for View<'_> {
    fn name(&self, n: &str) -> Option<i64> {
        // (A program's own Frame or Line comes before the machine's.)
        let ours = matches!(n.to_lowercase().as_str(), "frame" | "scanline" | "dot" | "vblank" | "cycles" | "carry" | "overflow" | "zero" | "minus" | "bank" | "mask");
        let theirs = || self.symbols.address(n).map(i64::from);
        if ours { theirs() } else { None }.or_else(|| register(self.c, n).map(i64::from)).or_else(theirs)
    }
    fn read(&self, a: u32, bytes: u32) -> u32 {
        read(&self.c.board, a, bytes)
    }
}
pub fn read(b: &Board, a: u32, bytes: u32) -> u32 {
    (0..bytes).fold(0, |v, i| v | (b.peek8(a.wrapping_add(i)) as u32) << (i * 8))
}

/// The Z80's registers, by the names they have here.
const Z80: [(&str, [usize; 2]); 4] = [("z_af", [7, 6]), ("z_bc", [0, 1]), ("z_de", [2, 3]), ("z_hl", [4, 5])];

/// A register's value, or something else about the machine.
pub fn register(c: &Console, n: &str) -> Option<u32> {
    let l = n.to_lowercase();
    let z = &c.cpu;
    let v = &c.board.video;
    let s = &c.board.z80;
    if let Some((_, [h, l])) = Z80.iter().find(|r| r.0 == l) {
        return Some((s.r[*h] as u32) << 8 | s.r[*l] as u32);
    }
    let flag = |b: u8| (z.f >> b & 1) as u32;
    Some(match l.as_str() {
        "pc" => z.pc,
        "sr" => z.sr() as u32,
        "f" => z.f as u32,
        "f'" => z.f2 as u32,
        "carry" => flag(0),
        "overflow" => flag(2),
        "zero" => flag(6),
        "minus" => flag(7),
        "bank" => z.bank as u32,
        "mask" => z.mask as u32,
        "frame" => v.frame_number as u32,
        "scanline" => v.line as u32,
        "dot" => v.dot(c.board.now) as u32,
        "vblank" => v.vblank() as u32,
        "cycles" => c.board.now as u32,
        "z_pc" => s.pc as u32,
        "z_sp" => s.sp as u32,
        "z_ix" => s.ix as u32,
        "z_iy" => s.iy as u32,
        "z_a" => s.r[7] as u32,
        _ => {
            if let Some((code, bytes)) = isa::register(&l) {
                return Some(z.get(code, bytes));
            }
            return isa::control(&l).map(|c| z.get_control(c.0));
        }
    })
}

pub fn set_register(c: &mut Console, n: &str, v: u32) -> bool {
    let l = n.to_lowercase();
    let z = &mut c.cpu;
    let s = &mut c.board.z80;
    if let Some((_, [h, l])) = Z80.iter().find(|r| r.0 == l) {
        [s.r[*h], s.r[*l]] = (v as u16).to_be_bytes();
        return true;
    }
    let mut flag = |b: u8| z.f = z.f & !(1 << b) | ((v != 0) as u8) << b;
    match l.as_str() {
        // (Somewhere new to go gets it out of a HALT.)
        "pc" => (z.pc, z.halted, z.mid) = (v & 0xFF_FFFF, false, false),
        "sr" => z.set_sr(v as u16),
        "f" => z.set_sr(z.sr() & 0xFF00 | v as u16 & 0xFF),
        "f'" => z.f2 = v as u8 & 0xD7,
        "carry" => flag(0),
        "overflow" => flag(2),
        "zero" => flag(6),
        "minus" => flag(7),
        "bank" => z.bank = v as u8 & 3,
        "mask" => z.mask = v as u8 & 7,
        "z_pc" => (s.pc, s.halted) = (v as u16, false),
        "z_sp" => s.sp = v as u16,
        "z_ix" => s.ix = v as u16,
        "z_iy" => s.iy = v as u16,
        "z_a" => s.r[7] = v as u8,
        _ => match (isa::register(&l), isa::control(&l)) {
            (Some((code, bytes)), _) => z.set(code, bytes, v),
            (_, Some(c)) => z.set_control(c.0, v),
            _ => return false,
        },
    }
    true
}

pub struct CallFrame {
    pub pc: u32,
    /// Where it was called, on the stack.
    pub sp: u32,
    /// What was called: 0 if it can't be told.
    pub function: u32,
}

/// What a call just before an address calls, and how long it is.
fn call_before(b: &Board, ret: u32) -> Option<(u32, u32)> {
    let at = |back: u32| b.peek8(ret.wrapping_sub(back)) as u32;
    if at(4) == 0x1D {
        return Some((4, b.peek32(ret.wrapping_sub(4)) >> 8));
    }
    match at(3) {
        0x1C => return Some((3, at(2) | at(1) << 8)),
        0x1E => return Some((3, ret.wrapping_add((at(2) | at(1) << 8) as u16 as i16 as u32) & 0xFF_FFFF)),
        _ => {}
    }
    // Through a register, or on a condition: it ends the same way however long it is.
    if at(1) & 0xF0 == 0xE0 {
        for n in 2..=6 {
            let i = disasm::disassemble(ret.wrapping_sub(n), &|a| b.peek8(a), &|_| None);
            if i.is_call && i.length() == n {
                return Some((n, i.target.unwrap_or(0)));
            }
        }
    }
    (at(1) >= 0xF8).then_some((1, 0))
}

/// The calls that led here: addresses on the stack that come just after something that calls.
pub fn call_stack(c: &Console) -> Vec<CallFrame> {
    let b = &c.board;
    let mut sp = c.cpu.r[SP];
    let mut out = vec![CallFrame { pc: c.cpu.pc, sp, function: 0 }];
    // (The system hands over with the stack beginning at $6C00: what's above is its own.)
    let end = sp.saturating_add(1024).min(if sp <= 0x6C00 { 0x6C00 } else { u32::MAX });
    while sp < end && out.len() < 40 && b.is_memory(sp) {
        let ret = b.peek32(sp);
        let ok = ret >> 24 == 0 && ret > 0x4000 && b.is_memory(ret) && !(0x8000..0xC000).contains(&ret);
        if let Some((n, function)) = if ok { call_before(b, ret) } else { None } {
            out.last_mut().unwrap().function = function;
            out.push(CallFrame { pc: ret - n, sp, function: 0 });
            sp += 4;
        } else {
            sp += 1;
        }
    }
    out
}

impl Debugger {
    pub fn add(&mut self, kind: Kind, address: u32, length: u32) -> &mut Breakpoint {
        let id = self.next_id;
        self.next_id += 1;
        self.breakpoints.push(Breakpoint { id, kind, address, length: length.max(1), condition: String::new(), log: String::new(), ignore: 0, hits: 0, enabled: true });
        self.breakpoints.last_mut().unwrap()
    }

    /// Call after changing the breakpoints.
    pub fn refresh(&mut self, b: &mut Board) {
        self.marked.clear();
        self.ranges.clear();
        (self.any_execute, self.any_interrupt, self.any_crash, self.any_line, self.any_watch) = (false, false, false, false, false);
        b.watches.clear();
        b.seen.clear();
        for p in self.breakpoints.iter().filter(|b| b.enabled) {
            match p.kind {
                Kind::Execute => {
                    self.any_execute = true;
                    let from = b.canonical(p.address);
                    if p.length <= 1024 {
                        self.marked.extend(from..from + p.length);
                    } else {
                        self.ranges.push((from, p.length));
                    }
                }
                Kind::Interrupt => self.any_interrupt = true,
                Kind::Crash => self.any_crash = true,
                Kind::Scanline => self.any_line = true,
                Kind::Read | Kind::Write | Kind::Access => {
                    self.any_watch = true;
                    let from = b.canonical(p.address);
                    b.watches.push(Watch { id: p.id, from, length: p.length, read: p.kind != Kind::Write, write: p.kind != Kind::Read });
                }
            }
        }
        self.line_was = b.video.line;
    }

    pub fn active(&self) -> bool {
        self.any_execute || self.any_interrupt || self.any_crash || self.any_line || self.any_watch || self.goal.is_some() || self.trace_on || self.profile_on
    }

    pub fn write_log(&mut self, at: u64, text: String) {
        self.log_total += 1;
        self.log.push_back(LogLine { number: self.log_total, at, text });
        if self.log.len() > 10_000 {
            self.log.pop_front();
        }
    }

    /// `Console::run`, watching.
    pub fn run(&mut self, c: &mut Console, target: u64, symbols: &Symbols) -> Stop {
        self.reason = None;
        while c.board.now < target {
            if c.board.now != self.pass {
                if let Some(r) = self.before(c, symbols) {
                    self.reason = Some(r);
                    self.goal = None;
                    return Stop::Debugger;
                }
            }
            if self.step(c, symbols) {
                self.goal = None;
                return Stop::Debugger;
            }
            if matches!(self.goal, Some(Goal::Scanline(line, after)) if c.board.now > after && c.board.video.line_start > after && c.board.video.line == line) {
                return self.reached("a scanline");
            }
            if c.board.video.frame_ready {
                c.board.video.frame_ready = false;
                if matches!(self.goal, Some(Goal::Frame(n)) if c.board.video.frame_number >= n) {
                    return self.reached("a frame");
                }
                return Stop::Frame;
            }
        }
        Stop::Done
    }

    fn reached(&mut self, what: &str) -> Stop {
        self.goal = None;
        self.reason = Some(stepped(&format!("Stepped to {what}.")));
        Stop::Debugger
    }

    /// Sees whether any breakpoint of a kind that `suits` stops it.
    fn any(&mut self, c: &Console, symbols: &Symbols, text: &str, suits: impl Fn(&Breakpoint) -> bool) -> bool {
        for n in 0..self.breakpoints.len() {
            if self.breakpoints[n].enabled && suits(&self.breakpoints[n]) {
                if let Some(r) = self.hit(n, c, symbols, text) {
                    self.reason = Some(r);
                    return true;
                }
            }
        }
        false
    }

    /// One instruction, recorded. True if something in it should stop the machine.
    fn step(&mut self, c: &mut Console, symbols: &Symbols) -> bool {
        let (pc, at, sp) = (c.cpu.pc, c.board.now, c.cpu.r[SP]);
        let (instructions, interrupts, exceptions, undefined) = (c.cpu.instructions, c.cpu.interrupts, c.cpu.exceptions, c.cpu.undefined);
        let over = matches!(self.goal, Some(Goal::Line { over: true, away: None, .. }));
        let op = if self.trace_on || over { std::array::from_fn(|i| c.board.peek8(pc.wrapping_add(i as u32))) } else { [0; 8] };
        c.step();
        let ran = c.cpu.instructions != instructions;
        if self.profile_on && (ran || c.cpu.mid) {
            let e = self.profile.entry(pc).or_insert((0, 0));
            *e = (e.0 + c.board.now - at, e.1.saturating_add(ran as u32));
        }
        if self.trace_on && ran {
            if self.trace.len() >= self.trace_size {
                self.trace.pop_front();
            }
            self.trace.push_back(Traced { pc, op, at, r: std::array::from_fn(|n| c.cpu.get(short(n as u8, 4), 4)), sr: c.cpu.sr() });
        }
        if !c.board.seen.is_empty() {
            for s in std::mem::take(&mut c.board.seen) {
                if self.any(c, symbols, &tell(symbols, pc, &s), |b| b.id == s.id) {
                    return true;
                }
            }
        }
        let v = c.cpu.vector;
        if self.any_interrupt && c.cpu.interrupts != interrupts {
            let text = format!("{} interrupted at {}", names::vector(v), symbols.name(pc));
            if self.any(c, symbols, &text, |b| b.kind == Kind::Interrupt && (b.address == 0 || b.address == v as u32)) {
                return true;
            }
        }
        if self.any_crash && (c.cpu.exceptions != exceptions || c.cpu.interrupts != interrupts && v == WATCHDOG) {
            let text = if v == WATCHDOG { format!("The watchdog ran out at {}", symbols.name(pc)) } else { format!("{} at {}", names::vector(v), symbols.name(pc)) };
            let wrong = v == WATCHDOG || c.cpu.undefined != undefined;
            if self.any(c, symbols, &text, |b| b.kind == Kind::Crash && (b.address == v as u32 || b.address == 0 && wrong)) {
                return true;
            }
        }
        if self.any_line {
            let line = c.board.video.line;
            if line != self.line_was {
                // (One instruction can go on for more than a line.)
                let from = if line > self.line_was { self.line_was + 1 } else { 0 };
                self.line_was = line;
                let text = format!("The picture got to line {line}, at {}", symbols.name(c.cpu.pc));
                if self.any(c, symbols, &text, |b| b.kind == Kind::Scanline && b.address <= line as u32 && b.address.saturating_add(b.length) > from as u32) {
                    return true;
                }
            }
        }
        match &mut self.goal {
            // (Waiting for an interrupt is all one step, however long it is.)
            Some(Goal::Instructions(n)) if ran || c.cpu.interrupts != interrupts || c.cpu.halted => {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    self.reason = Some(stepped("Stepped."));
                    return true;
                }
            }
            Some(Goal::Out(slot)) if ran && c.cpu.r[SP] > *slot => {
                self.reason = Some(stepped("Stepped out."));
                return true;
            }
            Some(Goal::Interrupt(n)) if c.cpu.interrupts > *n => {
                self.reason = Some(stepped("Stepped to an interrupt."));
                return true;
            }
            Some(Goal::Line { over: true, away: away @ None, .. }) if ran || c.cpu.interrupts != interrupts => {
                let i = disasm::disassemble(pc, &|a| op[a.wrapping_sub(pc) as usize % 8], &|_| None);
                if !ran || i.is_call {
                    *away = Some((if ran { pc.wrapping_add(i.length()) } else { pc }, sp));
                }
            }
            _ => {}
        }
        false
    }

    /// Whether to stop before the instruction at PC.
    #[inline(always)]
    fn before(&mut self, c: &Console, symbols: &Symbols) -> Option<Reason> {
        let pc = c.cpu.pc;
        if c.cpu.mid {
            // (Partway through something that repeats isn't anywhere new.)
            return None;
        }
        match &mut self.goal {
            Some(Goal::At { pc: to, sp }) if c.cpu.r[SP] >= *sp && c.board.canonical(pc) == c.board.canonical(*to) => return Some(stepped("Stepped.")),
            Some(Goal::Line { file, line, away, .. }) => {
                if away.is_some_and(|(to, sp)| pc == to && c.cpu.r[SP] >= sp) {
                    *away = None;
                }
                if away.is_none() && symbols.line(pc).is_some_and(|(f, l)| l != *line || f != file) {
                    return Some(stepped("Stepped."));
                }
            }
            _ => {}
        }
        if self.any_execute {
            let at = c.board.canonical(pc);
            if self.is_marked(at) && self.any(c, symbols, &format!("Reached {}", symbols.name(pc)), |b| b.kind == Kind::Execute && at.wrapping_sub(c.board.canonical(b.address)) < b.length) {
                return self.reason.take();
            }
        }
        None
    }
    fn is_marked(&self, at: u32) -> bool {
        self.marked.contains(&at) || self.ranges.iter().any(|r| at.wrapping_sub(r.0) < r.1)
    }

    /// A breakpoint's been met: whether it stops.
    fn hit(&mut self, n: usize, c: &Console, symbols: &Symbols, text: &str) -> Option<Reason> {
        let view = View { c, symbols };
        let b = &mut self.breakpoints[n];
        if !b.condition.is_empty() {
            match expr::eval(&b.condition, &view) {
                Ok(0) => return None,
                Ok(_) => {}
                Err(e) => return Some(Reason { kind: "breakpoint".into(), text: format!("{text}, but its condition doesn’t work: {e}"), breakpoint: Some(b.id) }),
            }
        }
        b.hits += 1;
        if b.hits <= b.ignore {
            return None;
        }
        if !b.log.is_empty() {
            let line = expr::format(&b.log, &view);
            self.write_log(c.board.now, line);
            return None;
        }
        Some(Reason { kind: "breakpoint".into(), text: text.into(), breakpoint: Some(b.id) })
    }

    /// Whether a plain breakpoint would stop here: for running backwards, so nothing's counted or logged.
    /// `was` is the instruction just run.
    pub fn would_stop(&self, c: &mut Console, symbols: &Symbols, was: u32) -> Option<(u32, String)> {
        let seen = std::mem::take(&mut c.board.seen);
        let c = &*c;
        let view = View { c, symbols };
        let ok = |b: &Breakpoint| b.enabled && b.log.is_empty() && (b.condition.is_empty() || expr::eval(&b.condition, &view).is_ok_and(|v| v != 0));
        for s in &seen {
            if self.breakpoints.iter().any(|b| b.id == s.id && ok(b)) {
                return Some((s.id, tell(symbols, was, s)));
            }
        }
        if self.any_execute && !c.cpu.mid {
            let pc = c.cpu.pc;
            let at = c.board.canonical(pc);
            if self.is_marked(at) {
                if let Some(b) = self.breakpoints.iter().find(|b| b.kind == Kind::Execute && at.wrapping_sub(c.board.canonical(b.address)) < b.length && ok(b)) {
                    return Some((b.id, format!("Went back to {}", symbols.name(pc))));
                }
            }
        }
        None
    }
}

fn stepped(t: &str) -> Reason {
    Reason { kind: "step".into(), text: t.into(), breakpoint: None }
}
fn tell(symbols: &Symbols, pc: u32, s: &Seen) -> String {
    let from = match s.who { Who::Main => symbols.name(pc), Who::Z80 => "The Z80".into(), Who::Dma => "DMA".into() };
    let to = symbols.name(s.address);
    let w = s.size as usize * 2;
    if s.write { format!("{from} wrote ${:0w$X} to {to} (it was ${:0w$X})", s.value, s.was) } else { format!("{from} read ${:0w$X} from {to}", s.value) }
}
