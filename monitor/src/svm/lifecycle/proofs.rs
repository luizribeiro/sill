use super::{Event, Failure, Lifecycle, State, StopReason};

fn any_state() -> State {
    match kani::any::<u8>() {
        0 => State::Empty,
        1 => State::Starting,
        2 => State::Running,
        3 => State::Stopped(StopReason::Operator),
        4 => State::Stopped(StopReason::GuestShutdown),
        5 => State::Failed(Failure::Prepare),
        6 => State::Failed(Failure::Entry),
        _ => State::Failed(Failure::GuestExit),
    }
}

#[kani::proof]
fn access_requires_the_driver_and_preserves_state_on_rejection() {
    // The runtime supplies the authoritative role and invokes access serially.
    let driver: bool = kani::any();
    let port: u16 = kani::any();
    let width: u8 = kani::any();
    let input: bool = kani::any();
    let word: u32 = kani::any();
    let state = any_state();
    let reply: u32 = kani::any();
    let id = if kani::any() { 1 } else { 2 };
    let mut slot = Lifecycle { state, reply, id };
    assert_eq!(
        slot.wants_replacement(driver, port, width, input, word),
        driver
            && width == 4
            && port == 0x5e0
            && !input
            && word == 1
            && id == 1
            && matches!(state, State::Stopped(_) | State::Failed(_))
    );
    let returned = slot.access(driver, port, width, input, word);

    let accessible = driver && width == 4 && (port == 0x5e0 || (input && port == 0x5e4));
    assert_eq!(returned.is_some(), accessible);
    if !accessible || input {
        assert_eq!(slot.state, state);
        assert_eq!(slot.reply, reply);
    } else {
        let creates = word == 0x0001 && state == State::Empty;
        let stop_word = (u32::from(id) << 8) | 2;
        let stops = word == stop_word && matches!(state, State::Starting | State::Running);
        assert_eq!(slot.state != state, creates || stops);
        assert_eq!(!state.runnable() && slot.state.runnable(), creates);
        if creates {
            assert_eq!(slot.state, State::Starting);
        }
        if stops {
            assert_eq!(slot.state, State::Stopped(StopReason::Operator));
        }
        let expected_reply = if creates || stops {
            0x0101 | (u32::from(id) << 16)
        } else if matches!(word, 0x0001 | 0x0102 | 0x0202) {
            0x0301
        } else {
            0x0201
        };
        assert_eq!(slot.reply, expected_reply);
    }
}

#[kani::proof]
fn every_terminal_reason_is_non_runnable_and_absorbs_every_event() {
    let state = any_state();
    kani::assume(matches!(state, State::Stopped(_) | State::Failed(_)));
    let event = match kani::any::<u8>() {
        0 => Event::Create,
        1 => Event::Entered,
        2 => Event::Stop,
        3 => Event::GuestShutdown,
        4 => Event::PrepareFailed,
        5 => Event::EntryFailed,
        _ => Event::GuestFailed,
    };
    let mut slot = state;
    assert!(!slot.runnable());
    assert!(!slot.apply(event));
    assert_eq!(slot, state);
}
