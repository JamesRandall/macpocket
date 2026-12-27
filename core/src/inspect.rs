//! The machine described as JSON, for the debugger and for agents; and its video memory as pictures.

use crate::board::HZ;
use crate::cart::Cart;
use crate::console::{Console, BUTTONS};
use crate::cpu::{short, SP};
use crate::flash::Doing;
use crate::isa::register_name;
use crate::names::INTERRUPTS;
use crate::sound::{LEFT, RIGHT, VOICES};
use crate::video::{self, Video, HEIGHT, WIDTH};
use serde_json::{json, Value};

pub fn registers(c: &Console) -> Value {
    let z = &c.cpu;
    let s = &c.board.z80;
    let r = |n: &str, v: u32, bits: u32| json!({"name": n, "value": v, "bits": bits});
    // (A dash is a bit that doesn't mean anything.)
    let letters = |v: u32, names: &str| names.chars().enumerate().filter(|(_, c)| *c != '-').map(|(i, c)| if v >> (names.len() - 1 - i) & 1 != 0 { c.to_ascii_uppercase() } else { c }).collect::<String>();
    let main: Vec<Value> = (0..8).map(|n| short(n, 4)).map(|c| r(&register_name(c, 4).unwrap().to_uppercase(), z.get(c, 4), 32)).chain([r("PC", z.pc, 24), r("SR", z.sr() as u32, 16)]).collect();
    let banks: Vec<Value> = (0..4u8).map(|b| json!({"bank": b, "current": b == z.bank, "registers": (0..4u8).map(|i| { let c = b << 4 | i << 2; r(&register_name(c, 4).unwrap().to_uppercase(), z.get(c, 4), 32) }).collect::<Vec<_>>()})).collect();
    json!({
        "pc": z.pc, "sr": z.sr(), "sp": z.r[SP], "flags": letters(z.f as u32, "sz-h-vnc"), "otherFlags": letters(z.f2 as u32, "sz-h-vnc"), "bank": z.bank, "mask": z.mask, "halted": z.halted, "nesting": z.nesting,
        "instructions": z.instructions, "interrupts": z.interrupts, "exceptions": z.exceptions,
        "main": main, "banks": banks,
        "sound": [
            r("Z_PC", s.pc as u32, 16), r("Z_AF", s.af() as u32, 16), r("Z_BC", s.bc() as u32, 16), r("Z_DE", s.de() as u32, 16), r("Z_HL", s.hl() as u32, 16), r("Z_IX", s.ix as u32, 16), r("Z_IY", s.iy as u32, 16), r("Z_SP", s.sp as u32, 16),
        ],
        "soundFlags": letters(s.af() as u32 & 0xFF, "szyhxpnc"),
    })
}

