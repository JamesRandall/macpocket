//! A console with its debugger, its last minute, and its symbols: what an
//! app, an agent or the command line drives. Anything that isn't needed
//! every frame is a named command, in and out as JSON.

use crate::bios;
use crate::board::{HZ, RAM, SOUND};
use crate::cart::Cart;
use crate::console::{Console, Setup, Stop, BUTTONS};
use crate::cpu::SP;
use crate::debug::{self, Breakpoint, Debugger, Goal, Kind, Reason, View, KINDS};
use crate::rewind::Rewinder;
use crate::symbols::Symbols;
use crate::{asm, disasm, expr, inspect, names, png, z80asm, z80dis};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Kept {
    state: Vec<u8>,
    at: u64,
}

pub struct Session {
    pub console: Console,
    pub debug: Debugger,
    pub rewind: Rewinder,
    pub symbols: Symbols,
    snapshots: BTreeMap<String, Kept>,
    path: PathBuf,
    /// The names of what's in a program that was assembled, which come back if symbols are cleared.
    source: Option<asm::Program>,
}

/// Comes before the console's own memory, in what's kept.
const SYSTEM: &[u8] = b"MACPOCKET SYSTEM\x01";

type Answer = Result<Value, String>;

/// Whether a file's a program to be assembled, by its name.
fn is_source(p: &Path) -> bool {
    p.extension().is_some_and(|e| ["s", "asm"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}
/// A program from its source, and the cartridge it makes.
fn build(p: &Path) -> Result<(asm::Program, Cart), String> {
    let made = asm::assemble_file(p, &expr::Nothing)?;
    let cart = Cart::new(&made.rom()?)?;
    Ok((made, cart))
}

impl Session {
    /// From a description: a ROM or a program's source at `path`; which `model` it's put in, "colour" or "grey"; the
    /// `language`, "english" or "japanese"; the `theme` for grey games, 0 to 4; the `time` there, in seconds since 1970;
    /// and a `bios` file of the user's, if they've one.
    pub fn new(a: &Value) -> Result<Session, String> {
        let path = PathBuf::from(text(a, "path")?);
        let choice = |key: &str, yes: &str, no: &str| match a[key].as_str().filter(|s| !s.is_empty()) {
            None => Ok(true),
            Some(s) if s == yes => Ok(true),
            Some(s) if s == no => Ok(false),
            Some(s) => Err(format!("“{s}” isn’t a {key}: it’s {yes} or {no}.")),
        };
        let usual = Setup::default();
        let own = match a["bios"].as_str().filter(|s| !s.is_empty()) {
            Some(f) => {
                let b = std::fs::read(f).map_err(|e| format!("The BIOS can’t be read: {e}."))?;
                if !bios::is_one(&b) {
                    return Err("That isn’t a Neo Geo Pocket’s BIOS. One’s exactly 64K.".into());
                }
                Some(b.into())
            }
            None => None,
        };
        let setup = Setup { colour: choice("model", "colour", "grey")?, english: choice("language", "english", "japanese")?, theme: a["theme"].as_u64().unwrap_or(0).min(4) as u8, time: a["time"].as_i64().unwrap_or(usual.time), bios: own };
        let (cart, source) = if is_source(&path) {
            let (p, cart) = build(&path)?;
            (cart, Some(p))
        } else {
            (Cart::open(&path)?, None)
        };
        let mut s = Session { symbols: Symbols::default(), console: Console::new(Arc::new(cart), setup), debug: Debugger::default(), rewind: Rewinder::default(), snapshots: BTreeMap::new(), path, source };
        s.name();
        if s.source.is_none() {
            // Symbols that are beside it, called what it's called.
            for e in ["sym", "lst", "map", "elf"] {
                let f = s.path.with_extension(e);
                if f.is_file() && s.symbols.load(&f).is_ok() {
                    break;
                }
            }
        }
        Ok(s)
    }
    /// The names that are always known: our BIOS's, and the program's own if its source is here.
    fn name(&mut self) {
        self.symbols.clear();
        if self.console.setup.bios.is_none() {
            bios::names().iter().for_each(|(n, a)| self.symbols.add(&format!("BIOS_{n}"), *a));
        }
        if let Some(p) = &self.source {
            self.symbols.take(p);
        }
    }

    /// Runs for up to so many clocks, or until a frame ends or the debugger stops it.
    pub fn run(&mut self, clocks: u64) -> Stop {
        let c = &mut self.console;
        self.rewind.truncate(c.board.now);
        self.rewind.capture_if_due(c);
        let target = c.board.now + clocks;
        let stop = if self.debug.active() {
            let stop = self.debug.run(c, target, &self.symbols);
            if stop == Stop::Debugger {
                // Going on from here doesn't stop here again.
                self.debug.pass = c.board.now;
            }
            stop
        } else {
            c.run(target)
        };
        c.settle();
        if stop == Stop::Debugger {
            c.compose();
        }
        stop
    }

    pub fn input(&mut self, buttons: u8) {
        self.rewind.input(&mut self.console, buttons & 0x7F);
    }

    /// Something from outside changed the machine: the past before it still leads up to it, but doesn't lead past it.
    fn changed(&mut self) {
        self.rewind.truncate(self.console.board.now);
        self.rewind.capture(&mut self.console, true);
        self.debug.refresh(&mut self.console.board);
    }
    /// It's a different machine now: there's no past.
    fn restarted(&mut self) {
        self.rewind.reset();
        self.debug.goal = None;
        self.debug.pass = u64::MAX;
        self.debug.trace.clear();
        self.debug.refresh(&mut self.console.board);
    }

    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        // (What's being pressed now matters more than what was.)
        let buttons = self.console.board.buttons;
        self.console.load_state(data)?;
        self.console.board.buttons = buttons;
        self.restarted();
        Ok(())
    }

    /// What there is to keep: what games have written to the cartridge, and with a console's own BIOS, what it was told
    /// when it was set up. Empty if there's nothing.
    pub fn save(&self) -> Vec<u8> {
        let b = &self.console.board;
        let mut out = b.flash.save();
        if self.console.setup.bios.is_some() {
            out.extend(SYSTEM);
            out.extend(&b.ram[..]);
        }
        out
    }
    /// Puts back what was kept. Best before it's run.
    pub fn load_ram(&mut self, d: &[u8]) -> bool {
        let b = &mut self.console.board;
        let (flash, system) = match d.len().checked_sub(SYSTEM.len() + b.ram.len()) {
            Some(n) if d[n..].starts_with(SYSTEM) => (&d[..n], Some(&d[n + SYSTEM.len()..])),
            _ => (d, None),
        };
        if !flash.is_empty() && !b.flash.load(flash) || d.is_empty() {
            return false;
        }
        if let Some(m) = system.filter(|_| self.console.setup.bios.is_some()) {
            b.ram.copy_from_slice(m);
        }
        self.changed();
        true
    }

    pub fn peek(&self, a: u32, out: &mut [u8]) {
        for (i, b) in out.iter_mut().enumerate() {
            *b = self.console.board.peek8(a.wrapping_add(i as u32));
        }
    }

    // MARK: Going back

    /// Steps back one instruction.
    fn back(&mut self) -> bool {
        let now = self.console.board.now;
        let Some(from) = self.rewind.before(now) else { return false };
        let mut last = None;
        let mut ran = u64::MAX;
        self.rewind.replay(&mut self.console, from, |c| {
            let there = c.board.now >= now;
            // (Not every moment of a wait.)
            if !there && c.cpu.instructions + c.cpu.interrupts != ran {
                ran = c.cpu.instructions + c.cpu.interrupts;
                last = Some(c.board.now);
            }
            there
        });
        match last {
            Some(at) => self.go_to(at),
            None => self.go_to(now) && false,
        }
    }

    fn go_to(&mut self, at: u64) -> bool {
        let ok = self.rewind.go_to(&mut self.console, at);
        if ok {
            self.debug.pass = self.console.board.now;
            self.debug.goal = None;
            self.debug.refresh(&mut self.console.board);
        }
        ok
    }

    /// Runs backwards to the last time a breakpoint would have stopped it.
    fn reverse_continue(&mut self) -> Option<Reason> {
        let now = self.console.board.now;
        let mut end = now;
        while let Some(from) = self.rewind.before(end) {
            let mut found = None;
            let (debug, symbols) = (&self.debug, &self.symbols);
            let mut was = 0;
            self.rewind.replay(&mut self.console, from, |c| {
                if c.board.now >= end {
                    return true;
                }
                if let Some(hit) = debug.would_stop(c, symbols, was) {
                    found = Some((c.board.now, hit));
                }
                was = c.cpu.pc;
                false
            });
            if let Some((at, (id, text))) = found {
                self.go_to(at);
                return Some(Reason { kind: "breakpoint".into(), text, breakpoint: Some(id) });
            }
            end = self.rewind.snapshots[from].at;
        }
        self.go_to(now);
        None
    }

    // MARK: Commands

    pub fn command(&mut self, name: &str, a: &Value) -> Answer {
        let c = &mut self.console;
        match name {
            "status" => Ok(self.status()),
            "registers" => Ok(inspect::registers(c)),
            "hardware" => Ok(inspect::hardware(c)),
            "sprites" => Ok(inspect::sprites(c)),
            "cartridge" => Ok(self.cartridge()),
            "set_register" => {
                let v = self.number(a, "value")?;
                let n = text(a, "name")?;
                if !debug::set_register(&mut self.console, n, v) {
                    return Err(format!("There’s no register called “{n}”."));
                }
                self.changed();
                Ok(json!({"name": n, "value": v}))
            }
            "peek" => {
                let at = self.number(a, "address")?;
                let n = (self.number_or(a, "length", 256)? as usize).min(1 << 20);
                let mut b = vec![0; n];
                self.peek_in(a["space"].as_str().unwrap_or("cpu"), at, &mut b)?;
                Ok(json!({"address": at, "hex": hex(&b)}))
            }
            "poke" => {
                let at = self.number(a, "address")?;
                let b = self.bytes(a)?;
                self.poke_in(a["space"].as_str().unwrap_or("cpu"), at, &b)?;
                Ok(json!({"address": at, "written": b.len()}))
            }
            "search" => self.search(a),
            "disassemble" => self.disassemble(a),
            "assemble" => {
                let at = self.number(a, "address")?;
                let view = View { c: &self.console, symbols: &self.symbols };
                let source = text(a, "source")?;
                // Bytes and where they go, and the line each is from.
                let mut lines: Vec<(u32, Vec<u8>, String)> = vec![];
                let labels: BTreeMap<String, u32>;
                if a["cpu"].as_str() == Some("sound") {
                    let p = z80asm::assemble(source, at as u16, &view)?;
                    labels = p.labels.iter().map(|l| (l.0.clone(), SOUND + l.1 as u32)).collect();
                    lines.extend(p.lines.iter().map(|l| (SOUND + l.address as u32, l.bytes.clone(), l.source.clone())));
                } else {
                    let p = asm::assemble(source, Some(at), &view)?;
                    if p.sections.len() > 1 {
                        return Err("A patch is all in one place: it can’t have sections of its own.".into());
                    }
                    labels = p.labels.iter().map(|l| (l.0.clone(), l.1)).collect();
                    lines.extend(p.lines.iter().map(|l| (l.address, l.bytes.clone(), l.source.clone())));
                }
                let out: Vec<Value> = lines.iter().map(|l| json!({"address": l.0, "hex": hex(&l.1), "source": l.2})).collect();
                let write = flag(a, "write");
                if write {
                    let b = &mut self.console.board;
                    if let Some(l) = lines.iter().find(|l| !b.is_memory(l.0)) {
                        return Err(format!("There’s no memory at ${:06X}.", l.0));
                    }
                    for l in &lines {
                        for (i, v) in l.1.iter().enumerate() {
                            b.poke8(l.0.wrapping_add(i as u32), *v);
                        }
                    }
                    self.changed();
                }
                let bytes: usize = lines.iter().map(|l| l.1.len()).sum();
                Ok(json!({"lines": out, "labels": labels, "bytes": bytes, "written": write}))
            }
            "evaluate" => {
                let v = expr::eval(text(a, "expression")?, &View { c, symbols: &self.symbols })? as u32;
                Ok(json!({"value": v, "signed": v as i32, "symbol": self.symbols.describe(v)}))
            }
            "call_stack" => {
                let frames = debug::call_stack(c);
                Ok(frames.iter().map(|f| {
                    let l = self.symbols.line(f.pc);
                    json!({"pc": f.pc, "function": f.function, "sp": f.sp, "name": self.symbols.describe(f.pc), "file": l.map(|l| l.0), "line": l.map(|l| l.1)})
                }).collect())
            }
            "breakpoints" => Ok(self.debug.breakpoints.iter().map(|b| self.describe(b)).collect()),
            "add_breakpoint" => self.add_breakpoint(a),
            "update_breakpoint" => {
                let id = a["id"].as_u64().ok_or("Which one? It needs an “id”.")? as u32;
                self.check(a)?;
                let b = self.debug.breakpoints.iter_mut().find(|b| b.id == id).ok_or(format!("There’s no breakpoint {id}."))?;
                set(b, a);
                self.debug.refresh(&mut self.console.board);
                let b = self.debug.breakpoints.iter().find(|b| b.id == id).unwrap();
                Ok(self.describe(b))
            }
            "delete_breakpoint" => {
                let before = self.debug.breakpoints.len();
                match a["id"].as_u64() {
                    Some(id) => self.debug.breakpoints.retain(|b| b.id != id as u32),
                    None if flag(a, "all") => self.debug.breakpoints.clear(),
                    None => return Err("Which one? It needs an “id”, or “all”.".into()),
                }
                self.debug.refresh(&mut self.console.board);
                Ok(json!({"deleted": before - self.debug.breakpoints.len()}))
            }
            "step" => self.step(a),
            "cancel_step" => {
                self.debug.goal = None;
                Ok(Value::Null)
            }
            "stop_reason" => Ok(self.debug.reason.as_ref().map_or(Value::Null, reason)),
            "back" => {
                let n = self.number_or(a, "count", 1)?.clamp(1, 1000);
                let mut done = 0;
                while done < n && self.back() {
                    done += 1;
                }
                if done == 0 {
                    return Err("There’s nothing further back.".into());
                }
                Ok(self.place())
            }
            "reverse_continue" => match self.reverse_continue() {
                Some(r) => {
                    let mut p = self.place();
                    p["reason"] = reason(&r);
                    Ok(p)
                }
                None => Err("None of the breakpoints was met in the time there is to go back over.".into()),
            },
            "rewind" => {
                let s = a["seconds"].as_f64().unwrap_or(1.0).max(0.0);
                let at = c.board.now.saturating_sub((s * HZ as f64) as u64);
                let at = at.max(self.rewind.oldest().ok_or("There’s nothing to go back to.")?);
                self.go_to(at);
                Ok(self.place())
            }
            "go_to" => {
                let at = a["at"].as_u64().ok_or("It needs a time, “at”.")?;
                if !self.go_to(at) {
                    return Err("That’s too long ago.".into());
                }
                Ok(self.place())
            }
            "timeline" => {
                let s: Vec<u64> = self.rewind.snapshots.iter().map(|s| s.at).collect();
                Ok(json!({"now": c.board.now, "snapshots": s, "bytes": self.rewind.bytes(), "hz": HZ}))
            }
            "trace" => self.trace(a),
            "profile" => self.profile(a),
            "log" => {
                let since = a["since"].as_u64().unwrap_or(0);
                let hz = HZ as f64;
                let lines: Vec<Value> = self.debug.log.iter().filter(|l| l.number > since).map(|l| json!({"number": l.number, "seconds": l.at as f64 / hz, "text": l.text})).collect();
                Ok(json!({"lines": lines, "last": self.debug.log_total}))
            }
            "clear_log" => {
                self.debug.log.clear();
                Ok(Value::Null)
            }
            "load_symbols" => {
                if flag(a, "replace") {
                    self.symbols.clear();
                }
                let symbols = self.symbols.load(Path::new(text(a, "path")?))?;
                Ok(json!({"symbols": symbols, "total": self.symbols.len(), "files": self.symbols.files.len()}))
            }
            "clear_symbols" => {
                self.name();
                Ok(Value::Null)
            }
            "add_symbol" => {
                let at = self.number(a, "address")?;
                self.symbols.add(text(a, "name")?, at);
                Ok(json!({"address": at}))
            }
            "find_symbols" => {
                let max = self.number_or(a, "max", 100)? as usize;
                let found = self.symbols.search(a["text"].as_str().unwrap_or(""), max);
                Ok(found.iter().map(|s| json!({"name": s.0, "address": s.1})).collect())
            }
            "source_line" => {
                let at = self.number(a, "address")?;
                Ok(self.symbols.line(at).map_or(Value::Null, |(f, l)| json!({"file": f, "line": l})))
            }
            "line_address" => {
                let l = self.symbols.line_address(text(a, "file")?, self.number(a, "line")?);
                Ok(l.map_or(Value::Null, |(at, line)| json!({"address": at, "line": line})))
            }
            "source_files" => Ok(json!(self.symbols.files)),
            "power_cycle" => {
                c.power_cycle();
                self.restarted();
                Ok(self.place())
            }
            "reset" => {
                c.reset();
                self.restarted();
                Ok(self.place())
            }
            "options" => {
                if let Some(v) = a["rewind"].as_bool() {
                    self.rewind.enabled = v;
                    if !v {
                        self.rewind.reset();
                    }
                }
                if let Some(v) = a["mutedVoices"].as_u64() {
                    c.board.sound.muted = v as u16 & 0x3F;
                }
                if let Some(v) = a["hiddenLayers"].as_u64() {
                    c.board.video.hidden = v as u8 & 15;
                }
                if let Some(v) = a["logPicture"].as_bool() {
                    c.board.video.log_changes = v;
                }
                Ok(json!({"rewind": self.rewind.enabled, "mutedVoices": c.board.sound.muted, "hiddenLayers": c.board.video.hidden, "logPicture": c.board.video.log_changes}))
            }
            // What was written to the video chip in the last frame, and where the beam was.
            "picture_log" => {
                if !c.board.video.log_changes {
                    c.board.video.log_changes = true;
                    return Ok(json!({"on": true, "changes": []}));
                }
                let max = a["max"].as_u64().unwrap_or(2000) as usize;
                let v: Vec<Value> = c.board.video.last_changes.iter().take(max).map(|x| {
                    let at = x.address as u32;
                    json!({"line": x.line, "dot": x.dot, "name": names::hardware(at), "address": at, "value": x.value, "dma": x.dma})
                }).collect();
                Ok(json!({"on": true, "changes": v, "total": c.board.video.last_changes.len()}))
            }
            "save_picture" => {
                let (w, _, px) = inspect::picture(c, a["what"].as_str().unwrap_or("screen"), a)?;
                std::fs::write(text(a, "path")?, png::encode(&px, w, 1, 1)).map_err(|e| e.to_string())?;
                Ok(json!({"width": w, "height": px.len() / w.max(1)}))
            }
            "keep" => {
                let n = a["name"].as_str().unwrap_or("snapshot").to_string();
                self.snapshots.insert(n.clone(), Kept { state: c.save_state(), at: c.board.now });
                Ok(json!({"name": n, "seconds": self.console.seconds()}))
            }
            "restore" => {
                let n = a["name"].as_str().unwrap_or("snapshot");
                let state = self.snapshots.get(n).ok_or(format!("There’s no snapshot called “{n}”."))?.state.clone();
                self.load_state(&state)?;
                Ok(self.place())
            }
            "snapshots" => {
                let hz = HZ as f64;
                Ok(self.snapshots.iter().map(|(n, k)| json!({"name": n, "seconds": k.at as f64 / hz})).collect())
            }
            "input" => {
                if let Some(l) = a["buttons"].as_array() {
                    let l: Vec<&str> = l.iter().filter_map(|b| b.as_str()).collect();
                    let buttons = crate::console::buttons(&l)?;
                    self.input(buttons);
                }
                Ok(json!({"buttons": BUTTONS.iter().enumerate().filter(|(i, _)| self.console.board.buttons >> i & 1 != 0).map(|x| *x.1).collect::<Vec<_>>()}))
            }
            "save_ram" => {
                let d = self.save();
                if d.is_empty() {
                    return Err("The game hasn’t saved anything.".into());
                }
                std::fs::write(text(a, "path")?, &d).map_err(|e| e.to_string())?;
                Ok(json!({"size": d.len()}))
            }
            "load_ram" => {
                let b = std::fs::read(text(a, "path")?).map_err(|e| e.to_string())?;
                if !self.load_ram(&b) {
                    return Err("That isn’t something saved from this cartridge.".into());
                }
                Ok(json!({"size": b.len()}))
            }
            "clear_ram" => {
                c.board.flash.restore();
                c.power_cycle();
                self.restarted();
                Ok(self.place())
            }
            "save_rom" => {
                std::fs::write(text(a, "path")?, &c.board.cart.rom).map_err(|e| e.to_string())?;
                Ok(json!({"size": self.console.board.cart.rom.len()}))
            }
            _ => Err(format!("There’s no “{name}” command.")),
        }
    }

    fn cartridge(&self) -> Value {
        let mut v = inspect::cart(&self.console.board.cart);
        v["path"] = json!(self.path.to_string_lossy());
        v["assembled"] = json!(self.source.is_some());
        v
    }

    fn status(&self) -> Value {
        let c = &self.console;
        let b = &c.board;
        let pc = c.cpu.pc;
        json!({
            "cartridge": self.cartridge(), "seconds": c.seconds(), "cycles": b.now, "frame": b.video.frame_number, "pc": pc, "place": self.symbols.describe(pc), "crashed": c.crashed(),
            "width": b.video.frame.width, "height": b.video.frame.height, "refresh": b.refresh_rate(), "model": if c.setup.colour { "colour" } else { "grey" }, "bios": if c.setup.bios.is_some() { "own" } else { "macpocket" }, "off": self.off(), "breakpoints": self.debug.breakpoints.len(), "symbols": self.symbols.len(),
            "canRewindSeconds": self.rewind.oldest().map_or(0.0, |o| (b.now.saturating_sub(o)) as f64 / HZ as f64),
        })
    }

    /// Why it's switched itself off, if it has.
    fn off(&self) -> Option<&'static str> {
        let c = &self.console;
        c.crashed().then(|| match c.cpu.vector { 0x24 => "The game stopped answering, and the watchdog switched the console off.", 0x08 => "The game went wrong, and the console switched itself off.", _ => "The game switched the console off." })
    }

    fn instruction(&self, at: u32) -> disasm::Instruction {
        let b = &self.console.board;
        disasm::disassemble(at, &|a| b.peek8(a), &|a| self.symbols.label(a))
    }

    /// Where it's stopped, for the ends of steps.
    fn place(&self) -> Value {
        let c = &self.console;
        let pc = c.cpu.pc;
        let l = self.symbols.line(pc);
        json!({"pc": pc, "place": self.symbols.describe(pc), "instruction": self.instruction(pc).text, "seconds": c.seconds(), "cycles": c.board.now, "frame": c.board.video.frame_number, "file": l.map(|l| l.0), "line": l.map(|l| l.1)})
    }

    /// A number, or an expression that makes one.
    fn number(&self, a: &Value, key: &str) -> Result<u32, String> {
        match &a[key] {
            Value::Number(n) => n.as_i64().map(|v| v as u32).ok_or(format!("“{key}” should be a whole number.")),
            Value::String(s) => Ok(expr::eval(s, &View { c: &self.console, symbols: &self.symbols })? as u32),
            _ => Err(format!("It needs “{key}”.")),
        }
    }
    fn number_or(&self, a: &Value, key: &str, or: u32) -> Result<u32, String> {
        if a[key].is_null() { Ok(or) } else { self.number(a, key) }
    }

    /// Bytes as `hex`, `text`, or a `value` of a `size`.
    fn bytes(&self, a: &Value) -> Result<Vec<u8>, String> {
        if let Some(h) = a["hex"].as_str() {
            return unhex(h).ok_or("That isn’t hex bytes.".into());
        }
        if let Some(t) = a["text"].as_str() {
            return Ok(t.as_bytes().to_vec());
        }
        let v = self.number(a, "value").map_err(|_| "It needs “hex”, “text” or a “value”.")?;
        let n = self.number_or(a, "size", if v > 0xFFFF { 4 } else if v > 0xFF { 2 } else { 1 })?;
        if !(1..=4).contains(&n) {
            return Err("The size can be 1 to 4 bytes.".into());
        }
        Ok(v.to_le_bytes()[..n as usize].to_vec())
    }

    /// Reads one of the machine's memories: they're not all where the processor can see them.
    fn peek_in(&self, space: &str, at: u32, out: &mut [u8]) -> Result<(), String> {
        let b = &self.console.board;
        let at = at as usize;
        let from = |d: &[u8], out: &mut [u8]| out.iter_mut().enumerate().for_each(|(i, o)| *o = d.get(at + i).copied().unwrap_or(0));
        match space {
            "cpu" => self.peek(at as u32, out),
            "ram" => from(&b.ram[..], out),
            "video" => from(&b.video.mem[..], out),
            "sound" => from(&b.zram[..], out),
            "rom" => from(&b.cart.rom, out),
            "flash" => out.iter_mut().enumerate().for_each(|(i, o)| *o = b.flash.byte(&b.cart.rom, at + i)),
            _ => return Err(format!("“{space}” isn’t one of its memories: they’re {}.", SPACES.join(", "))),
        }
        Ok(())
    }
    fn poke_in(&mut self, space: &str, at: u32, d: &[u8]) -> Result<(), String> {
        let b = &mut self.console.board;
        let at = at as usize;
        let size = match space {
            "cpu" => return if self.write(at as u32, d) { Ok(()) } else { Err("There’s no memory there that can be changed.".into()) },
            "ram" => b.ram.len(),
            "video" => b.video.mem.len(),
            "sound" => b.zram.len(),
            "rom" => b.cart.rom.len(),
            "flash" => b.cart.size() as usize,
            _ => return Err(format!("“{space}” isn’t one of its memories: they’re {}.", SPACES.join(", "))),
        };
        if at + d.len() > size {
            return Err(format!("That’s past the end: there are {size} bytes."));
        }
        let cart = b.cart.clone();
        for (i, v) in d.iter().enumerate().map(|(i, v)| (at + i, *v)) {
            match space {
                "ram" => b.ram[i] = v,
                "video" => b.video.poke(i, v),
                "sound" => b.zram[i] = v,
                "rom" => Arc::make_mut(&mut b.cart).rom[i] = v,
                _ => b.flash.set(&cart.rom, i, v),
            }
        }
        self.changed();
        Ok(())
    }

    pub fn write(&mut self, at: u32, b: &[u8]) -> bool {
        let ok = b.iter().enumerate().all(|(i, v)| self.console.board.poke8(at.wrapping_add(i as u32), *v));
        self.changed();
        ok
    }

    /// Looks through the console's memory, and the cartridge's.
    fn search(&self, a: &Value) -> Answer {
        let want = self.bytes(a)?;
        if want.is_empty() {
            return Err("What for?".into());
        }
        let max = self.number_or(a, "max", 100)? as usize;
        let b = &self.console.board;
        let mut found: Vec<u32> = Vec::new();
        if let Some(l) = a["within"].as_array() {
            // Narrowing down an earlier search.
            found.extend(l.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).filter(|x| want.iter().enumerate().all(|(i, w)| b.peek8(x + i as u32) == *w)));
        } else {
            let mut look = |d: &[u8], at: &dyn Fn(usize) -> u32| {
                for i in 0..(d.len() + 1).saturating_sub(want.len()) {
                    if d[i] == want[0] && d[i..i + want.len()] == want[..] {
                        found.push(at(i));
                    }
                }
            };
            look(&b.ram[..], &|i| RAM + i as u32);
            look(&b.zram[..], &|i| SOUND + i as u32);
        }
        let total = found.len();
        found.truncate(max);
        Ok(json!({"addresses": found, "total": total}))
    }

    fn disassemble(&self, a: &Value) -> Answer {
        let c = &self.console;
        if a["cpu"].as_str() == Some("sound") {
            let b = &c.board;
            let mut at = (self.number_or(a, "address", b.z80.pc as u32)? & 0xFFFF) as u16;
            let peek = |a: u16| b.zram.get(a as usize).copied().unwrap_or(0xFF);
            // (The names are for where the main processor finds them. Past the memory, nothing has one.)
            let place = |a: u32| if a < 0x1000 { SOUND + a } else { u32::MAX };
            let mut last = None;
            return Ok((0..self.number_or(a, "count", 32)?.min(4096)).map(|_| {
                let i = z80dis::disassemble(at, &peek, &|a| self.symbols.label(place(a)));
                let mut v = json!({"address": at, "hex": spaced(&i.bytes), "current": at == b.z80.pc, "text": i.text, "target": i.target});
                if let Some(s) = self.symbols.exact(place(at as u32)) {
                    v["symbol"] = json!(s);
                }
                let l = self.symbols.line(place(at as u32));
                if let Some(l) = l.filter(|_| l != last) {
                    (v["file"], v["line"]) = (json!(l.0), json!(l.1));
                }
                last = l;
                at = at.wrapping_add(i.bytes.len() as u16);
                v
            }).collect());
        }
        let pc = c.cpu.pc;
        let target = self.number_or(a, "address", pc)? & 0xFF_FFFF;
        let mut at = target;
        let before = self.number_or(a, "before", 0)?.min(4096) as usize;
        let count = self.number_or(a, "count", 32)?.min(4096) as usize;
        if before > 0 {
            // Instructions are of any length: start well before, and it falls into step. From wherever comes out right, that is, if any does.
            let far = (before as u32 * 4 + 14).min(target);
            let mut best: Vec<u32> = vec![];
            for off in 0..14.min(far + 1) {
                let (mut starts, mut q) = (vec![], target - far + off);
                while q < target {
                    starts.push(q);
                    q += self.instruction(q).length();
                }
                if q == target || best.is_empty() {
                    best = starts;
                }
                if q == target {
                    break;
                }
            }
            at = best[best.len().saturating_sub(before)..].first().copied().unwrap_or(at);
        }
        let mut last = None;
        let mut out: Vec<Value> = vec![];
        for _ in 0..count {
            let i = self.instruction(at);
            let (mut n, mut text) = (i.bytes.len(), i.text.clone());
            // (If it never fell into step, make it. And what isn't memory isn't instructions.)
            let short = target.wrapping_sub(at) as usize;
            if at < target && short < n {
                n = short;
                text = format!("db      {}", i.bytes[..n].iter().map(|b| format!("${b:02x}")).collect::<Vec<_>>().join(","));
            }
            if !c.board.is_memory(at) {
                (n, text) = (1, "—".into());
            }
            let mut v = json!({"address": at, "hex": spaced(&i.bytes[..n]), "current": at == pc, "text": text});
            if let Some(s) = self.symbols.exact(at) {
                v["symbol"] = json!(s);
            }
            if let Some(l) = self.symbols.line(at) {
                if last != Some(l) {
                    v["file"] = json!(l.0);
                    v["line"] = json!(l.1);
                }
                last = Some(l);
            }
            if let Some(t) = i.target {
                v["target"] = json!(t);
            }
            let here = c.board.canonical(at);
            if let Some(b) = self.debug.breakpoints.iter().find(|b| b.kind == Kind::Execute && here.wrapping_sub(c.board.canonical(b.address)) < b.length) {
                v["breakpoint"] = json!(b.id);
                v["breakpointEnabled"] = json!(b.enabled);
            }
            if let Some(p) = self.debug.profile.get(&at) {
                v["count"] = json!(p.1);
                v["cycles"] = json!(p.0);
            }
            if at == pc {
                if let Some(t) = self.about(&i) {
                    v["note"] = json!(t);
                }
            }
            out.push(v);
            at = at.wrapping_add(n as u32) & 0xFF_FFFF;
        }
        Ok(json!(out))
    }

    /// What's at the address the instruction about to run uses.
    fn about(&self, i: &disasm::Instruction) -> Option<String> {
        let c = &self.console;
        let (at, n) = match i.address {
            Some(a) => a,
            None => {
                // `(xhl+8)`, `(-xsp)`, `(xix+wa)` and so on.
                let from = i.text.find('(')?;
                let t = &i.text[from + 1..from + i.text[from..].find(')')?];
                let t = t.split(':').next()?;
                let value = |n: &str| crate::isa::register(n).map(|r| (c.cpu.get(r.0, r.1), r.1));
                let mut words = i.text.split_whitespace();
                let name = words.next()?;
                // As big as the register it's to do with; or else, by the instruction's name.
                let other = i.text[8.min(i.text.len())..].split(',').find_map(|p| crate::isa::register(p.trim())).map(|r| r.1);
                let n = other.unwrap_or(if name.ends_with('w') { 2 } else { 1 });
                let at = if let Some(r) = t.strip_prefix('-') {
                    value(r)?.0.wrapping_sub(n)
                } else {
                    let cut = t.find(['+', '-']).unwrap_or(t.len());
                    let base = value(&t[..cut])?.0;
                    let rest = &t[cut..];
                    let more = rest.trim_start_matches(['+', '-']);
                    let d = match more {
                        "" => 0,
                        m => match value(m) { Some((v, 1)) => v as u8 as i8 as u32, Some((v, _)) => v as i16 as u32, None => expr::number(m).or_else(|| u32::from_str_radix(m.strip_prefix('$')?, 16).ok().map(i64::from))? as u32 },
                    };
                    if rest.starts_with('-') && !more.is_empty() { base.wrapping_sub(d) } else { base.wrapping_add(d) }
                };
                if i.is_call || matches!(name, "jp" | "lda" | "ret") {
                    return None;
                }
                (at, n)
            }
        };
        (i.target != Some(at)).then(|| format!("{} = ${:0w$X}", self.symbols.name(at & 0xFF_FFFF), debug::read(&c.board, at, n), w = n as usize * 2))
    }

    /// Conditions are tried once, so mistakes show now and not later.
    fn check(&self, a: &Value) -> Result<(), String> {
        match a["condition"].as_str() {
            Some(s) if !s.is_empty() => {
                let r = expr::eval(s, &View { c: &self.console, symbols: &self.symbols });
                r.map(|_| ()).or_else(|e| if e.contains("zero") { Ok(()) } else { Err(e) })
            }
            _ => Ok(()),
        }
    }

    fn add_breakpoint(&mut self, a: &Value) -> Answer {
        let k = a["kind"].as_str().unwrap_or("execute");
        let kind = KINDS.iter().find(|x| x.0 == k).map(|x| x.1).ok_or(format!("“{k}” isn’t a kind of breakpoint: {}.", KINDS.map(|k| k.0).join(", ")))?;
        self.check(a)?;
        let address = match kind {
            Kind::Crash => self.number_or(a, "address", 0)?.min(255),
            Kind::Interrupt => match a["source"].as_str() {
                Some(s) if s.is_empty() || s == "any" => 0,
                Some(s) => names::INTERRUPTS.iter().find(|x| x.1.eq_ignore_ascii_case(s)).ok_or(format!("“{s}” isn’t an interrupt: it’s any, {}.", names::INTERRUPTS.map(|i| i.1).join(", ")))?.2 as u32,
                _ => self.number_or(a, "address", 0)?.min(255),
            },
            _ => match (a["file"].as_str(), a["line"].as_u64()) {
                (Some(f), Some(l)) => self.symbols.line_address(f, l as u32).ok_or(format!("No code came from line {l} of {f}."))?.0,
                _ => self.number(a, "address")? & 0xFF_FFFF,
            },
        };
        if kind == Kind::Execute && !self.console.board.is_memory(address) {
            return Err(format!("No code can run at ${address:06X}."));
        }
        let length = self.number_or(a, "length", 1)?;
        let id = {
            let b = self.debug.add(kind, address, length);
            set(b, a);
            b.id
        };
        self.debug.refresh(&mut self.console.board);
        let b = self.debug.breakpoints.iter().find(|b| b.id == id).unwrap();
        Ok(self.describe(b))
    }

    fn describe(&self, b: &Breakpoint) -> Value {
        let kind = KINDS.iter().find(|k| k.1 == b.kind).unwrap().0;
        let place = match b.kind {
            Kind::Interrupt if b.address == 0 => "any interrupt".into(),
            Kind::Interrupt => names::vector(b.address as u8),
            Kind::Crash if b.address == 0 => "anything that’s gone wrong".into(),
            Kind::Crash => names::vector(b.address as u8),
            Kind::Scanline => format!("line {} of the picture", b.address),
            _ => self.symbols.name(b.address),
        };
        let l = if b.kind == Kind::Execute { self.symbols.line(b.address) } else { None };
        json!({
            "id": b.id, "kind": kind, "address": b.address, "length": b.length, "place": place, "condition": b.condition, "log": b.log, "ignore": b.ignore,
            "hits": b.hits, "enabled": b.enabled, "file": l.map(|l| l.0), "line": l.map(|l| l.1),
        })
    }

    /// Sets what to run to. The machine then has to be run: it stops when it's there.
    fn step(&mut self, a: &Value) -> Answer {
        let c = &self.console;
        let (pc, sp) = (c.cpu.pc, c.cpu.r[SP]);
        let n = self.number_or(a, "count", 1)?.max(1) as u64;
        let line = self.symbols.line(pc).map(|(f, l)| (f.to_string(), l));
        let i = self.instruction(pc);
        let goal = match a["kind"].as_str().unwrap_or("into") {
            "into" => Goal::Instructions(n),
            // (And a loop to itself is gone past.)
            "over" if i.is_call || i.text.starts_with("djnz") && i.target == Some(pc) => Goal::At { pc: pc.wrapping_add(i.length()), sp },
            "over" => Goal::Instructions(1),
            "out" => {
                let stack = debug::call_stack(c);
                Goal::Out(stack.get(1).ok_or("It’s not clear where this returns to.")?.sp)
            }
            "frame" => Goal::Frame(c.board.video.frame_number + n),
            "scanline" => {
                let line = match a["line"].as_u64() {
                    Some(l) => l as u16,
                    None => c.board.video.line + n as u16,
                };
                Goal::Scanline(line % crate::video::LINES, c.board.now)
            }
            "interrupt" => Goal::Interrupt(c.cpu.interrupts),
            "to" => Goal::At { pc: self.number(a, "address")?, sp: 0 },
            k @ ("line" | "line_over") => match line {
                Some((file, line)) => Goal::Line { file, line, over: k == "line_over", away: None },
                None => return self.step(&json!({"kind": if k == "line" { "into" } else { "over" }})),
            },
            k => return Err(format!("“{k}” isn’t a kind of step.")),
        };
        self.debug.goal = Some(goal);
        self.debug.pass = self.console.board.now;
        Ok(Value::Null)
    }

    fn trace(&mut self, a: &Value) -> Answer {
        if let Some(on) = a["on"].as_bool() {
            if on && !self.debug.trace_on {
                self.debug.trace.clear();
            }
            self.debug.trace_on = on;
        }
        let n = self.number_or(a, "count", 100)? as usize;
        let d = &self.debug;
        let lines: Vec<Value> = d.trace.iter().skip(d.trace.len().saturating_sub(n)).map(|t| {
            let i = disasm::disassemble(t.pc, &|a| t.op[a.wrapping_sub(t.pc) as usize % 8], &|a| self.symbols.label(a));
            let r = ["WA", "BC", "DE", "HL", "IX", "IY", "IZ", "SP"].iter().zip(t.r).map(|(n, v)| format!("{n} {v:08X}")).collect::<Vec<_>>().join("  ") + &format!("  SR {:04X}", t.sr);
            json!({"address": t.pc, "hex": spaced(&i.bytes), "cycle": t.at, "text": i.text, "place": self.symbols.describe(t.pc), "registers": r})
        }).collect();
        Ok(json!({"on": d.trace_on, "lines": lines, "kept": d.trace.len()}))
    }

    fn profile(&mut self, a: &Value) -> Answer {
        if flag(a, "clear") {
            self.debug.profile.clear();
        }
        if let Some(on) = a["on"].as_bool() {
            self.debug.profile_on = on;
        }
        let d = &self.debug;
        let total: u64 = d.profile.values().map(|p| p.0).sum();
        let max = self.number_or(a, "max", 40)? as usize;
        // By routine: each symbol's, or without symbols, each 256 bytes.
        let mut by: BTreeMap<u32, (u64, u64, String)> = BTreeMap::new();
        for (&at, &(n, count)) in &d.profile {
            let (key, name) = match self.symbols.at(at) {
                Some((s, off)) => (at - off, s.to_string()),
                None => (at & !0xFF, format!("${:06X}", at & !0xFF)),
            };
            let e = by.entry(key).or_insert((0, 0, name));
            e.0 += n;
            e.1 += count as u64;
        }
        let mut v: Vec<_> = by.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1 .0));
        let functions: Vec<Value> = v.iter().take(max).map(|(at, (n, count, name))| json!({
            "address": at, "name": name, "cycles": n, "instructions": count, "percent": *n as f64 * 100.0 / total.max(1) as f64,
        })).collect();
        Ok(json!({"on": d.profile_on, "cycles": total, "functions": functions}))
    }
}

