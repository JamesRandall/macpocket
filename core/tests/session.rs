//! The debugger, and the programs that come with it.

use pocket_core::board::HZ;
use pocket_core::cart::Cart;
use pocket_core::console::Stop;
use pocket_core::session::Session;
use serde_json::{json, Value};
use std::path::PathBuf;

const PROGRAMS: [&str; 4] = ["Hello.asm", "Harbour.asm", "Moth.asm", "Inchworm.asm"];

fn program(n: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/programs").join(n).to_string_lossy().into()
}
fn session(n: &str) -> Session {
    Session::new(&json!({"path": program(n)})).unwrap()
}
#[track_caller]
fn ask(s: &mut Session, name: &str, a: Value) -> Value {
    s.command(name, &a).unwrap_or_else(|e| panic!("{name}: {e}"))
}
fn frames(s: &mut Session, n: u64) {
    let end = s.console.board.video.frame_number + n;
    while s.console.board.video.frame_number < end {
        assert!(!s.console.crashed(), "it's switched itself off");
        s.run(10_000_000);
    }
}
/// Runs until the debugger stops it, and says why.
#[track_caller]
fn until(s: &mut Session) -> Value {
    for _ in 0..900 {
        if s.run(10_000_000) == Stop::Debugger {
            return ask(s, "stop_reason", Value::Null);
        }
    }
    panic!("it never stopped");
}
fn value(s: &mut Session, e: &str) -> i64 {
    ask(s, "evaluate", json!({"expression": e}))["value"].as_i64().unwrap()
}

#[test]
fn the_same_every_time() {
    for n in PROGRAMS {
        let run = || {
            let mut s = session(n);
            for f in 0..400u32 {
                s.input(if f == 150 { 0x10 } else if f > 160 { 1 << (f / 40 % 4) } else { 0 });
                frames(&mut s, 1);
            }
            assert!(s.console.board.sound.output.iter().any(|v| v.abs() > 500), "{n} has a tune");
            let p = s.console.board.video.frame.pixels.clone();
            assert!(p.iter().any(|v| *v != p[0]), "{n} has a picture");
            (s.console.save_state(), p, std::mem::take(&mut s.console.board.sound.output))
        };
        assert!(run() == run(), "{n}");
    }
}

/// Goes after the nearest lamp that's out, and sees the night out: then stays still until the bats have won.
#[test]
fn moth_can_be_played() {
    let mut s = session("Moth.asm");
    frames(&mut s, 60);
    s.input(0x10);
    frames(&mut s, 5);
    s.input(0);
    let symbol = |s: &Session, n: &str| s.symbols.address(n).unwrap();
    let (player, lamps) = (symbol(&s, "Player"), symbol(&s, "Lamps"));
    let mut dead = 0;
    while value(&mut s, "b[Night]") < 3 {
        let b = &s.console.board;
        let (x, y) = (b.peek16(player) as i16 as i32 / 16, b.peek16(player + 2) as i16 as i32 / 16);
        let many = b.peek8(symbol(&s, "Many")) as u32;
        let near = (0..many).map(|i| lamps + i * 4).filter(|a| b.peek8(a + 2) == 0).map(|a| (b.peek8(a) as i32 - 4 - x, b.peek8(a + 1) as i32 - y)).min_by_key(|(x, y)| x * x + y * y);
        let (dx, dy) = near.unwrap_or((0, 0));
        s.input((dy < -3) as u8 | ((dy > 3) as u8) << 1 | ((dx < -3) as u8) << 2 | ((dx > 3) as u8) << 3 | if dead % 200 == 199 { 0x10 } else { 0 });
        frames(&mut s, 1);
        dead += 1;
        assert!(dead < 9000 && value(&mut s, "b[Lives]") > 0, "it got to night {}", value(&mut s, "b[Night]"));
    }
    let score = value(&mut s, "w[Score]");
    assert!(score > 20);
    s.input(0);
    for _ in 0..9000 {
        frames(&mut s, 1);
        if value(&mut s, "b[Lives]") == 0 {
            break;
        }
    }
    frames(&mut s, 60);
    // The best score's kept: and it's there for the next time.
    let best = value(&mut s, "w[Best]");
    assert!(best >= score && !s.console.board.flash.save().is_empty());
    let kept = s.console.board.flash.save();
    let mut again = session("Moth.asm");
    assert!(again.load_ram(&kept));
    frames(&mut again, 60);
    assert_eq!(value(&mut again, "w[Best]"), best);
}

