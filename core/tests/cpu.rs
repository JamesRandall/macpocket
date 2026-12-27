//! What the TLCS-900/H's instructions do, checked against Toshiba's
//! descriptions of them worked out another way. These are MacPocket's own:
//! there's no public suite for this processor.

use pocket_core::cpu::{Bus, Cpu, SP};
use pocket_core::isa::{condition, register, CC};
use pocket_core::{asm, expr::Nothing};

const S: u8 = 0x80;
const Z: u8 = 0x40;
const H: u8 = 0x10;
const V: u8 = 4;
const N: u8 = 2;
const C: u8 = 1;

#[derive(Default)]
struct Flat {
    mem: Vec<u8>,
    asked: Option<(u8, u8)>,
    channel: Option<usize>,
    ended: Vec<usize>,
}
impl Bus for Flat {
    fn fetch(&mut self, a: u32) -> u8 { self.mem[a as usize & 0xFFFF] }
    fn fetch_time(&self, _: u32) -> i32 { 1 }
    fn read(&mut self, a: u32, n: u32) -> u32 { (0..n).fold(0, |v, i| v | (self.mem[(a + i) as usize & 0xFFFF] as u32) << (i * 8)) }
    fn write(&mut self, a: u32, n: u32, v: u32) { (0..n).for_each(|i| self.mem[(a + i) as usize & 0xFFFF] = (v >> (i * 8)) as u8) }
    fn pass(&mut self, _: u32) {}
    fn waited(&mut self) -> u32 { 0 }
    fn interrupt(&self) -> Option<(u8, u8)> { self.asked }
    fn acknowledge(&mut self, _: u8) { self.asked = None }
    fn dma(&self) -> Option<usize> { self.channel }
    fn dma_begin(&mut self) {}
    fn dma_done(&mut self, n: usize, last: bool) {
        self.channel = None;
        if last { self.ended.push(n) }
    }
    fn wait(&mut self) {}
}

struct Rig {
    c: Cpu,
    m: Flat,
}
impl Rig {
    /// A program at 1000h, with the stack below 6000h.
    fn new(source: &str) -> Rig {
        let text: String = source.split('|').map(|l| if l.trim_start().starts_with(':') { l.trim_start()[1..].to_string() + "\n" } else { format!("  {}\n", l.trim()) }).collect();
        let p = asm::assemble(&text, Some(0x1000), &Nothing).unwrap_or_else(|e| panic!("{source}: {e}"));
        let mut r = Rig { c: Cpu::default(), m: Flat { mem: vec![0; 0x1_0000], ..Flat::default() } };
        let d = &p.sections[0].data;
        r.m.mem[0x1000..0x1000 + d.len()].copy_from_slice(d);
        // (Every vector goes to a HALT.)
        for v in 0..64 {
            r.m.write(0xFF00 + v * 4, 4, 0x800 + v);
        }
        r.m.mem[0x800..0x840].fill(5);
        (r.c.pc, r.c.r[SP]) = (0x1000, 0x6000);
        r.set("xhl", 0x4000);
        r
    }
    fn set(&mut self, n: &str, v: u32) -> &mut Rig {
        let (c, b) = register(n).unwrap();
        self.c.set(c, b, v);
        self
    }
    fn get(&self, n: &str) -> u32 {
        let (c, b) = register(n).unwrap();
        self.c.get(c, b)
    }
    fn run(&mut self, n: usize) -> &mut Rig {
        for _ in 0..n {
            self.c.step(&mut self.m);
            while self.c.mid {
                self.c.step(&mut self.m);
            }
        }
        assert_eq!(self.c.undefined, 0);
        self
    }
    fn again(&mut self) -> &mut Rig {
        self.c.pc = 0x1000;
        self
    }
    fn long(&mut self, a: u32) -> u32 {
        self.m.read(a, 4)
    }
}
fn sign(v: u64, bits: u32) -> i64 {
    ((v << (64 - bits)) as i64) >> (64 - bits)
}
/// Numbers that show something: the ends of the range, and some from anywhere.
fn values(bits: u32) -> Vec<u64> {
    let all = u64::MAX >> (64 - bits);
    let mut v: Vec<u64> = vec![0, 1, 2, 7, 8, 9, 15, 16, all, all - 1, all >> 1, (all >> 1) + 1, (all >> 1) - 1, 0x55555555 & all, 0xAAAAAAAA & all];
    let mut x = 88172645463325252u64;
    v.extend((0..40).map(|_| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x & all
    }));
    v
}
fn even(v: u64) -> bool {
    v.count_ones() % 2 == 0
}