pub const SPACES: [&str; 6] = ["cpu", "ram", "video", "sound", "rom", "flash"];

/// Commands that don't need a machine.
pub fn lone_command(name: &str, a: &Value) -> Answer {
    match name {
        // What a file is: a ROM, or a program's source.
        "look" => {
            let p = Path::new(text(a, "path")?);
            if is_source(p) {
                let mut v = inspect::cart(&build(p)?.1);
                v["assembled"] = json!(true);
                return Ok(v);
            }
            Ok(inspect::cart(&Cart::open(p)?))
        }
        "build" => {
            let (made, cart) = build(Path::new(text(a, "path")?))?;
            std::fs::write(text(a, "to")?, &cart.rom).map_err(|e| e.to_string())?;
            Ok(json!({"size": cart.rom.len(), "labels": made.labels.len()}))
        }
        "buttons" => Ok(json!(BUTTONS)),
        _ => Err(format!("There’s no “{name}” command, without a cartridge in.")),
    }
}

fn set(b: &mut Breakpoint, a: &Value) {
    if let Some(s) = a["condition"].as_str() {
        b.condition = s.trim().into();
    }
    if let Some(s) = a["log"].as_str() {
        b.log = s.into();
    }
    if let Some(n) = a["ignore"].as_u64() {
        b.ignore = n as u32;
    }
    if let Some(v) = a["enabled"].as_bool() {
        b.enabled = v;
    }
    if let Some(v) = a["hits"].as_u64() {
        b.hits = v as u32;
    }
}

fn reason(r: &Reason) -> Value {
    json!({"kind": r.kind, "text": r.text, "breakpoint": r.breakpoint})
}
fn text<'a>(a: &'a Value, key: &str) -> Result<&'a str, String> {
    a[key].as_str().ok_or(format!("It needs “{key}”."))
}
fn flag(a: &Value, key: &str) -> bool {
    a[key].as_bool().unwrap_or(false)
}
fn spaced(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02X}")).collect()
}
pub fn unhex(s: &str) -> Option<Vec<u8>> {
    let d: Vec<u8> = s.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    (d.len() % 2 == 0).then(|| d.chunks(2).map(|p| p[0] << 4 | p[1]).collect())
}