/// Finds its way to each leaf, to the third garden.
#[test]
fn inchworm_can_be_played() {
    let mut s = session("Inchworm.asm");
    frames(&mut s, 60);
    s.input(0x10);
    frames(&mut s, 5);
    let cells = s.symbols.address("Cells").unwrap() as usize - 0x4000;
    let mut stuck = 0;
    while value(&mut s, "b[Garden]") < 2 {
        let head = value(&mut s, "w[HeadAt]") as usize;
        let at: Vec<u8> = s.console.board.ram[cells..cells + 360].to_vec();
        // From each leaf outwards, how far everywhere is.
        let mut far = vec![999; 360];
        let mut list: Vec<usize> = (0..360).filter(|i| at[*i] == 6).collect();
        list.iter().for_each(|i| far[*i] = 0);
        let mut i = 0;
        while i < list.len() {
            for n in [list[i].wrapping_sub(20), list[i] + 20, list[i] - 1, list[i] + 1] {
                if n < 360 && far[n] == 999 && matches!(at[n], 0 | 6 | 7) {
                    far[n] = far[list[i]] + 1;
                    list.push(n);
                }
            }
            i += 1;
        }
        let ways = [head.wrapping_sub(20), head + 20, head.wrapping_sub(1), head + 1];
        let going = value(&mut s, "b[Going]") as usize;
        let best = (0..4).filter(|w| *w + 1 != [0, 2, 1, 4, 3][going] && ways[*w] < 360).min_by_key(|w| far[ways[*w]]).unwrap();
        s.input(1 << best);
        frames(&mut s, 1);
        stuck += 1;
        assert!(stuck < 9000, "garden {}, and {} leaves to go", value(&mut s, "b[Garden]"), value(&mut s, "b[Leaves]"));
    }
    assert!(value(&mut s, "w[Score]") >= 20);
}

#[test]
fn states_go_back_to_where_they_were() {
    let mut s = session("Harbour.asm");
    frames(&mut s, 40);
    s.run(30_000);
    let state = s.console.save_state();
    s.input(0x10);
    frames(&mut s, 30);
    let (after, picture) = (s.console.save_state(), s.console.board.video.frame.pixels.clone());
    s.load_state(&state).unwrap();
    s.input(0x10);
    frames(&mut s, 30);
    assert!(s.console.save_state() == after && s.console.board.video.frame.pixels == picture);
    let other = session("Hello.asm").console.save_state();
    assert!(s.load_state(&other).unwrap_err().contains("different"));
    assert!(s.console.save_state() == after);
}

#[test]
fn going_back() {
    let mut s = session("Moth.asm");
    for f in 0..240u32 {
        s.input(1 << (f / 30 % 5));
        frames(&mut s, 1);
    }
    let (now, state, picture) = (s.console.board.now, s.console.save_state(), s.console.board.video.frame.pixels.clone());
    assert!(ask(&mut s, "timeline", Value::Null)["snapshots"].as_array().unwrap().len() >= 7);
    ask(&mut s, "rewind", json!({"seconds": 2}));
    assert!(s.console.board.now < now - HZ * 19 / 10);
    // And forward again: exactly, what was held and all.
    ask(&mut s, "go_to", json!({"at": now}));
    assert!(s.console.board.now == now && s.console.save_state() == state, "it's all as it was");
    assert!(s.console.board.video.frame.pixels == picture, "and so's the picture");
    let ran = |s: &Session| s.console.cpu.instructions + s.console.cpu.interrupts;
    let before = ran(&s);
    ask(&mut s, "step", json!({"kind": "into", "count": 25}));
    until(&mut s);
    assert_eq!(ran(&s), before + 25);
    let there = (s.console.cpu.pc, s.console.cpu.r, s.console.board.now);
    ask(&mut s, "step", json!({"kind": "into"}));
    until(&mut s);
    ask(&mut s, "back", Value::Null);
    assert_eq!((s.console.cpu.pc, s.console.cpu.r, s.console.board.now), there);
    // Back to when something was last written.
    ask(&mut s, "add_breakpoint", json!({"kind": "write", "address": "Held"}));
    let r = ask(&mut s, "reverse_continue", Value::Null);
    assert!(r["reason"]["text"].as_str().unwrap().contains("to Held"), "{r}");
    assert!(s.console.board.now < there.2);
}

