use core::num::NonZeroU64;

use super::calendar::{CYCLE_SECONDS, Date};

const DIVIDER: u8 = 0x20;
const UIP: u8 = 0x80;
const SET: u8 = 0x80;
const BINARY: u8 = 4;
const HOUR_24: u8 = 2;

pub(super) struct Clock {
    rate: NonZeroU64,
    origin: u64,
    seconds: u64,
    rate_select: u8,
    control: u8,
    pending: Option<Date>,
    alarm: [u8; 3],
}

impl Clock {
    pub(super) fn new(rate: NonZeroU64, now: u64) -> Self {
        Self {
            rate,
            origin: now,
            seconds: Date::EPOCH.seconds().expect("valid RTC epoch"),
            rate_select: 6,
            control: HOUR_24,
            pending: None,
            alarm: [0; 3],
        }
    }

    pub(super) fn read(&self, index: u8, now: u64) -> Option<u8> {
        let value = match index {
            1 | 3 | 5 => self.alarm[usize::from(index / 2)],
            0x0a => {
                // The 32.768 kHz timebase starts its update eight ticks before rollover.
                let uip = self.pending.is_none()
                    && self.ticks(now) % self.rate.get()
                        >= self.rate.get() - self.rate.get() / 4096;
                DIVIDER | self.rate_select | if uip { UIP } else { 0 }
            }
            0x0b => self.control,
            0x0c => 0,
            0x0d => 0x80,
            0 | 2 | 4 | 6..=9 | 0x32 => self.read_date(index, now),
            _ => return None,
        };
        Some(value)
    }

    pub(super) fn write(&mut self, index: u8, value: u8, now: u64) {
        match index {
            1 | 3 | 5 => self.alarm[usize::from(index / 2)] = value,
            0x0a if value & 0x70 == DIVIDER => self.rate_select = value & 0x0f,
            0x0b => self.write_control(value, now),
            0 | 2 | 4 | 7..=9 | 0x32 => self.write_date(index, value),
            _ => {}
        }
    }

    fn ticks(&self, now: u64) -> u64 {
        now.wrapping_sub(self.origin)
    }

    fn seconds(&self, now: u64) -> u64 {
        (self.seconds + (self.ticks(now) / self.rate.get()) % CYCLE_SECONDS) % CYCLE_SECONDS
    }

    fn write_control(&mut self, value: u8, now: u64) {
        match (self.pending.is_some(), value & SET != 0) {
            (false, true) => {
                self.seconds = self.seconds(now);
                self.pending = Some(Date::at(self.seconds));
            }
            (true, false) => {
                self.seconds = self
                    .pending
                    .take()
                    .and_then(Date::seconds)
                    .unwrap_or(self.seconds);
                self.origin = now;
            }
            _ => {}
        }
        self.control = value & (SET | BINARY | HOUR_24);
    }

    fn read_date(&self, index: u8, now: u64) -> u8 {
        let date = self.pending.unwrap_or_else(|| Date::at(self.seconds(now)));
        if index == 4 && self.control & HOUR_24 == 0 {
            let hour = match date.hour % 12 {
                0 => 12,
                hour => hour,
            };
            return encode(hour, self.control) | if date.hour >= 12 { 0x80 } else { 0 };
        }
        encode(
            match index {
                0 => date.second,
                2 => date.minute,
                4 => date.hour,
                6 => date.weekday().unwrap_or(0),
                7 => date.day,
                8 => date.month,
                9 => (date.year % 100) as u8,
                0x32 => (date.year / 100) as u8,
                _ => unreachable!(),
            },
            self.control,
        )
    }

    fn write_date(&mut self, index: u8, value: u8) {
        let Some(date) = &mut self.pending else {
            return;
        };
        let hour_12 = index == 4 && self.control & HOUR_24 == 0;
        let Some(decoded) = decode(if hour_12 { value & 0x7f } else { value }, self.control) else {
            return;
        };
        match index {
            0 if decoded < 60 => date.second = decoded,
            2 if decoded < 60 => date.minute = decoded,
            4 if hour_12 && (1..=12).contains(&decoded) => {
                date.hour = decoded % 12 + if value & 0x80 != 0 { 12 } else { 0 };
            }
            4 if !hour_12 && decoded < 24 => date.hour = decoded,
            7 if (1..=31).contains(&decoded) => date.day = decoded,
            8 if (1..=12).contains(&decoded) => date.month = decoded,
            9 if decoded < 100 => date.year = date.year / 100 * 100 + u16::from(decoded),
            0x32 if (20..=23).contains(&decoded) => {
                date.year = u16::from(decoded) * 100 + date.year % 100
            }
            _ => {}
        }
    }
}