#[test]
fn sums() {
    for (r, q, bits) in [("a", "b", 8), ("wa", "bc", 16), ("xwa", "xbc", 32)] {
        let all = u64::MAX >> (64 - bits);
        let list = if bits == 8 { (0..256).collect() } else { values(bits) };
        for op in ["add", "adc", "sub", "sbc", "cp", "and", "or", "xor"] {
            let mut t = Rig::new(&format!("{op} {r},{q}"));
            for (&x, &y, c) in list.iter().flat_map(|x| list.iter().flat_map(move |y| [(x, y, 0u64), (x, y, 1)])) {
                t.set(r, x as u32).set(q, y as u32);
                t.c.f = c as u8 | if y & 1 != 0 { 0xD6 } else { 0 };
                t.again().run(1);
                let with = if matches!(op, "adc" | "sbc") { c } else { 0 };
                let up = matches!(op, "add" | "adc");
                let (v, f) = match op {
                    "and" | "or" | "xor" => {
                        let v = match op { "and" => x & y, "or" => x | y, _ => x ^ y };
                        (v, if op == "and" { H } else { 0 } | if bits < 32 && even(v) { V } else { 0 })
                    }
                    _ => {
                        // (Worked out with room to spare, and then looked at.)
                        let k = if up { 1 } else { -1 };
                        let whole = x as i64 + k * (y as i64 + with as i64);
                        let signed = sign(x, bits) + k * (sign(y, bits) + with as i64);
                        let half = (x & 15) as i64 + k * ((y & 15) as i64 + with as i64);
                        let range = 1i64 << (bits - 1);
                        (whole as u64 & all, if whole < 0 || whole > all as i64 { C } else { 0 } | if signed < -range || signed >= range { V } else { 0 } | if !(0..16).contains(&half) { H } else { 0 } | if up { 0 } else { N })
                    }
                };
                let f = f | if v == 0 { Z } else { 0 } | if v >> (bits - 1) != 0 { S } else { 0 };
                assert_eq!((t.get(r), t.c.f), ((if op == "cp" { x } else { v }) as u32, f), "{op} {r}: {x:x} {y:x} {c}");
                assert_eq!(t.get(q), y as u32);
            }
        }
    }
}

#[test]
fn every_way_to_say_what_to_add() {
    // The same sum, with one side or the other in memory or in the program.
    for (source, r) in [
        ("add a,$34", "a"), ("add wa,$1234", "wa"), ("add xwa,$12345678", "xwa"), ("add (xhl),a", ""), ("add (xhl),wa", ""), ("add (xhl),xwa", ""), ("add (xhl),$34", ""), ("addw (xhl),$1234", ""), ("add a,(xhl)", "a"), ("add wa,(xhl)", "wa"), ("add xwa,(xhl)", "xwa"),
        ("add ra3,$34", "ra3"), ("add qwa,$1234", "qwa"), ("add a,ixl", "a"), ("add ix,wa", "ix"),
    ] {
        let mut t = Rig::new(source);
        t.m.write(0x4000, 4, 0x1234_5678);
        t.set("xwa", 0x89AB_CDEF).set("ra3", 0x99).set("xix", 0x4321_8765);
        let was = t.get(if r.is_empty() { "a" } else { r });
        t.run(1);
        let want = match source {
            "add (xhl),a" => (0x78 + 0xEF) & 0xFF | 0x1234_5600,
            "add (xhl),wa" => (0x5678 + 0xCDEF) & 0xFFFF | 0x1234_0000,
            "add (xhl),xwa" => 0x1234_5678u32.wrapping_add(0x89AB_CDEF),
            "add (xhl),$34" => 0x1234_56AC,
            "addw (xhl),$1234" => 0x1234_68AC,
            "add a,(xhl)" | "add wa,(xhl)" | "add xwa,(xhl)" => 0x1234_5678u32.wrapping_add(was),
            "add a,ixl" => was + 0x65,
            "add ix,wa" => was.wrapping_add(0xCDEF),
            "add ra3,$34" => was + 0x34,
            "add qwa,$1234" => was + 0x1234,
            "add a,$34" => was + 0x34,
            "add wa,$1234" => was + 0x1234,
            _ => was.wrapping_add(0x1234_5678),
        };
        let mask = if r.is_empty() { u32::MAX } else { match register(r).unwrap().1 { 1 => 0xFF, 2 => 0xFFFF, _ => u32::MAX } };
        let got = if r.is_empty() { t.long(0x4000) } else { t.get(r) };
        assert_eq!(got, want & mask, "{source}");
        assert_eq!(t.c.pc as usize, 0x1000 + t.m.mem[0x1000..].iter().rposition(|b| *b != 0).filter(|i| *i < 0x20).map_or(t.c.pc as usize - 0x1000, |i| i + 1), "{source}");
    }
}