/// What's changed from outside is part of the past too.
#[test]
fn going_back_over_a_change() {
    let mut s = session("Moth.asm");
    frames(&mut s, 60);
    ask(&mut s, "assemble", json!({"address": "$6800", "source": "di\nld xwa,0\nloop: inc 1,xwa\njr loop", "write": true}));
    ask(&mut s, "set_register", json!({"name": "pc", "value": "$6800"}));
    ask(&mut s, "step", json!({"kind": "into", "count": 21}));
    until(&mut s);
    let a = |s: &Session| (s.console.cpu.pc, s.console.cpu.get(0xE0, 4));
    let there = a(&s);
    assert_eq!(there.1, 10);
    ask(&mut s, "back", json!({"count": 2}));
    assert_eq!(a(&s), (there.0, 9));
    ask(&mut s, "back", json!({"count": 19}));
    assert_eq!(s.console.cpu.pc, 0x6800);
}

#[test]
fn breakpoints() {
    let mut s = session("Moth.asm");
    // Its symbols and lines are known, from having been assembled.
    let b = ask(&mut s, "add_breakpoint", json!({"address": "Sky"}));
    assert!(b["file"].as_str().unwrap().ends_with("Moth.asm") && b["place"] == "Sky", "{b}");
    let r = until(&mut s);
    assert_eq!((r["breakpoint"].clone(), r["text"].clone()), (b["id"].clone(), json!("Reached Sky")));
    let calls = ask(&mut s, "call_stack", Value::Null);
    let names: Vec<&str> = calls.as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert!(names[0] == "Sky" && names[1].starts_with("Title"), "{names:?}");
    let clear = json!({"all": true});
    ask(&mut s, "delete_breakpoint", clear.clone());

    // Memory, from the processor, from micro DMA, and from the other processor.
    ask(&mut s, "add_breakpoint", json!({"kind": "write", "address": "Frame", "length": 2, "condition": "w[Frame] > 3"}));
    assert!(until(&mut s)["text"].as_str().unwrap().contains(" wrote $"));
    ask(&mut s, "delete_breakpoint", clear.clone());
    ask(&mut s, "add_breakpoint", json!({"kind": "read", "address": "Night1+20", "length": 2}));
    let t = until(&mut s)["text"].as_str().unwrap().to_string();
    assert!(t.contains("DMA"), "{t}");
    ask(&mut s, "delete_breakpoint", clear.clone());
    ask(&mut s, "add_breakpoint", json!({"kind": "write", "address": "$7F42"}));
    let t = until(&mut s)["text"].as_str().unwrap().to_string();
    assert!(t.starts_with("The Z80 wrote $"), "{t}");
    ask(&mut s, "delete_breakpoint", clear.clone());

    // A log point doesn't stop it; ignoring lets it pass; a line of the picture; an interrupt.
    ask(&mut s, "add_breakpoint", json!({"address": "Drift", "enabled": false}));
    ask(&mut s, "add_breakpoint", json!({"address": "DrawMoth", "log": "at {w[Player]} {xwa:x}"}));
    ask(&mut s, "add_breakpoint", json!({"address": "DrawMoth", "ignore": 3}));
    let from = s.console.board.video.frame_number;
    until(&mut s);
    assert!((3..=4).contains(&(s.console.board.video.frame_number - from)));
    assert_eq!(ask(&mut s, "log", Value::Null)["lines"].as_array().unwrap().len(), 4);
    ask(&mut s, "delete_breakpoint", clear.clone());
    ask(&mut s, "add_breakpoint", json!({"kind": "scanline", "address": 100}));
    until(&mut s);
    assert_eq!(s.console.board.video.line, 100);
    ask(&mut s, "delete_breakpoint", clear.clone());
    ask(&mut s, "add_breakpoint", json!({"kind": "interrupt", "source": "vblank"}));
    let r = until(&mut s);
    assert!((152..154).contains(&s.console.board.video.line), "{r}");
    ask(&mut s, "delete_breakpoint", clear);
    for bad in [json!({"address": "nowhere"}), json!({"address": 0x1_0000_0000u64}), json!({"address": "Main", "condition": "a +"}), json!({"kind": "odd"})] {
        assert!(s.command("add_breakpoint", &bad).is_err(), "{bad}");
    }
    // Something gone wrong.
    ask(&mut s, "add_breakpoint", json!({"kind": "crash"}));
    ask(&mut s, "assemble", json!({"address": "$6800", "source": "db 1", "write": true}));
    ask(&mut s, "set_register", json!({"name": "pc", "value": "$6800"}));
    let r = until(&mut s);
    assert!(r["text"].as_str().unwrap().starts_with("Something that isn’t an instruction"), "{r}");
}