fn encode(value: u8, control: u8) -> u8 {
    if control & BINARY != 0 {
        value
    } else {
        (value / 10) << 4 | (value % 10)
    }
}

fn decode(value: u8, control: u8) -> Option<u8> {
    if control & BINARY != 0 {
        return Some(value);
    }
    let (tens, ones) = (value >> 4, value & 0xf);
    (tens < 10 && ones < 10).then_some(tens * 10 + ones)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HZ: u64 = 4_096_000;

    #[test]
    fn calendar_ticks_in_binary_or_bcd_with_an_update_window() {
        let origin = u64::MAX - HZ + 100;
        let mut clock = Clock::new(NonZeroU64::new(HZ).unwrap(), origin);
        let now = |delta| origin.wrapping_add(delta);
        assert_eq!(clock.read(0x0d, now(0)), Some(0x80));
        assert_eq!(clock.read(0x09, now(0)), Some(0x24));
        assert_eq!(clock.read(0x06, now(0)), Some(2));
        assert_eq!(clock.read(0x0a, now(HZ - 1001)), Some(0x26));
        assert_eq!(clock.read(0x0a, now(HZ - 1000)), Some(0xa6));
        assert_eq!(clock.read(0x00, now(HZ - 1)), Some(0));
        assert_eq!(clock.read(0x00, now(HZ)), Some(1));
        assert_eq!(clock.read(0x00, now(12 * HZ)), Some(0x12));
        clock.write(0x0b, 0x76, now(12 * HZ));
        assert_eq!(clock.read(0x0b, now(12 * HZ)), Some(6));
        assert_eq!(clock.read(0x00, now(12 * HZ)), Some(12));
        assert_eq!(clock.read(0x32, now(12 * HZ)), Some(20));
    }

    #[test]
    fn set_latches_time_and_invalid_edits_keep_the_last_valid_date() {
        let mut clock = Clock::new(NonZeroU64::new(HZ).unwrap(), 0);
        clock.write(0x08, 2, HZ);
        assert_eq!(clock.read(0x08, HZ), Some(1));
        clock.write(0x0b, SET, HZ);
        clock.write(0x04, 0x89, 2 * HZ);
        assert_eq!(clock.read(0x04, 9 * HZ), Some(0x89));
        assert_eq!(clock.read(0x00, 9 * HZ), Some(1));
        clock.write(0x08, 2, 9 * HZ);
        clock.write(0x07, 0x30, 9 * HZ);
        clock.write(0x0b, HOUR_24, 9 * HZ);
        assert_eq!(clock.read(0x08, 9 * HZ), Some(1));
        assert_eq!(clock.read(0x04, 9 * HZ), Some(0));
        assert_eq!(clock.read(0x00, 10 * HZ), Some(2));

        clock.write(0x0b, SET | HOUR_24, 10 * HZ);
        clock.write(0x08, 2, 10 * HZ);
        clock.write(0x07, 0x29, 10 * HZ);
        clock.write(0x04, 0x23, 10 * HZ);
        clock.write(0x02, 0x59, 10 * HZ);
        clock.write(0x00, 0x59, 10 * HZ);
        clock.write(0x0b, HOUR_24, 12 * HZ);
        assert_eq!(clock.read(0x07, 12 * HZ), Some(0x29));
        assert_eq!(clock.read(0x08, 13 * HZ), Some(3));
        assert_eq!(clock.read(0x07, 13 * HZ), Some(1));
    }
}

#[cfg(kani)]
#[kani::proof]
fn bcd_decoder_admits_only_two_decimal_digits_and_round_trips_them() {
    let raw: u8 = kani::any();
    let decoded = decode(raw, 0);
    assert_eq!(decoded.is_some(), raw >> 4 <= 9 && raw & 0x0f <= 9);
    if let Some(decoded) = decoded {
        assert_eq!(encode(decoded, 0), raw);
        assert!(decoded < 100);
    }
    assert_eq!(decode(raw, BINARY), Some(raw));
}
