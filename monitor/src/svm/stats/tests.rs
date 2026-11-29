use super::*;

#[test]
fn reports_only_complete_driver_aligned_windows_and_excludes_the_reporting_gap() {
    let mut stats = Stats::new(1);
    stats.entered(GuestRole::Application, 1, 2);
    assert!(stats.driver_boundary(100).is_none());
    stats.entered(GuestRole::Driver, 110, 200);
    stats.entered(GuestRole::Application, 205, 499);
    assert!(stats.driver_boundary(500).is_none());
    stats.entered(GuestRole::Driver, 510, 605);
    stats.entered(GuestRole::Application, 610, 850);

    let report = stats.driver_boundary(1150).unwrap();
    assert_eq!(
        report.to_string(),
        "SILL_SCHED_STATS tsc_khz=1 window_ticks=1050 max_driver_gap_ticks=650 driver_entries=2 driver_entry_ticks=185 app_entries=2 app_entry_ticks=534 peer_entries=0 peer_entry_ticks=0"
    );
    stats.entered(GuestRole::ApplicationPeer, 1151, 1199);

    stats.start(1500);
    stats.entered(GuestRole::Driver, 1501, 1600);
    assert!(stats.driver_boundary(2499).is_none());
    let report = stats.driver_boundary(2700).unwrap();
    assert_eq!(report.ticks, 1200);
    assert_eq!(report.window.max_gap, 999);
    assert_eq!(report.window.guests[2].entries, 0);
}

#[test]
fn computes_wrapping_elapsed_ticks_and_saturates_each_accumulator() {
    let mut stats = Stats::new(1);
    let start = u64::MAX - 500;
    stats.start(start);
    stats.entered(GuestRole::Driver, start + 25, 14);
    stats.entered(GuestRole::Application, 20, 23);
    assert!(stats.driver_boundary(200).is_none());
    let app = &mut stats.window.as_mut().unwrap().guests[1];
    app.entries = u64::MAX;
    app.ticks = u64::MAX - 1;
    stats.entered(GuestRole::Application, 220, 235);
    let report = stats.driver_boundary(500).unwrap();
    assert_eq!(report.ticks, 1001);
    assert_eq!(report.window.max_gap, 701);
    assert_eq!(report.window.guests[0].ticks, 490);
    assert_eq!(report.window.guests[1].entries, u64::MAX);
    assert_eq!(report.window.guests[1].ticks, u64::MAX);
}