#[test]
fn stepping() {
    let mut s = session("Moth.asm");
    ask(&mut s, "add_breakpoint", json!({"address": "Main"}));
    until(&mut s);
    ask(&mut s, "delete_breakpoint", json!({"all": true}));
    let source = std::fs::read_to_string(program("Moth.asm")).unwrap();
    let call = source.lines().position(|l| l.contains("call Copy")).unwrap() as u64 + 1;
    let mut step = |k: &str| {
        ask(&mut s, "step", json!({"kind": k}));
        until(&mut s);
        let v = ask(&mut s, "status", Value::Null);
        let line = ask(&mut s, "source_line", json!({"address": v["pc"]}))["line"].as_u64().unwrap_or(0);
        (v["place"].as_str().unwrap_or("").to_string(), line, s.console.cpu.r[pocket_core::cpu::SP])
    };
    let (p, line, sp) = step("line");
    let (_, next, _) = step("line_over");
    assert!(p.starts_with("Main+") && next == line + 1, "{p} {line} {next}");
    // Over a call, and into and out of one.
    let mut at = step("over");
    while at.1 != call {
        at = step("line_over");
        assert_eq!(at.2, sp);
    }
    assert_eq!(step("into").0, "Copy");
    let (p, l, s2) = step("out");
    assert!(p.starts_with("Main+") && l == call + 1 && s2 == sp, "{p} {l}");
    ask(&mut s, "step", json!({"kind": "scanline", "line": 30}));
    until(&mut s);
    assert_eq!(s.console.board.video.line, 30);
    let f = s.console.board.video.frame_number;
    ask(&mut s, "step", json!({"kind": "frame"}));
    until(&mut s);
    assert_eq!(s.console.board.video.frame_number, f + 1);
    ask(&mut s, "step", json!({"kind": "to", "address": "DrawMoth"}));
    until(&mut s);
    assert_eq!(s.symbols.describe(s.console.cpu.pc).unwrap(), "DrawMoth");
}