pub fn hardware(c: &Console) -> Value {
    let b = &c.board;
    let v = &b.video;
    let m = &v.mem;
    let on = |bit: u8, v: u8| v >> bit & 1 != 0;
    let picture = json!({
        "colour": v.colour, "greyGame": v.greys(), "width": WIDTH, "height": HEIGHT, "refresh": b.refresh_rate(), "line": v.line, "lines": video::LINES, "dot": v.dot(b.now), "vblank": v.vblank(), "frame": v.frame_number,
        "window": [m[2], m[3], m[4], m[5]], "outside": v.pixel((video::OUTSIDE + (m[0x12] as usize & 7) * 2) as u16), "background": v.pixel(v.background()), "backgroundOn": v.background() != 0,
        "offset": [m[0x20], m[0x21]], "inverted": on(7, m[0x12]), "overrun": v.over, "vblankInterrupt": on(7, m[0]), "linePulses": on(6, m[0]), "hidden": v.hidden,
    });
    let planes: Vec<Value> = (0..2usize).map(|i| json!({
        "name": format!("Plane {}", i + 1), "address": 0x9000 + i * 0x800, "scroll": [m[0x32 + i * 2], m[0x33 + i * 2]], "front": on(7, m[0x30]) == (i == 1), "hidden": v.hidden >> i & 1 != 0,
    })).collect();
    let timers: Vec<Value> = (0..4usize).map(|n| {
        let mode = b.io[[0x24, 0x28][n / 2]];
        let clock = mode >> (n % 2 * 2) & 3;
        json!({
            "timer": n, "on": on(n as u8, b.io[0x20]) && on(7, b.io[0x20]) || on(n as u8, b.io[0x20]) && n == 0 && clock == 0, "count": b.counters[n], "limit": b.limit(n), "mode": (["8 bits", "16 bits", "pulses", "pulses, 8 bits"][mode as usize >> 6]),
            "clock": ([[["lines", "", "Z80"][n.min(2)], "48 kHz", "12 kHz", "3 kHz"], ["the timer before", "48 kHz", "3 kHz", "188 Hz"]][n % 2][clock as usize]),
        })
    }).collect();
    let started = |v: u8| INTERRUPTS.iter().find(|i| v != 0 && i.2 / 4 == v & 0x1F).map(|i| i.0);
    let dma: Vec<Value> = c.cpu.dma.iter().enumerate().map(|(i, d)| json!({
        "channel": i, "from": d.from, "to": d.to, "count": d.count, "mode": (["to, going up", "to, going down", "from, going up", "from, going down", "fixed", "counting", "", ""][d.mode as usize >> 2 & 7]), "size": ([1, 2, 4, 4][d.mode as usize & 3]), "start": started(b.io[0x7C + i]),
    })).collect();
    let interrupts: Vec<Value> = INTERRUPTS.iter().map(|&(name, _, vector)| {
        let s = vector / 4;
        json!({"name": name, "vector": vector, "level": if s <= 9 { 7 } else { b.levels[s as usize] % 7 }, "waiting": b.pending >> s & 1 != 0})
    }).collect();
    let p = &b.sound.chip;
    let quiet = |i: usize, side: usize| 15 - p.quiet[side][i];
    let mut voices: Vec<Value> = (0..4usize).map(|i| json!({
        "voice": i, "name": VOICES[i], "kind": if i == 3 { "noise" } else { "tone" }, "left": quiet(i, LEFT), "right": quiet(i, RIGHT), "hz": p.hz(i), "period": if i < 3 { p.periods[i] } else { p.noise_period }, "white": i == 3 && p.noise & 4 != 0, "on": quiet(i, LEFT) | quiet(i, RIGHT) != 0, "muted": b.sound.muted >> i & 1 != 0,
    })).collect();
    voices.extend((0..2usize).map(|i| json!({
        "voice": 4 + i, "name": VOICES[4 + i], "kind": "dac", "level": b.sound.dac[i], "on": b.sound.dac[i] != 0x80, "muted": b.sound.muted >> (4 + i) & 1 != 0,
    })));
    let t = b.rtc.time(b.seconds());
    let chips: Vec<Value> = b.flash.chips.iter().filter(|c| c.size > 0).map(|c| json!({"size": c.size, "doing": match c.doing { Doing::Nothing if c.naming => "saying what it is", Doing::Nothing => "nothing", Doing::Writing => "writing", Doing::Wiping => "wiping" }})).collect();
    json!({
        "picture": picture, "planes": planes, "timers": timers, "dma": dma, "interrupts": interrupts,
        "watchdog": if b.watchdog() == u64::MAX { Value::Null } else { json!(b.watchdog().saturating_sub(b.now) as f64 / HZ as f64) },
        "clock": {"gear": b.io[0x80] & 7, "hz": HZ >> (b.io[0x80] & 7).min(4), "time": format!("{}{:02X}-{:02X}-{:02X} {:02X}:{:02X}:{:02X}", if t[0] >= 0x90 { 19 } else { 20 }, t[0], t[1], t[2], t[3], t[4], t[5]), "alarm": format!("{:02X} {:02X}:{:02X}", b.rtc.alarm[0], b.rtc.alarm[1], b.rtc.alarm[2]), "alarmOn": b.rtc.read(0, 0) & 2 != 0},
        "buttons": BUTTONS.iter().enumerate().filter(|(i, _)| b.buttons >> i & 1 != 0).map(|x| *x.1).collect::<Vec<_>>(),
        "z80": {"running": b.z_on, "pc": b.z80.pc, "halted": b.z80.halted, "mail": b.mail},
        "sound": {"on": b.sound.on, "voices": voices},
        "flash": {"chips": chips, "saved": b.flash.pages.len() * 8192},
    })
}

pub fn cart(c: &Cart) -> Value {
    json!({
        "title": c.title, "licence": c.licence, "code": format!("{:04X}", c.code), "version": c.version, "colour": c.colour, "start": c.start, "size": c.rom.len(), "chips": c.size(), "megabits": c.size() >> 17, "id": format!("{:08x}", c.id),
    })
}

pub fn sprites(c: &Console) -> Value {
    let v = &c.board.video;
    v.sprites().iter().enumerate().map(|(n, s)| {
        let near = |a: u8, size: usize| (a as usize) < size || a > 248;
        let priority = s.flags >> 3 & 3;
        json!({
            "number": n, "x": s.x, "y": s.y, "width": 8, "height": 8, "tile": s.tile, "address": 0xA000 + s.tile as u32 * 16, "palette": if v.greys() { s.flags >> 5 & 1 } else { s.palette }, "priority": priority, "flipX": s.flags & 0x80 != 0, "flipY": s.flags & 0x40 != 0,
            "chained": s.flags & 6 != 0, "chainedX": s.flags & 4 != 0, "chainedY": s.flags & 2 != 0, "visible": priority != 0 && near(s.x, WIDTH) && near(s.y, HEIGHT),
        })
    }).collect()
}

