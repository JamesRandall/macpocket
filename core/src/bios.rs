//! The BIOS: our own, unless the user has one they've copied from a console.

use crate::{asm, expr::Nothing};
use std::sync::{Arc, OnceLock};

pub const BIOS_SIZE: usize = 0x1_0000;
const BASE: u32 = 0xFF_0000;

/// Ours, and the names in it.
fn made() -> &'static (Arc<[u8]>, Vec<(String, u32)>) {
    static MADE: OnceLock<(Arc<[u8]>, Vec<(String, u32)>)> = OnceLock::new();
    MADE.get_or_init(|| {
        let text = include_str!("bios.s").replace("        include \"font.s\"", include_str!("font.s"));
        let p = asm::assemble(&text, Some(BASE), &Nothing).unwrap_or_else(|e| panic!("bios.s: {e}"));
        let mut b = vec![0xFFu8; BIOS_SIZE];
        for s in &p.sections {
            b[(s.base - BASE) as usize..][..s.data.len()].copy_from_slice(&s.data);
        }
        // (Only its places, not where it keeps things: those are the system's whoever wrote it.)
        (b.into(), p.labels.into_iter().filter(|l| l.2 && !l.0.contains('.')).map(|l| (l.0, l.1)).collect())
    })
}
pub fn ours() -> Arc<[u8]> {
    made().0.clone()
}
pub fn names() -> &'static [(String, u32)] {
    &made().1
}

/// Whether a file could be a console's: it's the right size, and says where to start and what its services are.
pub fn is_one(b: &[u8]) -> bool {
    let inside = |at: usize| b[at + 2] == 0xFF && b[at + 3] == 0;
    b.len() == BIOS_SIZE && inside(0xFF00) && inside(0xFF04) && (0..15).all(|i| inside(0xFE00 + i * 4))
}
