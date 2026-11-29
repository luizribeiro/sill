use core::num::NonZeroU64;

use super::calendar::Date;

const DIVIDER: u8 = 0x20;
const UIP: u8 = 0x80;
const HOUR_24: u8 = 2;

pub(super) struct Clock {
    rate: NonZeroU64,
    origin: u64,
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
            _ => return None,
        };
        Some(value)
    }

    fn ticks(&self, now: u64) -> u64 {
        now.wrapping_sub(self.origin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HZ: u64 = 4_096_000;

    #[test]
    fn reports_valid_time_and_an_update_window() {
        let origin = u64::MAX - HZ + 100;
        let clock = Clock::new(NonZeroU64::new(HZ).unwrap(), origin);
        let now = |delta| origin.wrapping_add(delta);
        assert_eq!(clock.read(0x0d, now(0)), Some(0x80));
        assert_eq!(clock.read(0x0a, now(HZ - 1001)), Some(0x26));
        assert_eq!(clock.read(0x0a, now(HZ - 1000)), Some(0xa6));
    }
}