const CLEAR: u32 = 0;

/// A layer's colour, as it's seen. The grey games' two palettes are each chosen by a bit.
fn colour(v: &Video, layer: usize, palette: usize, c: usize) -> u32 {
    v.pixel(v.colour_of(layer, palette & 15, palette & 1 != 0, c))
}

/// Video memory as a picture: `tiles`, `map`, `sprites`, `sprite`, `palette` or `screen`. RGBA, clear where there's nothing.
pub fn picture(c: &Console, what: &str, a: &Value) -> Result<(usize, usize, Vec<u32>), String> {
    let v = &c.board.video;
    let number = |k: &str, or: u64| a[k].as_u64().unwrap_or(or) as usize;
    let tile = |out: &mut [u32], w: usize, at: (usize, usize), t: usize, flip: (bool, bool), layer: usize, palette: usize| {
        for (y, x) in (0..8).flat_map(|y| (0..8).map(move |x| (y, x))) {
            let k = v.tile_dot(t, if flip.0 { 7 - x } else { x }, if flip.1 { 7 - y } else { y });
            if k != 0 {
                out[(at.1 + y) * w + at.0 + x] = colour(v, layer, palette, k);
            }
        }
    };
    Ok(match what {
        "screen" => (v.frame.width, v.frame.height, v.frame.pixels.clone()),
        // Sprites', then each plane's: four palettes to a row, or a grey game's two.
        "palette" => {
            let (w, h) = if v.greys() { (8, 3) } else { (16, 12) };
            (w, h, (0..w * h).map(|i| colour(v, i / (w * h / 3), i % (w * h / 3) / 4, i % 4)).collect())
        }
        "tiles" => {
            let layer = match a["layer"].as_str().unwrap_or("plane1") { "sprites" => 0, "plane1" => 1, "plane2" => 2, l => return Err(format!("There’s no layer “{l}”: it’s sprites, plane1 or plane2.")) };
            let (first, columns) = (number("first", 0).min(511), number("columns", 16).clamp(1, 64));
            let rows = number("rows", (512 - first).div_ceil(columns) as u64).clamp(1, 512);
            let w = columns * 8;
            let mut out = vec![CLEAR; w * rows * 8];
            for t in 0..(columns * rows).min(512 - first) {
                tile(&mut out, w, (t % columns * 8, t / columns * 8), first + t, (false, false), layer, number("palette", 0));
            }
            (w, rows * 8, out)
        }
        "map" => {
            let n = match a["plane"].as_u64().map(|n| n.to_string()).as_deref().or(a["plane"].as_str()).unwrap_or("1") { "1" => 0, "2" => 1, p => return Err(format!("There’s no plane “{p}”: it’s 1 or 2.")) };
            let mut out = vec![CLEAR; 256 * 256];
            for (y, x) in (0..32).flat_map(|y| (0..32).map(move |x| (y, x))) {
                let e = v.word(video::MAPS + n * 0x800 + (y * 32 + x) * 2) as usize;
                tile(&mut out, 256, (x * 8, y * 8), e & 0x1FF, (e & 0x8000 != 0, e & 0x4000 != 0), n + 1, if v.greys() { e >> 13 & 1 } else { e >> 9 & 15 });
            }
            (256, 256, out)
        }
        "sprite" | "sprites" => {
            let all = v.sprites();
            let one = |out: &mut [u32], w: usize, n: usize, at: (usize, usize)| {
                let s = all[n];
                tile(out, w, at, s.tile as usize, (s.flags & 0x80 != 0, s.flags & 0x40 != 0), 0, if v.greys() { s.flags as usize >> 5 & 1 } else { s.palette as usize });
            };
            if what == "sprite" {
                let mut out = vec![CLEAR; 64];
                one(&mut out, 8, number("number", 0).min(63), (0, 0));
                (8, 8, out)
            } else {
                let mut out = vec![CLEAR; 128 * 32];
                (0..64).for_each(|n| one(&mut out, 128, n, (n % 16 * 8, n / 16 * 8)));
                (128, 32, out)
            }
        }
        _ => return Err(format!("There’s no picture of “{what}”: it’s screen, tiles, map, sprites, sprite or palette.")),
    })
}