#[test]
fn looking_and_changing() {
    let mut s = session("Harbour.asm");
    frames(&mut s, 60);
    let v = ask(&mut s, "disassemble", json!({"address": "Copy", "count": 4, "before": 2}));
    let v = v.as_array().unwrap();
    assert!(v.len() == 4 && v[2]["symbol"] == "Copy" && v[2]["text"].as_str().unwrap().starts_with("ldirw"), "{v:?}");
    let v = ask(&mut s, "disassemble", json!({"cpu": "sound", "count": 3, "address": 0}));
    assert_eq!((v[0]["text"].as_str().unwrap().to_lowercase(), v.as_array().unwrap().len()), ("di".into(), 3));
    for n in ["registers", "hardware", "sprites", "status", "cartridge", "trace", "profile", "picture_log", "snapshots", "source_files"] {
        ask(&mut s, n, Value::Null);
    }
    let h = ask(&mut s, "hardware", Value::Null);
    assert!(h["clock"]["time"].as_str().unwrap().starts_with("1999-03-18 12:00:"), "{}", h["clock"]["time"]);
    assert_eq!((h["planes"].as_array().unwrap().len(), h["sound"]["voices"].as_array().unwrap().len(), h["timers"].as_array().unwrap().len(), h["dma"].as_array().unwrap().len()), (2, 6, 4, 4));
    ask(&mut s, "options", json!({"logPicture": true, "mutedVoices": 63, "hiddenLayers": 1}));
    frames(&mut s, 60);
    s.console.board.sound.output.clear();
    frames(&mut s, 5);
    assert!(s.console.board.sound.output.iter().all(|v| v.abs() < 8), "it's silent");
    assert!(ask(&mut s, "picture_log", Value::Null)["changes"].as_array().unwrap().iter().any(|c| c["dma"] == true && c["line"].as_u64().unwrap() > 20 && c["name"].is_string() && (0x8000..0xC000).contains(&c["address"].as_u64().unwrap())));
    // All of its memories.
    for (space, at) in [("video", 0x3000u32), ("sound", 0xE00), ("ram", 0x2000), ("cpu", 0x6100), ("rom", 0x1000), ("flash", 0x1000)] {
        if space != "flash" {
            ask(&mut s, "poke", json!({"space": space, "address": at, "hex": "0246"}));
        }
        assert_eq!(ask(&mut s, "peek", json!({"space": space, "address": at, "length": 2}))["hex"].as_str().unwrap().replace(' ', ""), "0246", "{space}");
    }
    assert!(s.command("poke", &json!({"space": "sound", "address": 0xFFF, "hex": "1234"})).is_err());
    assert!(s.command("poke", &json!({"address": 0x50_1234, "hex": "12"})).is_err());
    let f = ask(&mut s, "search", json!({"hex": "0246"}));
    assert!(f["addresses"].as_array().unwrap().contains(&json!(0x6100)));
    // A patch, and one for the Z80.
    ask(&mut s, "assemble", json!({"address": "$6800", "source": "ld wa,$1234\nloop: jr loop", "write": true}));
    assert_eq!(value(&mut s, "l[$6800]"), 0x6812_3430);
    ask(&mut s, "assemble", json!({"cpu": "sound", "address": "$E00", "source": "ld a,5\nloop: jr loop", "write": true}));
    assert_eq!(value(&mut s, "l[$7E00]"), 0xFE18_053Eu32 as i64);
    ask(&mut s, "set_register", json!({"name": "xiz", "value": 0x42}));
    assert_eq!(s.console.cpu.get(0xF8, 4), 0x42);
    // Profiling and tracing.
    ask(&mut s, "power_cycle", Value::Null);
    frames(&mut s, 60);
    ask(&mut s, "profile", json!({"on": true}));
    ask(&mut s, "trace", json!({"on": true}));
    frames(&mut s, 5);
    assert!(ask(&mut s, "profile", json!({"on": false}))["functions"].as_array().unwrap().iter().any(|f| f["name"].as_str().unwrap().starts_with("Ripple")));
    assert_eq!(ask(&mut s, "trace", json!({"on": false, "count": 10}))["lines"].as_array().unwrap().len(), 10);
    for what in ["screen", "tiles", "map", "palette", "sprites", "sprite"] {
        let p = pocket_core::inspect::picture(&s.console, what, &Value::Null).unwrap();
        assert_eq!(p.2.len(), p.0 * p.1, "{what}");
    }
    assert!(s.command("nonsense", &Value::Null).is_err());
}

#[test]
fn cartridges() {
    let p = pocket_core::asm::assemble_file(&PathBuf::from(program("Inchworm.asm")), &pocket_core::expr::Nothing).unwrap();
    let c = Cart::new(&p.rom().unwrap()).unwrap();
    assert_eq!((c.title.as_str(), c.colour), ("INCHWORM", false));
    // In a ZIP; and things that aren't cartridges.
    let mut zip = vec![];
    let rom = p.rom().unwrap();
    zip.extend(b"PK\x03\x04\x14\0\0\0\0\0\0\0\0\0\0\0\0\0");
    zip.extend((rom.len() as u32).to_le_bytes());
    zip.extend((rom.len() as u32).to_le_bytes());
    zip.extend(5u16.to_le_bytes());
    zip.extend(0u16.to_le_bytes());
    zip.extend(b"a.ngp");
    zip.extend(&rom);
    let at = zip.len() as u32;
    zip.extend(b"PK\x01\x02\x14\0\x14\0\0\0\0\0\0\0\0\0\0\0\0\0");
    zip.extend((rom.len() as u32).to_le_bytes());
    zip.extend((rom.len() as u32).to_le_bytes());
    zip.extend(5u16.to_le_bytes());
    zip.extend([0; 16]);
    zip.extend(b"a.ngp");
    let size = zip.len() as u32 - at;
    zip.extend(b"PK\x05\x06\0\0\0\0\x01\0\x01\0");
    zip.extend(size.to_le_bytes());
    zip.extend(at.to_le_bytes());
    zip.extend([0, 0]);
    let dir = std::env::temp_dir().join(format!("macpocket-zip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.zip"), &zip).unwrap();
    std::fs::write(dir.join("bad.ngc"), vec![0; 3000]).unwrap();
    let s = Session::new(&json!({"path": dir.join("a.zip").to_str().unwrap()})).unwrap();
    assert_eq!(s.console.board.cart.title, "INCHWORM");
    assert!(Session::new(&json!({"path": dir.join("bad.ngc").to_str().unwrap()})).is_err());
    assert!(Session::new(&json!({"path": dir.join("none.ngc").to_str().unwrap()})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
