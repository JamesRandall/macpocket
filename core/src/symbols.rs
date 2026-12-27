//! Names for addresses: programs' own, symbol files', the hardware's, and where source lines are.

use crate::names;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

#[derive(Default)]
pub struct Symbols {
    /// Several can be at one address: the last named wins.
    by_address: BTreeMap<u32, String>,
    by_name: HashMap<String, u32>,
    pub files: Vec<String>,
    /// Address, file, line; in order. Line 0 ends some code.
    lines: Vec<(u32, u32, u32)>,
}

impl Symbols {
    pub fn len(&self) -> usize {
        self.by_name.len()
    }
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
    pub fn clear(&mut self) {
        *self = Symbols::default();
    }
    pub fn add(&mut self, name: &str, address: u32) {
        self.by_name.insert(name.to_lowercase(), address);
        self.by_address.insert(address, name.into());
    }
    pub fn address(&self, name: &str) -> Option<u32> {
        // (A C compiler's names have an underscore before them.)
        let l = name.to_lowercase();
        self.by_name.get(&l).or_else(|| self.by_name.get(&format!("_{l}"))).copied().or_else(|| names::address(name))
    }
    pub fn exact(&self, a: u32) -> Option<&str> {
        self.by_address.get(&a).map(|s| s.as_str())
    }
    /// A name of its own, or the hardware's.
    pub fn label(&self, a: u32) -> Option<String> {
        self.exact(a).map(String::from).or_else(|| names::hardware(a))
    }
    /// The symbol an address is in, and how far.
    pub fn at(&self, a: u32) -> Option<(&str, u32)> {
        let (from, n) = self.by_address.range(..=a).next_back()?;
        (a - from < if a < 0x20_0000 { 0x200 } else { 0x4000 }).then_some((n, a - from))
    }
    /// "main", "main+$14".
    pub fn describe(&self, a: u32) -> Option<String> {
        self.at(a).map(|(s, off)| if off == 0 { s.into() } else { format!("{s}+${off:X}") }).or_else(|| names::hardware(a))
    }
    pub fn name(&self, a: u32) -> String {
        self.describe(a).unwrap_or(format!("${a:06X}"))
    }

    pub fn search(&self, text: &str, max: usize) -> Vec<(String, u32)> {
        let t = text.to_lowercase();
        let mut v: Vec<(String, u32)> = self.by_address.iter().map(|(a, n)| (n.clone(), *a)).chain(names::all()).filter(|s| s.0.to_lowercase().contains(&t)).collect();
        v.sort_by_key(|s| (s.0.to_lowercase() != t, !s.0.to_lowercase().starts_with(&t), s.1));
        v.truncate(max);
        v
    }

    pub fn line(&self, a: u32) -> Option<(&str, u32)> {
        let i = self.lines.partition_point(|l| l.0 <= a);
        let l = self.lines[..i].last()?;
        (l.2 != 0).then(|| (self.files[l.1 as usize].as_str(), l.2))
    }
    /// The first address of a line, or the next with any code.
    pub fn line_address(&self, file: &str, line: u32) -> Option<(u32, u32)> {
        let tail = |p: &str| p.rsplit(['/', ':']).next().unwrap_or(p).to_lowercase();
        let exact: Vec<u32> = (0..self.files.len() as u32).filter(|&i| self.files[i as usize] == file).collect();
        let files = if exact.is_empty() { (0..self.files.len() as u32).filter(|&i| tail(&self.files[i as usize]) == tail(file)).collect() } else { exact };
        self.lines.iter().filter(|l| files.contains(&l.1) && l.2 >= line && l.2 < line + 20).min_by_key(|l| (l.2, l.0)).map(|l| (l.0, l.2))
    }

    /// Takes in what's known of a program.
    pub fn take(&mut self, p: &crate::asm::Program) {
        for (n, a, place) in &p.labels {
            // (RS and EQU give names to memory, too. Otherwise a constant isn't the name of a place.)
            if *place || (0x4000..0x7000).contains(a) && self.exact(*a).is_none() {
                self.add(n, *a);
            } else {
                self.by_name.insert(n.to_lowercase(), *a);
            }
        }
        let base = self.files.len() as u32;
        self.files.extend(p.files.iter().cloned());
        let mut end = None;
        for l in &p.lines {
            if let Some(e) = end.filter(|e| *e != l.address) {
                self.lines.push((e, 0, 0));
            }
            self.lines.push((l.address, base + l.file as u32, l.line));
            end = Some(l.address + l.bytes.len() as u32);
        }
        if let Some(e) = end {
            self.lines.push((e, 0, 0));
        }
        for &(at, length, file, line) in &p.sound {
            self.lines.push((at, base + file as u32, line));
            self.lines.push((at + length, 0, 0));
        }
        self.lines.sort_by_key(|l| (l.0, l.2 == 0));
        // (Where one bit of code ends and another starts, it starts.)
        self.lines.dedup_by_key(|l| l.0);
    }

