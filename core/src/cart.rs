//! Cartridges: what files come wrapped in, and what a game's header says.

use std::io::Read;
use std::path::Path;

/// Where a cartridge is.
const FROM: u32 = 0x20_0000;
const HEADER: usize = 0x40;
/// A chip holds 4, 8 or 16 megabits: and there can be two.
const CHIP: usize = 0x20_0000;
const BIGGEST: usize = 2 * CHIP;

#[derive(Clone)]
pub struct Cart {
    pub rom: Vec<u8>,
    pub title: String,
    /// Who it says it's by, or licensed by.
    pub licence: String,
    /// The game's number, in decimal digits.
    pub code: u16,
    pub version: u8,
    /// Whether it says it's for the colour console: the grey one can still have a go.
    pub colour: bool,
    pub start: u32,
    /// A number that's different for every ROM.
    pub id: u32,
}

impl Cart {
    pub fn open(path: &Path) -> Result<Cart, String> {
        let b = std::fs::read(path).map_err(|e| format!("“{}” can’t be read: {e}.", path.file_name().unwrap_or_default().to_string_lossy()))?;
        Cart::new(&b)
    }

    /// From a file's bytes: a ROM, or a ZIP or gzip with one in.
    pub fn new(b: &[u8]) -> Result<Cart, String> {
        let rom = unwrap(b)?.to_vec();
        if rom.len() < HEADER {
            return Err("It’s too small to be a Neo Geo Pocket game.".into());
        }
        let start = u32::from_le_bytes(rom[0x1C..0x20].try_into().unwrap()) & 0xFF_FFFF;
        let inside = |a: u32| (a >> 21 == 1 && (a - FROM) as usize >= 0x20) && ((a - FROM) as usize) < rom.len();
        if !inside(start) {
            return Err("It doesn’t look like a Neo Geo Pocket game: there’s nothing in it to say where to start.".into());
        }
        // (Some dumps have nothing but padding past the end.)
        if rom.len() > BIGGEST {
            return Err("It’s bigger than any cartridge: they’re up to 32 megabits.".into());
        }
        Ok(Cart {
            title: tidy(&rom[0x24..0x30]), licence: tidy(&rom[..0x1C]), code: u16::from_le_bytes([rom[0x20], rom[0x21]]), version: rom[0x22], colour: rom[0x23] >= 0x10, start,
            id: rom.iter().fold(0x811C_9DC5u32, |h, b| (h ^ *b as u32).wrapping_mul(0x0100_0193)), rom,
        })
    }

    /// How big each of its chips is. A file that isn't as long as any of them is taken to have been cut short, as homebrew is:
    /// games like that save on the biggest.
    pub fn chips(&self) -> [u32; 2] {
        let size = |n: usize| if matches!(n, 0x8_0000 | 0x10_0000) { n as u32 } else { CHIP as u32 };
        if self.rom.len() > CHIP { [CHIP as u32, size(self.rom.len() - CHIP)] } else { [size(self.rom.len()), 0] }
    }
    pub fn size(&self) -> u32 {
        self.chips().iter().sum()
    }
}

fn tidy(b: &[u8]) -> String {
    let s: String = b.iter().map(|c| if (32..=126).contains(c) { *c as char } else { ' ' }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a file's name is one a ROM might have.
pub fn is_rom_name(n: &str) -> bool {
    let l = n.to_lowercase();
    [".ngp", ".ngc", ".npc"].iter().any(|e| l.ends_with(e))
}

fn unwrap(b: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>, String> {
    if b.starts_with(&[0x1F, 0x8B]) {
        let mut out = vec![];
        flate2::read::GzDecoder::new(b).take(BIGGEST as u64 + 1024).read_to_end(&mut out).map_err(|_| "It’s compressed, but damaged.")?;
        return Ok(out.into());
    }
    if b.starts_with(b"PK\x03\x04") {
        return unzip(b).map(Into::into);
    }
    if b.starts_with(b"7z\xBC\xAF") {
        return Err("It’s a 7-Zip archive: take the ROM out of it first.".into());
    }
    Ok(b.into())
}

/// The ROM in a ZIP: the first file that's called one, or else the biggest.
fn unzip(b: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || "The ZIP’s damaged.".to_string();
    let le = |at: usize, n: usize| b.get(at..at + n).map(|b| b.iter().rev().fold(0usize, |v, b| v << 8 | *b as usize)).ok_or_else(bad);
    let end = (0..=b.len().saturating_sub(22)).rev().take(70_000).find(|i| b[*i..].starts_with(b"PK\x05\x06")).ok_or_else(bad)?;
    let (n, mut at) = (le(end + 10, 2)?, le(end + 16, 4)?);
    let mut best: Option<(bool, usize, usize, usize, usize)> = None;
    for _ in 0..n {
        if b.get(at..at + 4) != Some(b"PK\x01\x02") {
            return Err(bad());
        }
        let (method, packed, size, name, local) = (le(at + 10, 2)?, le(at + 20, 4)?, le(at + 24, 4)?, le(at + 28, 2)?, le(at + 42, 4)?);
        let text = String::from_utf8_lossy(b.get(at + 46..at + 46 + name).ok_or_else(bad)?).to_string();
        at += 46 + name + le(at + 30, 2)? + le(at + 32, 2)?;
        let is = is_rom_name(&text);
        if !text.ends_with('/') && best.is_none_or(|x| (is, size) > (x.0, x.2)) {
            best = Some((is, packed, size, method, local));
        }
    }
    let (_, packed, size, method, local) = best.ok_or("There’s nothing in the ZIP.")?;
    let from = local + 30 + le(local + 26, 2)? + le(local + 28, 2)?;
    let d = b.get(from..from + packed).ok_or_else(bad)?;
    match method {
        0 => Ok(d.to_vec()),
        8 => {
            let mut v = vec![];
            flate2::read::DeflateDecoder::new(d).take(size.min(BIGGEST + 1024) as u64).read_to_end(&mut v).map_err(|_| bad())?;
            Ok(v)
        }
        _ => Err("The ZIP’s compressed in a way that isn’t supported.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn game(len: usize) -> Vec<u8> {
        let mut r = vec![0xFF; len];
        r[..28].copy_from_slice(b"MADE BY SOMEBODY OR OTHER   ");
        r[28..32].copy_from_slice(&0x20_0040u32.to_le_bytes());
        r[32..48].copy_from_slice(b"\x34\x12\x02\x10A  GAME     ");
        r
    }

    #[test]
    fn headers() {
        let c = Cart::new(&game(0x1000)).unwrap();
        assert_eq!((c.title.as_str(), c.licence.as_str(), c.code, c.version, c.colour, c.start), ("A GAME", "MADE BY SOMEBODY OR OTHER", 0x1234, 2, true, 0x20_0040));
        assert_eq!(c.chips(), [0x20_0000, 0]);
        assert_eq!(Cart::new(&game(0x8_0000)).unwrap().chips(), [0x8_0000, 0]);
        assert_eq!(Cart::new(&game(0x10_0000)).unwrap().chips(), [0x10_0000, 0]);
        assert_eq!(Cart::new(&game(0x40_0000)).unwrap().chips(), [0x20_0000; 2]);
        assert!(Cart::new(&game(0x40_0001)).is_err());
        assert!(Cart::new(&[0; 0x1000]).is_err());
        assert!(Cart::new(&[1; 8]).is_err());
    }
}
