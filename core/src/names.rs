//! What the hardware's registers are called, where the system keeps things,
//! and what can interrupt.

pub const REGISTERS: [(u32, &str); 75] = [
    (0x20, "TRUN"), (0x22, "TREG0"), (0x23, "TREG1"), (0x24, "T01MOD"), (0x25, "TFFCR"), (0x26, "TREG2"), (0x27, "TREG3"), (0x28, "T23MOD"), (0x29, "TRDC"),
    (0x50, "SC0BUF"), (0x51, "SC0CR"), (0x52, "SC0MOD"), (0x53, "BR0CR"), (0x60, "ADREG0L"), (0x61, "ADREG0H"), (0x6D, "ADMOD"), (0x6E, "WDMOD"), (0x6F, "WDCR"),
    (0x70, "INTE0AD"), (0x71, "INTE45"), (0x72, "INTE67"), (0x73, "INTET01"), (0x74, "INTET23"), (0x77, "INTES0"), (0x79, "INTETC01"), (0x7A, "INTETC23"), (0x7C, "DMA0V"), (0x7D, "DMA1V"), (0x7E, "DMA2V"), (0x7F, "DMA3V"), (0x80, "CLOCK_GEAR"),
    (0x90, "RTC_CONTROL"), (0x91, "RTC_YEAR"), (0x92, "RTC_MONTH"), (0x93, "RTC_DAY"), (0x94, "RTC_HOUR"), (0x95, "RTC_MINUTE"), (0x96, "RTC_SECOND"), (0x97, "RTC_WEEKDAY"), (0x98, "ALARM_DAY"), (0x99, "ALARM_HOUR"), (0x9A, "ALARM_MINUTE"),
    (0xA0, "PSG_RIGHT"), (0xA1, "PSG_LEFT"), (0xA2, "DAC_LEFT"), (0xA3, "DAC_RIGHT"), (0xB0, "BUTTONS"), (0xB1, "PORT_IN"), (0xB2, "RTS"), (0xB8, "SOUND_ON"), (0xB9, "Z80_ON"), (0xBA, "Z80_NMI"), (0xBC, "Z80_MAIL"),
    (0x8000, "INT_CONTROL"), (0x8002, "WINDOW_X"), (0x8003, "WINDOW_Y"), (0x8004, "WINDOW_WIDTH"), (0x8005, "WINDOW_HEIGHT"), (0x8006, "FRAME_RATE"), (0x8008, "RASTER_X"), (0x8009, "RASTER_Y"), (0x8010, "STATUS"), (0x8012, "LCD_CONTROL"),
    (0x8020, "OFFSET_X"), (0x8021, "OFFSET_Y"), (0x8030, "PLANE_PRIORITY"), (0x8032, "SCROLL1_X"), (0x8033, "SCROLL1_Y"), (0x8034, "SCROLL2_X"), (0x8035, "SCROLL2_Y"), (0x8118, "BACKGROUND"), (0x87E0, "VIDEO_RESET"), (0x87E2, "VIDEO_MODE"), (0x87F0, "MODE_LOCK"),
    (0x8400, "LED_CONTROL"),
];
/// Where the system keeps what games ask it about.
const SYSTEM: [(u32, &str); 26] = [
    (0x6F80, "SYS_BATTERY"), (0x6F82, "SYS_BUTTONS"), (0x6F84, "SYS_BOOT"), (0x6F85, "SYS_SHUTDOWN"), (0x6F86, "SYS_ANSWER"), (0x6F87, "SYS_LANGUAGE"), (0x6F91, "SYS_KIND"),
    (0x6FB8, "ON_SWI3"), (0x6FBC, "ON_SWI4"), (0x6FC0, "ON_SWI5"), (0x6FC4, "ON_SWI6"), (0x6FC8, "ON_ALARM"), (0x6FCC, "ON_VBLANK"), (0x6FD0, "ON_Z80"), (0x6FD4, "ON_TIMER0"), (0x6FD8, "ON_TIMER1"), (0x6FDC, "ON_TIMER2"), (0x6FE0, "ON_TIMER3"),
    (0x6FE4, "ON_SENT"), (0x6FE8, "ON_RECEIVED"), (0x6FF0, "ON_DMA0"), (0x6FF4, "ON_DMA1"), (0x6FF8, "ON_DMA2"), (0x6FFC, "ON_DMA3"), (0x6F83, "SYS_ALLOWED"), (0x6F94, "SYS_THEME"),
];
/// The big parts of video memory, for naming what's in them.
const VIDEO: [(u32, u32, &str); 9] = [
    (0x8100, 0x18, "SHADES"), (0x8200, 0x80, "SPRITE_COLOURS"), (0x8280, 0x80, "PLANE1_COLOURS"), (0x8300, 0x80, "PLANE2_COLOURS"), (0x8800, 0x100, "SPRITES"), (0x8C00, 0x40, "SPRITE_PALETTES"), (0x9000, 0x800, "PLANE1"), (0x9800, 0x800, "PLANE2"), (0xA000, 0x2000, "TILES"),
];

/// A register's name, for an address it's at.
pub fn hardware(a: u32) -> Option<String> {
    let a = a & 0xFF_FFFF;
    if !matches!(a, 0..0x100 | 0x6F80..0x7000 | 0x8000..0xC000) {
        return None;
    }
    REGISTERS.iter().chain(&SYSTEM).find(|r| r.0 == a).map(|r| r.1.to_string()).or_else(|| {
        VIDEO.iter().find(|v| (v.0..v.0 + v.1).contains(&a)).map(|v| if a == v.0 { v.2.to_string() } else { format!("{}+${:X}", v.2, a - v.0) })
    })
}
pub fn address(n: &str) -> Option<u32> {
    all().find(|r| r.0.eq_ignore_ascii_case(n)).map(|r| r.1)
}
pub fn all() -> impl Iterator<Item = (String, u32)> {
    REGISTERS.iter().chain(&SYSTEM).map(|r| (r.1.to_string(), r.0)).chain(VIDEO.iter().map(|v| (v.2.to_string(), v.0)))
}

/// What can interrupt that anything here ever does: what to call it, its name for breakpoints, and its vector.
pub const INTERRUPTS: [(&str, &str, u8); 16] = [
    ("Power button", "power", 0x20), ("Watchdog", "watchdog", 0x24), ("Clock’s alarm", "alarm", 0x28), ("End of the picture", "vblank", 0x2C), ("Z80", "z80", 0x30), ("Timer 0", "timer0", 0x40), ("Timer 1", "timer1", 0x44), ("Timer 2", "timer2", 0x48),
    ("Timer 3", "timer3", 0x4C), ("Byte received", "received", 0x60), ("Byte sent", "sent", 0x64), ("Voltage read", "converted", 0x70), ("DMA 0 done", "dma0", 0x74), ("DMA 1 done", "dma1", 0x78), ("DMA 2 done", "dma2", 0x7C), ("DMA 3 done", "dma3", 0x80),
];

/// What the main processor stopped what it was doing for, by its vector.
pub fn vector(v: u8) -> String {
    match v {
        0 => "Reset".into(),
        8 => "Something that isn’t an instruction".into(),
        0x04..=0x1F => format!("SWI {}", v / 4),
        _ => INTERRUPTS.iter().find(|i| i.2 == v).map_or(format!("Vector ${v:02X}"), |i| i.0.into()),
    }
}