#[test]
fn ups_and_downs() {
    for by in 1..=8u32 {
        // A byte's flags are as a sum's would be, but for the carry, which is left. A register that's longer has none.
        for (up, name) in [(true, "inc"), (false, "dec")] {
            let mut t = Rig::new(&format!("{name} {by},a"));
            for x in 0..256u32 {
                for c in [0, C] {
                    t.set("a", x);
                    t.c.f = c;
                    t.again().run(1);
                    let (v, s) = if up { (x + by, x as u8 as i8 as i32 + by as i32) } else { (x.wrapping_sub(by), x as u8 as i8 as i32 - by as i32) };
                    let v = v & 0xFF;
                    let half = if up { (x & 15) + by > 15 } else { (x & 15) < by };
                    let f = c | if v == 0 { Z } else { 0 } | if v & 0x80 != 0 { S } else { 0 } | if !(-128..128).contains(&s) { V } else { 0 } | if half { H } else { 0 } | if up { 0 } else { N };
                    assert_eq!((t.get("a"), t.c.f), (v, f), "{name} {by} {x:x}");
                }
            }
            for (r, m) in [("wa", 0xFFFF), ("xwa", u32::MAX), ("iz", 0xFFFF), ("xsp", u32::MAX)] {
                let mut t = Rig::new(&format!("{name} {by},{r}"));
                t.set(r, 3);
                t.c.f = 0xD7;
                t.run(1);
                assert_eq!((t.get(r), t.c.f), (if up { 3 + by } else { 3u32.wrapping_sub(by) } & m, 0xD7), "{name} {by},{r}");
            }
            // (In memory, a word has them.)
            let mut t = Rig::new(&format!("{name}w {by},(xhl)"));
            t.m.write(0x4000, 2, if up { 0x1_0000 - by } else { by });
            t.run(1);
            assert_eq!((t.long(0x4000), t.c.f & Z), (0, Z));
        }
    }
}

#[test]
fn shifts_and_rotations() {
    for (r, bits) in [("a", 8u32), ("wa", 16), ("xwa", 32)] {
        let all = u64::MAX >> (64 - bits);
        for name in ["rlc", "rrc", "rl", "rr", "sla", "sra", "sll", "srl"] {
            for n in 1..=16u32 {
                let mut t = Rig::new(&format!("{name} {n},{r}"));
                for x in values(bits) {
                    for c in [0u64, 1] {
                        t.set(r, x as u32);
                        t.c.f = c as u8 | H | N;
                        t.again().run(1);
                        // All at once: with the carry as one more bit at the top.
                        let wide = bits + 1;
                        let ring = c << bits | x;
                        let turn = |v: u64, n: u32, w: u32| { let n = n % w; if n == 0 { v } else { (v << n | v >> (w - n)) & (u64::MAX >> (64 - w)) } };
                        let (v, c) = match name {
                            "rlc" => { let v = turn(x, n, bits); (v, v & 1) }
                            "rrc" => { let v = turn(x, bits * 2 - n, bits); (v, v >> (bits - 1)) }
                            "rl" => { let v = turn(ring, n, wide); (v & all, v >> bits) }
                            "rr" => { let v = turn(ring, wide * 2 - n, wide); (v & all, v >> bits) }
                            "sla" | "sll" => (x << n & all, if n > bits { 0 } else { x >> (bits - n) & 1 }),
                            "srl" => (x >> n, x >> (n - 1) & 1),
                            _ => { let s = sign(x, bits); ((s >> n) as u64 & all, (s >> (n - 1)) as u64 & 1) }
                        };
                        let f = c as u8 | if v == 0 { Z } else { 0 } | if v >> (bits - 1) != 0 { S } else { 0 } | if bits < 32 && even(v) { V } else { 0 };
                        assert_eq!((t.get(r), t.c.f), (v as u32, f), "{name} {n},{r}: {x:x}");
                    }
                }
            }
        }
    }
    // By A, where 0 is 16; and in memory, by one.
    let mut t = Rig::new("sll a,xde | srl a,de | rlcw (xhl)");
    t.set("a", 0x30).set("xde", 0x1234_5678).m.write(0x4000, 2, 0x8001);
    t.run(1);
    assert_eq!(t.get("xde"), 0x5678_0000);
    t.set("a", 4).set("de", 0x5678).run(2);
    assert_eq!((t.get("xde"), t.long(0x4000), t.c.f & C), (0x5678_0567, 3, C));
}

