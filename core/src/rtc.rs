//! The clock that keeps going when the console's off, and its alarm. It keeps
//! the machine's time: so many seconds past whatever time it was told it was,
//! so that the same things always happen at the same moment.

use crate::sync_fields;

#[derive(Clone, Default)]
pub struct Rtc {
    /// What time it was when the machine was switched on, in seconds since 1970, where the user is.
    pub base: i64,
    control: u8,
    /// What's been written but not yet set going: year, month, day, hour, minute, second, weekday.
    set: [u8; 7],
    /// Day, hour and minute.
    pub alarm: [u8; 3],
    seen: i64,
}
sync_fields!(Rtc { base, control, set, alarm, seen });

fn bcd(v: u32) -> u8 {
    (v / 10 << 4 | v % 10) as u8
}
fn plain(v: u8) -> i64 {
    (v >> 4) as i64 * 10 + (v & 15) as i64
}
/// Days since 1970 as a year, a month and a day; and back.
fn date(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let d = z.rem_euclid(146_097);
    let y = (d - d / 1460 + d / 36_524 - d / 146_096) / 365;
    let n = d - (365 * y + y / 4 - y / 100);
    let m = (5 * n + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    (y + era * 400 + (month <= 2) as i64, month as u32, (n - (153 * m + 2) / 5 + 1) as u32)
}
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = y - (m <= 2) as i64;
    let n = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let e = y.rem_euclid(400);
    y.div_euclid(400) * 146_097 + e * 365 + e / 4 - e / 100 + n - 719_468
}

/// Its registers are from 90h: control, the time, and the alarm.
const ON: u8 = 1;
const ALARM: u8 = 2;

impl Rtc {
    pub fn new(base: i64) -> Rtc {
        let mut r = Rtc { base, control: ON, set: [0; 7], alarm: [0; 3], seen: 0 };
        r.set = r.time(0);
        r
    }
    /// Year, month, day, hour, minute, second and weekday, all in decimal; with how long since a leap year over the weekday.
    pub fn time(&self, now: i64) -> [u8; 7] {
        let t = self.base + now;
        let (day, s) = (t.div_euclid(86_400), t.rem_euclid(86_400) as u32);
        let (y, m, d) = date(day);
        [bcd(y.rem_euclid(100) as u32), bcd(m), bcd(d), bcd(s / 3600), bcd(s / 60 % 60), bcd(s % 60), (day + 4).rem_euclid(7) as u8 | (y.rem_euclid(4) as u8) << 4]
    }
    pub fn read(&self, r: u8, now: i64) -> u8 {
        match r {
            0 => self.control,
            1..=7 => (if self.control & ON != 0 { self.time(now) } else { self.set })[r as usize - 1],
            8..=10 => self.alarm[r as usize - 8],
            _ => 0,
        }
    }
    /// It's stopped to be set, and starts again from what it's been given.
    pub fn write(&mut self, r: u8, v: u8, now: i64) {
        match r {
            0 => {
                if self.control & ON != 0 && v & ON == 0 {
                    self.set = self.time(now);
                } else if self.control & ON == 0 && v & ON != 0 {
                    let s = self.set;
                    let year = plain(s[0]) + if s[0] >= 0x80 { 1900 } else { 2000 };
                    self.base = days(year, plain(s[1]).clamp(1, 12), plain(s[2]).max(1)) * 86_400 + plain(s[3]) % 24 * 3600 + plain(s[4]) * 60 + plain(s[5]) - now;
                }
                self.control = v;
            }
            1..=7 => {
                if self.control & ON != 0 {
                    // (Set while it's going, it goes on from there.)
                    self.write(0, self.control & !ON, now);
                    self.set[r as usize - 1] = v;
                    self.write(0, self.control | ON, now);
                } else {
                    self.set[r as usize - 1] = v;
                }
            }
            8..=10 => self.alarm[r as usize - 8] = v,
            _ => {}
        }
    }
    /// Asked now and then: whether the alarm's just gone off.
    pub fn rings(&mut self, now: i64) -> bool {
        if now == self.seen {
            return false;
        }
        self.seen = now;
        let t = self.time(now);
        self.control & (ON | ALARM) == ON | ALARM && t[5] == 0 && t[2..5] == self.alarm
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        for (n, y, m, d) in [(0, 1970, 1, 1), (11_016, 2000, 2, 29), (11_017, 2000, 3, 1), (20_814, 2026, 12, 27)] {
            assert_eq!((date(n), days(y, m as i64, d as i64)), ((y, m, d), n));
        }
        let mut r = Rtc::new(11_016 * 86_400 + 13 * 3600 + 5 * 60 + 9);
        assert_eq!(r.time(0), [0, 2, 0x29, 0x13, 5, 9, 2]);
        r.write(0, 0, 50);
        for (i, v) in [0x21, 0x12, 0x31, 0x23, 0x59, 0x58, 5].into_iter().enumerate() {
            r.write(i as u8 + 1, v, 60);
        }
        assert_eq!(r.read(6, 99), 0x58);
        r.write(0, ON | ALARM, 100);
        assert_eq!(r.time(102), [0x22, 1, 1, 0, 0, 0, 0x26]);
        (8..11).for_each(|i| r.write(i, [1, 0, 1][i as usize - 8], 102));
        assert_eq!((103..200).filter(|t| r.rings(*t)).collect::<Vec<_>>(), [162]);
    }
}
