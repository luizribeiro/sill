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
    assert_eq!((report.ticks, report.window.max_gap), (1050, 650));
    assert_eq!(report.tsc_khz, 1);
}