#[test]
fn products_and_quotients() {
    for (whole, part, bits) in [("wa", "c", 8u32), ("de", "b", 8), ("xwa", "bc", 16), ("xix", "de", 16)] {
        let all = u64::MAX >> (64 - bits);
        let (ys, ws) = (values(bits), values(bits * 2));
        let (mut mul, mut muls) = (Rig::new(&format!("mul {whole},{part}")), Rig::new(&format!("muls {whole},{part}")));
        for (&x, &y) in ws.iter().flat_map(|x| ys.iter().map(move |y| (x, y))) {
            mul.set(whole, x as u32).set(part, y as u32).again().run(1);
            assert_eq!(mul.get(whole) as u64, (x & all) * y);
            muls.set(whole, x as u32).set(part, y as u32).again().run(1);
            assert_eq!(muls.get(whole) as u64, (sign(x & all, bits) * sign(y, bits)) as u64 & (u64::MAX >> (64 - bits * 2)));
        }
        let (mut div, mut divs) = (Rig::new(&format!("div {whole},{part}")), Rig::new(&format!("divs {whole},{part}")));
        for (&x, &y) in ws.iter().flat_map(|x| ys.iter().map(move |y| (x, y))) {
            for (t, x, y, most, least) in [(&mut div, x as i64, y as i64, all as i64, 0), (&mut divs, sign(x, bits * 2), sign(y, bits), (all >> 1) as i64, -((all >> 1) as i64) - 1)] {
                t.set(whole, x as u32).set(part, y as u32).again().run(1);
                if y == 0 {
                    assert_ne!(t.c.f & V, 0);
                    continue;
                }
                let (q, r) = (x / y, x % y);
                // (It says when the answer won't go in.)
                assert_eq!(t.c.f & V == 0, (least..=most).contains(&q), "{x} / {y}");
                if t.c.f & V == 0 {
                    assert_eq!(t.get(whole) as u64, (r as u64 & all) << bits | q as u64 & all, "{x} / {y}");
                }
            }
        }
    }
    let mut t = Rig::new("mul wa,200 | muls xbc,-3 | div xbc,(xhl) | mula xde");
    t.set("wa", 0x1203).set("xbc", 1000).m.write(0x4000, 4, 0x0000_FFFF);
    t.run(2);
    assert_eq!((t.get("wa"), t.get("xbc") as i32), (600, -3000));
    t.set("xbc", 0x0001_0007).run(1);
    assert_eq!(t.get("xbc"), 8 << 16 | 1);
}

#[test]
fn sums_of_products() {
    let mut t = Rig::new("mula xix");
    t.set("xix", 100).set("xde", 0x5000).set("xhl", 0x4002).m.write(0x5000, 2, -7i32 as u32 & 0xFFFF);
    t.m.write(0x4002, 2, 300);
    t.run(1);
    assert_eq!((t.get("xix") as i32, t.get("xde"), t.get("xhl"), t.c.f & (S | Z)), (-2000, 0x5000, 0x4000, S));
}

#[test]
fn decimal() {
    let bcd = |v: u32| v / 10 % 10 << 4 | v % 10;
    for (op, up) in [("add", true), ("sub", false)] {
        let mut t = Rig::new(&format!("{op} a,b | daa a"));
        for (x, y) in (0..100).flat_map(|x| (0..100).map(move |y| (x, y))) {
            t.set("a", bcd(x)).set("b", bcd(y)).again().run(2);
            let v = if up { x + y } else { 100 + x - y };
            assert_eq!((t.get("a"), t.c.f & C != 0), (bcd(v % 100), if up { v > 99 } else { x < y }), "{x} {op} {y}");
        }
    }
}

