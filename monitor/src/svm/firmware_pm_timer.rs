use core::num::NonZeroU64;

const TICKS_PER_SECOND: u64 = 3_579_545;
const COUNTER_MASK: u32 = (1 << 24) - 1;

pub(super) struct Timer {
    origin: u64,
    cycles_per_second: NonZeroU64,
}

impl Timer {
    pub(super) const fn new(origin: u64, cycles_per_second: NonZeroU64) -> Self {
        Self {
            origin,
            cycles_per_second,
        }
    }

    pub(super) fn read(&self, now: u64) -> u32 {
        let cycles = u128::from(now.wrapping_sub(self.origin));
        let ticks =
            cycles * u128::from(TICKS_PER_SECOND) / u128::from(self.cycles_per_second.get());
        (ticks as u32) & COUNTER_MASK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_tsc_cycles_to_acpi_ticks() {
        let origin = 19;
        let timer = Timer::new(origin, NonZeroU64::new(2_000_000).unwrap());
        assert_eq!(timer.read(origin), 0);
        assert_eq!(timer.read(origin + 1), 1);
        assert_eq!(timer.read(origin + 2), 3);
        assert_eq!(timer.read(origin + 2_000_000), 3_579_545);
    }

    #[test]
    fn wraps_the_tsc_and_the_24_bit_device_counter() {
        let origin = u64::MAX - 10;
        let timer = Timer::new(origin, NonZeroU64::new(TICKS_PER_SECOND).unwrap());
        assert_eq!(timer.read(origin.wrapping_add(11)), 11);
        let last = origin.wrapping_add(u64::from(COUNTER_MASK));
        assert_eq!(timer.read(last), COUNTER_MASK);
        assert_eq!(timer.read(last.wrapping_add(1)), 0);
        assert_eq!(timer.read(last.wrapping_add(2)), 1);
    }
}

#[cfg(kani)]
#[kani::proof]
fn timer_at_twice_the_pm_frequency_wraps_and_rounds_down() {
    let origin: u64 = kani::any();
    let ticks = 0x00ff_ff80 + u32::from(kani::any::<u8>());
    let phase: bool = kani::any();
    let elapsed = u64::from(ticks) * 2 + u64::from(phase);
    let timer = Timer::new(origin, NonZeroU64::new(2 * TICKS_PER_SECOND).unwrap());
    assert_eq!(
        timer.read(origin.wrapping_add(elapsed)),
        ticks & 0x00ff_ffff
    );
}
