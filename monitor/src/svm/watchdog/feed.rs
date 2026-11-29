use core::num::NonZeroU64;

pub(super) struct FeedSchedule {
    last: u64,
    interval: NonZeroU64,
}

impl FeedSchedule {
    pub(super) fn new(now: u64, interval: NonZeroU64) -> Self {
        Self {
            last: now,
            interval,
        }
    }

    pub(super) fn record_progress(&mut self, now: u64) -> bool {
        if now.wrapping_sub(self.last) < self.interval.get() {
            return false;
        }
        self.last = now;
        true
    }
}
