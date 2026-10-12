//! The MVS's µPD4990A calendar clock (wiki "UPD4990", "REG_RTCCTRL", "REG_STATUS_A"; NEC's µPD4990A
//! datasheet). The board drives its serial interface: REG_RTCCTRL bit 0 DATA IN, bit 1 CLK, bit 2
//! STB; REG_STATUS_A bit 7 reads DATA OUT and bit 6 the time pulse TP.
//!
//! - **The serial chain** is 52 bits: DATA IN enters the 4-bit command register (at its bit 3), the
//!   command register's bit 0 feeds the 48-bit time register's bit 47, and the time register's
//!   bit 0 is DATA OUT. A rising CLK shifts the command register always, and the time register
//!   only in register-shift mode (command 1). So a time write is: command 1, then 48 data bits
//!   and the 4 bits of command 2 (52 clocks, the data bits ending in the time register), STB.
//! - **A rising STB** runs the command register: 0 register hold (DATA OUT is the 1 Hz signal),
//!   1 register shift, 2 time set (the time register into the counter), 3 time read (the counter
//!   into the time register), 4-7 TP at 64/256/2048/4096 Hz, 8-B TP every 1/10/30/60 s, C-E the
//!   interval timer (reset, start, stop), F test mode (ignored).
//! - **The time register**, from bit 0: second, minute, hour, day (BCD bytes), weekday (4 bits,
//!   Sunday 0), month (4 bits, binary 1-12), year (BCD byte, 00-99; every year divisible by 4 is
//!   a leap year, as the chip counts).
//!
//! The clock runs on emulated time (12 MHz 68000 cycles), so a run is deterministic: the frontend
//! sets it from the host clock at power-on, the tests from a fixed date.

/// 68000 cycles a second.
pub const CYCLES_PER_SECOND: u64 = 12_000_000;

/// The calendar, as READ_CALENDAR reports it (BCD; weekday Sunday = 0; the month in BCD too).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct Calendar {
    pub year: u8,
    pub month: u8,
    pub day: u8,
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Default for Calendar {
    /// The fixed date of tests and headless runs: Monday 2026-10-12, 12:00:00.
    fn default() -> Self {
        Calendar { year: 0x26, month: 0x10, day: 0x12, weekday: 1, hour: 0x12, minute: 0, second: 0 }
    }
}

fn bcd(v: u8) -> u32 {
    (v >> 4) as u32 * 10 + (v & 15) as u32
}

fn to_bcd(v: u32) -> u8 {
    (((v / 10) << 4) | (v % 10)) as u8
}

