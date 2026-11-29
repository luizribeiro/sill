use super::*;

#[kani::proof]
fn complete_driver_window_is_bounded_across_tsc_wrap() {
    let start: u64 = kani::any();
    let first_gap = u64::from(kani::any::<u16>());
    let second_gap = u64::from(kani::any::<u16>());
    kani::assume(first_gap < 1000 && first_gap + second_gap >= 1000);

    let middle = start.wrapping_add(first_gap);
    let end = middle.wrapping_add(second_gap);
    let mut stats = Stats::new(1);
    assert!(stats.driver_boundary(start).is_none());
    stats.entered(GuestRole::Driver, start, middle);
    assert!(stats.driver_boundary(middle).is_none());
    let driver_ticks = u64::from(kani::any::<u16>()).min(second_gap);
    stats.entered(GuestRole::Driver, middle, middle.wrapping_add(driver_ticks));
    stats.entered(
        GuestRole::Application,
        middle.wrapping_add(driver_ticks),
        end,
    );
    let report = stats.driver_boundary(end).unwrap();
    let [driver, app, peer] = report.window.guests;
    assert_eq!(report.ticks, first_gap + second_gap);
    assert_eq!(report.window.max_gap, first_gap.max(second_gap));
    assert_eq!(driver.ticks + app.ticks, report.ticks);
    assert_eq!(
        (driver.entries, app.entries, peer.entries, peer.ticks),
        (2, 1, 0, 0)
    );
    assert!(stats.window.is_none());
}

#[kani::proof]
fn selected_slot_accumulators_saturate_without_wrapping() {
    let entries: u64 = kani::any();
    let ticks: u64 = kani::any();
    let start: u64 = kani::any();
    let end: u64 = kani::any();
    let mut stats = Stats::new(1);
    stats.start(start);
    stats.window.as_mut().unwrap().guests[2] = Totals { entries, ticks };
    stats.entered(GuestRole::ApplicationPeer, start, end);
    let totals = stats.window.unwrap().guests[2];
    assert_eq!(totals.entries, entries.checked_add(1).unwrap_or(u64::MAX));
    let elapsed = end.wrapping_sub(start);
    assert_eq!(totals.ticks, ticks.checked_add(elapsed).unwrap_or(u64::MAX));
}