#[test]
fn bits() {
    for n in 0..16u32 {
        let x = 0xA5C3u32;
        let is = x >> n & 1;
        for name in ["bit", "set", "res", "chg", "tset"] {
            let mut t = Rig::new(&format!("{name} {n},bc"));
            t.set("bc", x);
            t.c.f = C | N;
            t.run(1);
            let v = match name { "set" | "tset" => x | 1 << n, "res" => x & !(1 << n), "chg" => x ^ 1 << n, _ => x };
            assert_eq!(t.get("bc"), v, "{name} {n}");
            // (Whether it was set shows in Z.)
            assert_eq!(t.c.f & (Z | H | N | C), if matches!(name, "bit" | "tset") { H | C | if is == 0 { Z } else { 0 } } else { N | C }, "{name} {n}");
        }
        for (name, f) in [("andcf", (|c, i| c & i) as fn(u32, u32) -> u32), ("orcf", |c, i| c | i), ("xorcf", |c, i| c ^ i), ("ldcf", |_, i| i), ("stcf", |c, _| c)] {
            for c in [0, 1] {
                for by_a in [false, true] {
                    let mut t = Rig::new(&if by_a { format!("{name} a,bc") } else { format!("{name} {n},bc") });
                    t.set("bc", x).set("a", n);
                    t.c.f = c as u8;
                    t.run(1);
                    assert_eq!(t.c.f as u32, f(c, is), "{name} {n}");
                    assert_eq!(t.get("bc"), if name == "stcf" { x & !(1 << n) | c << n } else { x });
                }
            }
        }
    }
    let mut t = Rig::new("set 3,(xhl) | res 0,(xhl) | chg 7,(xhl) | tset 1,(xhl) | bit 5,(xhl) | ldcf 7,(xhl) | stcf 2,(xhl)");
    t.m.mem[0x4000] = 0x21;
    t.run(7);
    assert_eq!((t.m.mem[0x4000], t.c.f & C), (0xAE, C));
    // The lowest and the highest that are set.
    for x in [1u32, 0x8000, 0x0180, 0xFFFF, 0x0400] {
        let mut t = Rig::new("bs1f a,de | ld b,a | bs1b a,de");
        t.set("de", x).run(3);
        assert_eq!((t.get("b"), t.get("a"), t.c.f & V), (x.trailing_zeros(), 31 - x.leading_zeros(), 0));
    }
    let mut t = Rig::new("bs1f a,de");
    assert_eq!(t.run(1).c.f & V, V);
}

#[test]
fn changes_of_shape() {
    let mut t = Rig::new("extz wa | exts bc | extz xde | exts xix | paa iy | paa iz | mirr hl | cpl a | neg de | cpl xx".trim_end_matches(" | cpl xx"));
    t.set("xwa", 0x1234_56F8).set("xbc", 0x1111_2280).set("xde", 0x3333_8001).set("xix", 0x4444_8001).set("iy", 7).set("iz", 8).set("hl", 0x8003);
    t.run(7);
    assert_eq!(["xwa", "xbc", "xde", "xix", "iy", "iz", "hl"].map(|r| t.get(r)), [0x1234_00F8, 0x1111_FF80, 0x8001, 0xFFFF_8001, 8, 8, 0xC001]);
    t.c.f = C;
    t.run(1);
    assert_eq!((t.get("a"), t.c.f), (7, H | N | C));
    t.run(1);
    assert_eq!((t.get("de"), t.c.f), (0x7FFF, H | N | C));
}

#[test]
fn going_round_a_buffer() {
    for by in [1u32, 2, 4] {
        for size in [8u32, 64, 256] {
            for start in [0x4300u32, 0x4300 + size - by, 0x4300 + 3 * by] {
                let (mut up, mut down) = (Rig::new(&format!("minc{by} {size},ix")), Rig::new(&format!("mdec{by} {size},ix")));
                up.set("ix", start).run(1);
                down.set("ix", start).run(1);
                let base = start & !(size - 1);
                assert_eq!((up.get("ix"), down.get("ix")), (base + (start - base + by) % size, base + (start - base + size - by) % size), "{by} {size} {start:x}");
            }
        }
    }
}

