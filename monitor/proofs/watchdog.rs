#[path = "../src/svm/watchdog/feed.rs"]
mod watchdog;

use core::num::NonZeroU64;
use watchdog::FeedSchedule;

#[kani::proof]
fn a_feed_requires_elapsed_time_and_advances_the_schedule() {
    let last = kani::any::<u64>();
    let ticks = kani::any::<u64>();
    kani::assume(ticks > 0);
    let interval = NonZeroU64::new(ticks).unwrap();
    let mut schedule = FeedSchedule::new(last, interval);
    let elapsed = kani::any::<u64>();
    let now = last.wrapping_add(elapsed);
    let fed = schedule.record_progress(now);
    assert_eq!(fed, elapsed >= ticks);

    let next = now.wrapping_add(kani::any());
    let previous_feed = if fed { now } else { last };
    assert_eq!(
        schedule.record_progress(next),
        next.wrapping_sub(previous_feed) >= ticks
    );
}