impl Calendar {
    /// From a civil date and time (year 2000-2099; the weekday is computed).
    pub fn from_civil(year: u32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> Calendar {
        // days since 2000-01-01, a Saturday
        let mut days = 0u32;
        for y in 2000..year {
            days += if y % 4 == 0 { 366 } else { 365 };
        }
        for m in 1..month {
            days += month_days(m, year % 100);
        }
        days += day - 1;
        Calendar {
            year: to_bcd(year % 100),
            month: to_bcd(month),
            day: to_bcd(day),
            weekday: ((days + 6) % 7) as u8,
            hour: to_bcd(hour),
            minute: to_bcd(minute),
            second: to_bcd(second),
        }
    }

    /// One second on.
    fn tick(&mut self) {
        let mut s = bcd(self.second) + 1;
        if s < 60 {
            self.second = to_bcd(s);
            return;
        }
        s = 0;
        self.second = to_bcd(s);
        let m = bcd(self.minute) + 1;
        if m < 60 {
            self.minute = to_bcd(m);
            return;
        }
        self.minute = 0;
        let h = bcd(self.hour) + 1;
        if h < 24 {
            self.hour = to_bcd(h);
            return;
        }
        self.hour = 0;
        self.weekday = (self.weekday + 1) % 7;
        let (y, mo) = (bcd(self.year), bcd(self.month).clamp(1, 12));
        let d = bcd(self.day) + 1;
        if d <= month_days(mo, y) {
            self.day = to_bcd(d);
            return;
        }
        self.day = 1;
        if mo < 12 {
            self.month = to_bcd(mo + 1);
            return;
        }
        self.month = 1;
        self.year = to_bcd((y + 1) % 100);
    }

    /// The time register's 48 bits.
    fn to_bits(self) -> u64 {
        self.second as u64
            | (self.minute as u64) << 8
            | (self.hour as u64) << 16
            | (self.day as u64) << 24
            | ((self.weekday & 15) as u64) << 32
            | ((bcd(self.month) & 15) as u64) << 36
            | (self.year as u64) << 40
    }

    fn from_bits(v: u64) -> Calendar {
        Calendar {
            second: v as u8,
            minute: (v >> 8) as u8,
            hour: (v >> 16) as u8,
            day: (v >> 24) as u8,
            weekday: (v >> 32) as u8 & 15,
            month: to_bcd(((v >> 36) & 15) as u32),
            year: (v >> 40) as u8,
        }
    }
}

fn month_days(month: u32, year: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The time pulse: a square wave of `period` cycles (TP is high in its first half).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
enum Pulse {
    /// Every 1/n s.
    Hz(u32),
    /// Every n s, from the interval timer's start; stopped holds TP.
    Interval { seconds: u32, running: bool, from: u64, held: bool },
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct Rtc {
    pub now: Calendar,
    /// Cycles into the current second.
    sub: u64,
    /// The cycle count the clock has run to.
    at: u64,
    command: u8,
    time: u64,
    /// The latched mode (a command 0-3).
    mode: u8,
    pulse: Pulse,
    /// The last REG_RTCCTRL value (for the CLK and STB edges).
    lines: u8,
}

impl Default for Rtc {
    fn default() -> Self {
        Rtc::new(Calendar::default())
    }
}

impl Rtc {
    pub fn new(now: Calendar) -> Rtc {
        Rtc { now, sub: 0, at: 0, command: 0, time: 0, mode: 0, pulse: Pulse::Hz(64), lines: 0 }
    }

    /// Runs the clock to cycle `clock`.
    pub fn run_to(&mut self, clock: u64) {
        if clock <= self.at {
            return;
        }
        self.sub += clock - self.at;
        self.at = clock;
        while self.sub >= CYCLES_PER_SECOND {
            self.sub -= CYCLES_PER_SECOND;
            self.now.tick();
        }
    }

    /// A REG_RTCCTRL write at cycle `clock`.
    pub fn write(&mut self, v: u8, clock: u64) {
        self.run_to(clock);
        let rise = v & !self.lines;
        if rise & 2 != 0 {
            let din = (v & 1) as u64;
            if self.mode == 1 {
                self.time = (self.time >> 1) | ((self.command & 1) as u64) << 47;
            }
            self.command = (self.command >> 1) | (din as u8) << 3;
        }
        if rise & 4 != 0 {
            self.strobe(clock);
        }
        self.lines = v & 7;
    }

    fn strobe(&mut self, clock: u64) {
        match self.command {
            0 | 1 => self.mode = self.command,
            2 => {
                self.now = Calendar::from_bits(self.time);
                self.sub = 0;
                self.mode = 2;
            }
            3 => {
                self.time = self.now.to_bits();
                self.mode = 3;
            }
            4..=7 => self.pulse = Pulse::Hz([64, 256, 2048, 4096][self.command as usize - 4]),
            8..=0xB => {
                let seconds = [1, 10, 30, 60][self.command as usize - 8];
                self.pulse = Pulse::Interval { seconds, running: true, from: clock, held: false };
            }
            0xC..=0xE => {
                if let Pulse::Interval { seconds, running, from, held } = self.pulse {
                    let (running, from, held) = match self.command {
                        0xC => (running, clock, false),
                        0xD => (true, clock, held),
                        _ => (false, from, Self::interval_tp(seconds, from, clock)),
                    };
                    self.pulse = Pulse::Interval { seconds, running, from, held };
                }
            }
            _ => {}
        }
    }

    fn interval_tp(seconds: u32, from: u64, clock: u64) -> bool {
        let period = seconds as u64 * CYCLES_PER_SECOND;
        (clock - from.min(clock)) % period < period / 2
    }

    /// DATA OUT at cycle `clock`: the time register's bit 0, or the 1 Hz signal in register-hold
    /// mode.
    pub fn data_out(&self, clock: u64) -> bool {
        if self.mode == 0 {
            (self.sub + clock.saturating_sub(self.at)) % CYCLES_PER_SECOND < CYCLES_PER_SECOND / 2
        } else {
            self.time & 1 != 0
        }
    }

    /// TP at cycle `clock`.
    pub fn tp(&self, clock: u64) -> bool {
        match self.pulse {
            Pulse::Hz(hz) => {
                let period = CYCLES_PER_SECOND / hz as u64;
                clock % period < period / 2
            }
            Pulse::Interval { seconds, running: true, from, .. } => Self::interval_tp(seconds, from, clock),
            Pulse::Interval { held, .. } => held,
        }
    }

    /// SETUP_CALENDAR.
    pub fn set(&mut self, c: Calendar) {
        self.now = c;
        self.sub = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Clocks `bits` (LSB first, `n` of them) and a command, as a game would.
    fn send(r: &mut Rtc, bits: u64, n: u32, clock: &mut u64) {
        for i in 0..n {
            let d = (bits >> i) as u8 & 1;
            r.write(d, *clock);
            r.write(d | 2, *clock);
            *clock += 10;
        }
        r.write(0, *clock);
    }

    fn command(r: &mut Rtc, c: u8, clock: &mut u64) {
        send(r, c as u64, 4, clock);
        r.write(4, *clock);
        r.write(0, *clock);
    }

    fn read_time(r: &mut Rtc, clock: &mut u64) -> Calendar {
        command(r, 3, clock);
        command(r, 1, clock);
        let mut v = 0u64;
        for i in 0..48 {
            v |= (r.data_out(*clock) as u64) << i;
            r.write(2, *clock);
            r.write(0, *clock);
        }
        Calendar::from_bits(v)
    }

    #[test]
    fn the_calendar_counts_through_a_leap_day_and_a_year_end() {
        let mut c = Calendar::from_civil(2028, 2, 28, 23, 59, 59);
        assert_eq!(c.weekday, 1, "2028-02-28 is a Monday");
        c.tick();
        assert_eq!((c.month, c.day, c.hour, c.weekday), (0x02, 0x29, 0, 2));
        let mut c = Calendar::from_civil(2026, 12, 31, 23, 59, 59);
        c.tick();
        assert_eq!((c.year, c.month, c.day), (0x27, 0x01, 0x01));
        assert_eq!(Calendar::from_civil(2026, 10, 12, 12, 0, 0), Calendar::default());
    }

    #[test]
    fn a_time_read_through_the_serial_lines() {
        let mut r = Rtc::default();
        let mut clock = 0;
        assert_eq!(read_time(&mut r, &mut clock), Calendar::default());
        r.run_to(clock + 61 * CYCLES_PER_SECOND);
        let mut clock = clock + 61 * CYCLES_PER_SECOND;
        let t = read_time(&mut r, &mut clock);
        assert_eq!((t.minute, t.second), (0x01, 0x01), "61 s of emulated time");
    }

    #[test]
    fn a_time_set_through_the_serial_lines() {
        let mut r = Rtc::default();
        let mut clock = 0;
        let want = Calendar::from_civil(2031, 7, 4, 9, 30, 15);
        command(&mut r, 1, &mut clock);
        // 48 data bits, then command 2's bits through the same chain, and STB
        send(&mut r, want.to_bits(), 48, &mut clock);
        send(&mut r, 2, 4, &mut clock);
        r.write(4, clock);
        r.write(0, clock);
        assert_eq!(r.now, want);
        assert_eq!(read_time(&mut r, &mut clock), want);
    }

    #[test]
    fn the_time_pulse_rates() {
        let mut r = Rtc::default();
        let high = |r: &Rtc, from: u64, n: u64, step: u64| (0..n).filter(|i| r.tp(from + i * step)).count();
        // 64 Hz at power-on: half of the samples across whole periods
        assert_eq!(high(&r, 0, 1000, CYCLES_PER_SECOND / 64 / 10), 500);
        let mut clock = 0;
        command(&mut r, 8, &mut clock); // every second
        let start = clock;
        assert!(r.tp(start));
        assert!(!r.tp(start + CYCLES_PER_SECOND * 3 / 4));
        assert!(r.tp(start + CYCLES_PER_SECOND + 1));
        // stopped, TP holds
        let mut c2 = start + CYCLES_PER_SECOND * 3 / 4;
        command(&mut r, 0xE, &mut c2);
        assert!(!r.tp(c2 + CYCLES_PER_SECOND / 2));
    }
}
