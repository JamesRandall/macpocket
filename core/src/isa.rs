//! What the TLCS-900/H's registers and conditions are called: shared by the
//! assembler, the disassembler and the debugger.

use std::collections::HashMap;
use std::sync::OnceLock;

pub const CC: [&str; 16] = ["f", "lt", "le", "ule", "ov", "mi", "z", "c", "t", "ge", "gt", "ugt", "nov", "pl", "nz", "nc"];
/// Other names for the same.
const ALSO: [(&str, u8); 8] = [("pe", 4), ("po", 12), ("eq", 6), ("ne", 14), ("ult", 7), ("uge", 15), ("m", 5), ("p", 13)];
pub fn condition(s: &str) -> Option<u8> {
    let s = s.to_ascii_lowercase();
    CC.iter().position(|c| *c == s).map(|i| i as u8).or_else(|| ALSO.iter().find(|a| a.0 == s).map(|a| a.1))
}

/// A register by its code, of one, two or four bytes. None if there isn't one.
pub fn register_name(code: u8, bytes: u32) -> Option<String> {
    if code as u32 & (bytes - 1) != 0 {
        return None;
    }
    let i = (code >> 2 & 3) as usize;
    if code >= 0xF0 {
        let n = ["ix", "iy", "iz", "sp"][i];
        return Some(match (bytes, code & 3) { (4, _) => format!("x{n}"), (2, 0) => n.into(), (2, _) => format!("q{n}"), (_, 0) => format!("{n}l"), (_, 1) => format!("{n}h"), (_, 2) => format!("q{n}l"), _ => format!("q{n}h") });
    }
    let bank = code >> 4;
    let (after, plain) = match bank { 0xE => (String::new(), ""), 0xD => ("'".into(), ""), 0..=3 => (bank.to_string(), "r"), _ => return None };
    let n = ["wa", "bc", "de", "hl"][i];
    Some(match (bytes, code & 3) {
        (4, _) => format!("x{n}{after}"),
        (2, 0) => format!("{plain}{n}{after}"),
        (2, _) => format!("q{n}{after}"),
        (_, k) => format!("{}{}{after}", if k & 2 == 0 { plain } else { "q" }, &n[if k & 1 == 0 { 1..2 } else { 0..1 }]),
    })
}
/// A register's code and how many bytes, by its name.
pub fn register(name: &str) -> Option<(u8, u32)> {
    static ALL: OnceLock<HashMap<String, (u8, u32)>> = OnceLock::new();
    let all = ALL.get_or_init(|| [1, 2, 4].iter().flat_map(|&n| (0..=255u8).filter_map(move |c| register_name(c, n).map(|s| (s, (c, n))))).collect());
    if name.len() > 5 {
        return None;
    }
    all.get(&name.to_ascii_lowercase()).copied()
}

const CONTROLS: [(&str, u8, u32); 4] = [("dmas", 0, 4), ("dmad", 0x10, 4), ("dmac", 0x20, 2), ("dmam", 0x22, 1)];
pub fn control_name(code: u8, bytes: u32) -> Option<String> {
    if code == 0x3C && bytes == 2 {
        return Some("intnest".into());
    }
    CONTROLS.iter().find(|c| code & 0xF3 == c.1 && bytes == c.2).map(|c| format!("{}{}", c.0, code >> 2 & 3))
}
pub fn control(name: &str) -> Option<(u8, u32)> {
    let n = name.to_ascii_lowercase();
    if n == "intnest" {
        return Some((0x3C, 2));
    }
    let (base, i) = n.split_at_checked(4)?;
    let i: u8 = i.parse().ok().filter(|i| *i < 4)?;
    CONTROLS.iter().find(|c| c.0 == base).map(|c| (c.1 + i * 4, c.2))
}

/// Eight and more, as the first byte's low bits give them.
pub const ALU: [&str; 8] = ["add", "adc", "sub", "sbc", "and", "xor", "or", "cp"];
pub const SHIFTS: [&str; 8] = ["rlc", "rrc", "rl", "rr", "sla", "sra", "sll", "srl"];
pub const CARRY: [&str; 5] = ["andcf", "orcf", "xorcf", "ldcf", "stcf"];
pub const MULDIV: [&str; 4] = ["mul", "muls", "div", "divs"];