#[test]
fn where_things_are() {
    let mut t = Rig::new("ld a,(xix) | ld a,(xix+5) | ld a,(xix-5) | ld a,(xix+300) | ld a,(xix+b) | ld a,(xix+bc) | ld a,($4000) | ld a,(xix+) | ld a,(-xix) | ld wa,(xix+) | ld wa,(-xix) | ld xwa,(xix+) | ld xwa,(-xix) | ld a,(xde3) | ld a,(pc:here+2) |:here: db 1,2,3");
    for a in 0..0x800 {
        t.m.mem[0x4000 + a] = (a * 7 + a / 256) as u8;
    }
    t.set("xix", 0x4200).set("bc", 0xFE10).set("xde3", 0x4321);
    let at = |a: u32| (a - 0x4000) * 7 + (a - 0x4000) / 256 & 0xFF;
    for a in [0x4200, 0x4205, 0x41FB, 0x432C, 0x41FE, 0x4010, 0x4000] {
        t.run(1);
        assert_eq!(t.get("a"), at(a), "{a:x}");
    }
    t.run(1);
    assert_eq!((t.get("a"), t.get("xix")), (at(0x4200), 0x4201));
    t.run(1);
    assert_eq!((t.get("a"), t.get("xix")), (at(0x4200), 0x4200));
    t.run(1);
    assert_eq!((t.get("wa"), t.get("xix")), (at(0x4200) | at(0x4201) << 8, 0x4202));
    t.run(1);
    assert_eq!((t.get("wa"), t.get("xix")), (at(0x4200) | at(0x4201) << 8, 0x4200));
    t.run(1);
    assert_eq!(t.get("xix"), 0x4204);
    t.run(1);
    assert_eq!(t.get("xix"), 0x4200);
    t.run(2);
    assert_eq!(t.get("a"), 3);
    let mut t = Rig::new("lda xwa,(xix+bc) | lda bc,(xix+3) | ldar xde,here |:here: nop");
    t.set("xix", 0x12_4200).set("bc", 0xFFFF).run(3);
    assert_eq!((t.get("xwa"), t.get("bc"), t.get("xde")), (0x12_41FF, 0x4203, t.c.pc));
}

#[test]
fn moves() {
    let mut t = Rig::new("ld a,5 | ld ($80),a | ld ($4000),wa | ld ($4004),xwa | ld ($4008),7 | ldw ($400A),$1234 | ld ($400C),($4000) | ldw (xde),($4004) | ex a,b | ex (xhl),bc | ex wa,bc | ex f,f' | ldx ($90),$42");
    t.set("xwa", 0x8899_AABB).set("xbc", 0x1122_3344).set("xde", 0x4010);
    t.c.f = 0x41;
    t.run(8);
    assert_eq!([0x80, 0x4000, 0x4004, 0x4008, 0x400C, 0x4010].map(|a| t.long(a)), [5, 0xAA05, 0x8899_AA05, 0x1234_0007, 5, 0xAA05]);
    t.run(1);
    assert_eq!((t.get("a"), t.get("b")), (0x33, 5));
    t.run(1);
    assert_eq!((t.get("bc"), t.long(0x4000)), (0xAA05, 0x0544));
    t.run(1);
    assert_eq!((t.get("wa"), t.get("bc")), (0xAA05, 0xAA33));
    t.run(2);
    assert_eq!((t.c.f, t.c.f2, t.m.mem[0x90]), (0, 0x41, 0x42));
}

#[test]
fn stack() {
    let mut t = Rig::new("push a | push wa | push xwa | push $12 | pushw $3456 | push (xhl) | pushw (xhl) | popw (xhl+4) | pop (xhl+6) | pop bc | pop b | pop xde | pop iz | pop a | push sr | pop ix | link xiy,-8 | push xwa | unlk xiy");
    t.set("xwa", 0x8899_AABB).m.write(0x4000, 4, 0x1122_7788);
    t.run(7);
    assert_eq!(t.c.r[SP], 0x6000 - 1 - 2 - 4 - 1 - 2 - 1 - 2);
    t.run(2);
    assert_eq!((t.long(0x4004) & 0xFF_FFFF), 0x88_7788);
    t.run(5);
    assert_eq!((t.get("bc"), t.get("xde"), t.get("iz"), t.get("a"), t.c.r[SP]), (0x1256, 0x8899_AABB, 0xAABB, 0xBB, 0x6000));
    t.run(2);
    assert_eq!(t.get("ix") as u16, t.c.sr());
    t.set("xiy", 0x77).run(1);
    assert_eq!((t.get("xiy"), t.c.r[SP]), (0x5FFC, 0x5FF4));
    t.run(2);
    assert_eq!((t.get("xiy"), t.c.r[SP]), (0x77, 0x6000));
}

#[test]
fn banks() {
    let mut t = Rig::new("ldf 1 | ld xwa,$11111111 | incf | ld xwa,$22222222 | ld a',$33 | ld ra0,$44 | ldf 0 | ld xbc,xwa1 | ld xde,xwa' | decf | ld a,ra2");
    t.run(7);
    assert_eq!((t.get("xwa"), t.c.bank), (0x44, 0));
    t.run(4);
    // (From bank 0, the one before is 3.)
    assert_eq!((t.c.bank, t.c.r[1], t.c.r[2], t.get("a")), (3, 0x1111_1133, 0, 0x22));
}