    /// Reads a symbol file: a name and an address to a line, however it's put.
    pub fn load(&mut self, path: &Path) -> Result<usize, String> {
        let b = std::fs::read(path).map_err(|e| e.to_string())?;
        let before = self.len();
        if b.starts_with(b"\x7FELF") {
            elf(&b).ok_or("It’s an ELF file, but not for this sort of processor.")?.into_iter().for_each(|(n, a)| self.add(&n, a));
        }
        for l in String::from_utf8_lossy(&b).lines() {
            if let Some((n, a)) = parse(l) {
                self.add(&n, a);
            }
        }
        if self.len() == before && before == 0 {
            return Err("There are no symbols in it.".into());
        }
        Ok(self.len() - before)
    }
}

/// The names in what a C compiler's linker made.
fn elf(b: &[u8]) -> Option<Vec<(String, u32)>> {
    let long = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let word = |at: usize| Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize);
    // (32 bits, the little end first.)
    if b.get(4..6)? != [1, 1] {
        return None;
    }
    let sections = long(32)? as usize;
    let mut out = vec![];
    for i in 0..word(48)? {
        let s = sections + i * word(46)?;
        if long(s + 4)? != 2 {
            continue;
        }
        let names = long(sections + long(s + 24)? as usize * word(46)? + 16)? as usize;
        let from = long(s + 16)? as usize;
        for at in (from..from + long(s + 20)? as usize).step_by(16) {
            // (Not files' and sections' names, nor what's defined somewhere else.)
            let name: Vec<u8> = b.get(names + long(at)? as usize..)?.iter().copied().take_while(|c| *c != 0).collect();
            if b.get(at + 12)? & 15 < 3 && word(at + 14)? != 0 && !name.is_empty() {
                out.push((String::from_utf8_lossy(&name).into(), long(at + 4)? & 0xFF_FFFF));
            }
        }
    }
    Some(out)
}

/// A line with a name and an address: an assembler's, a linker's, or a plain list.
fn parse(l: &str) -> Option<(String, u32)> {
    let l = l.split(';').next()?.trim();
    let w: Vec<&str> = l.split([' ', '\t', '=', ',']).filter(|w| !w.is_empty()).collect();
    let marked = |w: &str| {
        let t = w.trim_end_matches(':');
        u32::from_str_radix(t.strip_prefix('$').or(t.strip_prefix("0x"))?, 16).ok()
    };
    let bare = |w: &str| if (4..=8).contains(&w.len()) { u32::from_str_radix(w, 16).ok() } else { None };
    let named = |w: &str| {
        let n = w.trim_end_matches(':');
        (n.starts_with(|c: char| c.is_ascii_alphabetic() || "_@.".contains(c)) && n.len() > 1 && !matches!(n.to_lowercase().as_str(), "equ" | "abs" | "al")).then(|| n.to_string())
    };
    let i = w.iter().position(|w| marked(w).is_some()).or_else(|| w.iter().position(|w| bare(w).is_some() && w.starts_with(|c: char| c.is_ascii_digit()))).or_else(|| w.iter().rposition(|w| bare(w).is_some()))?;
    let a = marked(w[i]).or_else(|| bare(w[i]))?;
    let n = w.iter().enumerate().filter(|(k, _)| *k != i).find_map(|(_, w)| named(w))?;
    Some((n, a))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_symbol_files() {
        for l in ["main equ $8000", "main: equ 0x00008000", "main = $8000", "main 8000", "00008000 main", "0x00008000 T main"] {
            let (n, a) = parse(l).unwrap_or_else(|| panic!("{l}"));
            assert!(a == 0x8000 && (n == "main" || n == "T"), "{l}: {n}");
        }
        let s = Symbols::default();
        assert_eq!((s.name(0x8032).as_str(), s.name(0xA010).as_str(), s.name(0x6FCC).as_str()), ("SCROLL1_X", "TILES+$10", "ON_VBLANK"));
    }
}
