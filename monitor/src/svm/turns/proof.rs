use super::*;

#[kani::proof]
#[kani::unwind(10)]
fn reserved_turns_hold_across_wrap_and_skip_ineligible_guests() {
    let roles = [Driver, Application, ApplicationPeer];
    let eligible: [bool; 8] = kani::any();
    let before_driver_stops: usize = kani::any_where(|&turns| turns <= 4);
    let mut driver_turns = 0;
    let mut app_turns = [0; 2];
    let mut apps_since_driver = 0;
    let mut next_application = Application;

    for (index, &role) in schedule(&roles, true).iter().cycle().take(8).enumerate() {
        if role == Driver {
            if driver_turns < before_driver_stops {
                assert!(apps_since_driver <= usize::from(driver_turns != 0));
                apps_since_driver = 0;
                driver_turns += 1;
            }
        } else {
            assert_eq!(role, next_application);
            next_application = if next_application == Application {
                ApplicationPeer
            } else {
                Application
            };
            let ran = usize::from(eligible[index]);
            app_turns[usize::from(role == ApplicationPeer)] += ran;
            apps_since_driver += ran;
        }
    }
    assert_eq!(driver_turns, before_driver_stops);
    assert_eq!(
        app_turns[0],
        usize::from(eligible[1]) + usize::from(eligible[5])
    );
    assert_eq!(
        app_turns[1],
        usize::from(eligible[3]) + usize::from(eligible[7])
    );
    if before_driver_stops == 4 {
        assert!(apps_since_driver <= 1);
    }
    assert_eq!(schedule(&roles, false), roles);
}