#[test]
fn blocks() {
    let mut t = Rig::new("ldir (xde+),(xhl+)");
    (0..16).for_each(|i| t.m.mem[0x4000 + i] = i as u8 + 1);
    t.set("xde", 0x5000).set("bc", 5).run(1);
    assert_eq!((&t.m.mem[0x5000..0x5006], t.get("bc"), t.get("xde"), t.get("xhl"), t.c.f & V), (&[1, 2, 3, 4, 5, 0][..], 0, 0x5005, 0x4005, 0));
    let mut t = Rig::new("lddrw (xix-),(xiy-) | ldiw");
    (0..16).for_each(|i| t.m.mem[0x4000 + i] = i as u8 + 1);
    t.set("xiy", 0x4008).set("xix", 0x5008).set("bc", 3).run(1);
    assert_eq!((&t.m.mem[0x5004..0x500B], t.get("xiy")), (&[5, 6, 7, 8, 9, 10, 0][..], 0x4002));
    t.set("xde", 0x5100).set("bc", 2).run(1);
    assert_eq!((t.long(0x5100), t.get("bc"), t.get("xhl"), t.c.f & V), (0x0201, 1, 0x4002, V));
    // Looking for something: it stops just past it, with Z to say it's found.
    let mut t = Rig::new("cpir a,(xhl+) | cpir a,(xhl+)");
    t.m.mem[0x4007] = 9;
    t.set("a", 9).set("bc", 20).run(1);
    assert_eq!((t.get("xhl"), t.get("bc"), t.c.f & (Z | V)), (0x4008, 12, Z | V));
    t.run(1);
    assert_eq!((t.get("xhl"), t.get("bc"), t.c.f & (Z | V)), (0x4014, 0, 0));
    let mut t = Rig::new("cpdw wa,(xde-) | rld a,(xhl) | rrd a,(xhl)");
    t.set("xde", 0x4100).set("bc", 1).set("wa", 0x1234).m.mem[0x4000] = 0x56;
    t.run(2);
    assert_eq!((t.get("a"), t.m.mem[0x4000], t.get("xde")), (0x35, 0x64, 0x40FE));
    t.run(1);
    assert_eq!((t.get("a"), t.m.mem[0x4000]), (0x34, 0x56));
}

#[test]
fn conditions() {
    for f in 0..=255u8 {
        let f = f & 0xD7;
        let b = |x: u8| f & x != 0;
        let less = b(S) != b(V);
        for (name, want) in [("f", false), ("lt", less), ("le", less || b(Z)), ("ule", b(C) || b(Z)), ("ov", b(V)), ("mi", b(S)), ("z", b(Z)), ("c", b(C)), ("t", true), ("ge", !less), ("gt", !(less || b(Z))), ("ugt", !b(C) && !b(Z)), ("nov", !b(V)), ("pl", !b(S)), ("nz", !b(Z)), ("nc", !b(C))] {
            let mut c = Cpu::default();
            c.f = f;
            assert_eq!(c.condition(condition(name).unwrap()), want, "{name} {f:x}");
        }
    }
    assert_eq!(CC.len(), 16);
}

#[test]
fn comings_and_goings() {
    let mut t = Rig::new("jr z,there | jr nz,there | halt |:there: calr sub | call (xix) | call nz,sub | call z,sub | scc nz,a | scc z,wa | ld b,3 |:loop: djnz loop | push xwa | push xwa | calr drop | jp xiy |:sub: inc 1,c | ret |:sub2: ret z | inc 1,c | ret nz |:drop: retd 8");
    let sub2 = 0x1000 + t.m.mem[0x1000..0x1100].windows(2).position(|w| w == [0xB0, 0xF6]).unwrap() as u32;
    t.set("xix", sub2).set("xiy", 0x1234).set("c", 0).set("wa", 0xFFFF);
    t.run(2);
    // Two there, two in, one more and out: then the same, and one that isn't called.
    t.run(1 + 2 + 1 + 3 + 1 + 2 + 1);
    assert_eq!((t.get("c"), t.c.r[SP]), (3, 0x6000));
    t.run(2);
    assert_eq!(t.get("wa"), 0);
    t.run(1 + 3);
    assert_eq!(t.get("b"), 0);
    t.run(3 + 1);
    assert_eq!(t.c.r[SP], 0x6000);
    assert_eq!(t.run(1).c.pc, 0x1234);
}

#[test]
fn interrupts_and_exceptions() {
    // An SWI goes through its vector with the status over the address, and leaves the mask alone.
    let mut t = Rig::new("ei 2 | swi 3 | nop");
    t.run(2);
    assert_eq!((t.c.pc, t.long(0x5FFC), t.m.read(0x5FFA, 2), t.c.mask), (0x803, 0x1003, 0xA800, 2));
    // Below the mask nothing gets in. At it, it does, and raises it past itself.
    let mut t = Rig::new("ei 4 | nop | nop | nop");
    t.m.asked = Some((3, 0x2C));
    t.run(2);
    assert_eq!(t.c.pc, 0x1003);
    t.m.asked = Some((4, 0x2C));
    t.run(1);
    assert_eq!((t.c.pc, t.c.mask, t.c.nesting, t.long(0x5FFC)), (0x80B, 5, 1, 0x1003));
    // RETI puts everything back.
    t.m.mem[0x80B] = 7;
    t.run(1);
    assert_eq!((t.c.pc, t.c.mask, t.c.r[SP], t.c.nesting), (0x1003, 4, 0x6000, 0));
    // One wakes it from a HALT; and with the mask at 7, only the most important do.
    let mut t = Rig::new("di | halt | nop");
    t.run(5);
    assert!(t.c.halted);
    t.m.asked = Some((6, 0x40));
    t.run(1);
    assert!(t.c.halted);
    t.m.asked = Some((7, 0x24));
    t.run(1);
    assert_eq!((t.c.halted, t.c.pc, t.c.mask, t.long(0x5FFC)), (false, 0x809, 7, 0x1003));
    // What isn't an instruction is SWI 2, with where it was.
    for b in [&[1u8][..], &[4], &[0x1F], &[0x50], &[0xC6], &[0xD9, 0x1A], &[0xD9, 0x1B], &[0xD9, 0x3B], &[0xD9, 0x3F]] {
        let mut t = Rig::new("nop");
        t.m.mem[0x1000..0x1000 + b.len()].copy_from_slice(b);
        t.c.step(&mut t.m);
        assert_eq!((t.c.pc, t.c.undefined, t.long(0x5FFC)), (0x802, 1, 0x1000), "{b:02x?}");
    }
}

#[test]
fn flags_that_arent_there() {
    let mut t = Rig::new("push $FF | pop f | push f | pop a | scf | ccf | zcf | rcf");
    t.run(4);
    assert_eq!(t.get("a"), 0xD7);
    t.run(1);
    assert_eq!(t.c.f, 0xC5);
    t.run(1);
    assert_eq!(t.c.f & C, 0);
    t.run(1);
    assert_eq!(t.c.f & C, 0);
}

#[test]
fn micro_dma() {
    // Mode, bytes at a time, and which end moves.
    for (mode, size, from, to) in [(0, 1, 0, 1), (1, 2, 0, 2), (2, 4, 0, 4), (4, 1, 0, -1), (5, 2, 0, -2), (8, 1, 1, 0), (9, 2, 2, 0), (10, 4, 4, 0), (12, 1, -1, 0), (13, 2, -2, 0), (16, 1, 0, 0), (17, 2, 0, 0)] {
        let mut t = Rig::new("ldc dmas1,xix | ldc dmad1,xiy | ldc dmac1,wa | ldc dmam1,b | nop | ldc xix,dmas1 | ldc xiy,dmad1 | ldc wa,dmac1");
        t.set("xix", 0x4100).set("xiy", 0x4200).set("wa", 2).set("b", mode);
        (0..0x200).for_each(|i| t.m.mem[0x4000 + i] = i as u8);
        t.m.write(0x4200, 4, 0xEEEE_EEEE);
        t.run(4);
        t.c.mask = 0;
        t.m.channel = Some(1);
        t.run(1);
        let want = (0x4100..0x4100 + size).fold(0u32, |v, a| v | (a & 0xFF) << ((a & 3) * 8)) | if size < 4 { 0xEEEE_EEEEu32 << (size * 8) } else { 0 };
        assert_eq!((t.long(0x4200), t.m.ended.len(), t.c.pc), (want, 0, 0x100C), "mode {mode}");
        t.m.channel = Some(1);
        t.run(1);
        assert_eq!(t.m.ended, [1]);
        t.run(4);
        assert_eq!((t.get("xix") as i32 - 0x4100, t.get("xiy") as i32 - 0x4200, t.get("wa")), (from * 2, to * 2, 0), "mode {mode}");
    }
    // One mode only counts.
    let mut t = Rig::new("ldc dmac0,wa | ldc dmam0,b | nop");
    t.set("wa", 9).set("b", 0x14).run(2);
    (t.c.mask, t.m.channel) = (0, Some(0));
    t.run(1);
    assert_eq!((t.c.dma[0].from, t.c.dma[0].count), (1, 8));
}
