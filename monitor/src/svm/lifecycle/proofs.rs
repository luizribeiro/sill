use super::{Event, Failure, Lifecycle, Slots, State, StopReason};

fn any_state() -> State {
    match kani::any::<u8>() {
        0 => State::Empty,
        1 => State::Starting,
        2 => State::Running,
        3 => State::Stopped(StopReason::Operator),
        4 => State::Stopped(StopReason::GuestShutdown),
        5 => State::Failed(Failure::Prepare),
        6 => State::Failed(Failure::Entry),
        7 => State::Failed(Failure::GuestExit),
        _ => State::Failed(Failure::StorageStartup),
    }
}

#[kani::proof]
fn missed_storage_deadline_prevents_first_entry() {
    let before = any_state();
    let mut slot = Lifecycle::new();
    slot.state = before;
    assert_eq!(
        slot.waiting_for_first_entry(),
        matches!(before, State::Empty | State::Starting)
    );
    slot.storage_startup_expired();
    if matches!(before, State::Empty | State::Starting) {
        assert_eq!(slot.state, State::Failed(Failure::StorageStartup));
        slot.record_entry(true);
        assert!(!slot.runnable());
    } else {
        assert_eq!(slot.state, before);
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn concurrent_access_can_only_mutate_the_authorized_target() {
    let driver = kani::any();
    let port = kani::any();
    let width = kani::any();
    let input = kani::any();
    let word = kani::any();
    let mut slots = Slots::new(true);
    let previous_peer = kani::any();
    let seed = if previous_peer { 0x0201 } else { 0x0101 };
    slots.access(true, 0x5e0, 4, false, seed).unwrap();
    let before = [any_state(), any_state()];
    let replies = [kani::any(), kani::any()];
    for peer in [false, true] {
        let slot = slots.get_mut(peer).unwrap();
        slot.state = before[usize::from(peer)];
        slot.reply = replies[usize::from(peer)];
    }

    let result = slots.access(driver, port, width, input, word);
    let allowed =
        driver && width == 4 && (port == 0x5e0 || (input && matches!(port, 0x5e4 | 0x5e8)));
    assert_eq!(result.is_some(), allowed);
    let target_peer = matches!(word, 0x0201 | 0x0202);
    if !allowed || input {
        let expected = replies[usize::from(previous_peer)];
        assert_eq!(
            slots.access(true, 0x5e0, 4, true, 0),
            Some((expected, None))
        );
    }
    for peer in [false, true] {
        let index = usize::from(peer);
        let slot = slots.get(peer).unwrap();
        assert_eq!(usize::from(slot.id), index + 1);
        if !allowed || input || peer != target_peer {
            assert_eq!(slot.state, before[index]);
            assert_eq!(slot.reply, replies[index]);
        }
    }
    if allowed && !input {
        let initial = before[usize::from(target_peer)];
        let target = slots.get(target_peer).unwrap();
        let creates = matches!(word, 1 | 0x0101 | 0x0201) && initial == State::Empty;
        let stops = matches!(word, 0x0102 | 0x0202) && initial.runnable();
        assert_eq!(target.state != initial, creates || stops);
        assert_eq!(result, Some((0, stops.then_some(target_peer))));
        let reply = target.reply;
        assert_eq!(slots.access(true, 0x5e0, 4, true, 0), Some((reply, None)));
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
        6 => Event::GuestFailed,
        _ => Event::StorageStartupExpired,
    };
    let mut slot = state;
    assert!(!slot.runnable());
    assert!(!slot.apply(event));
    assert_eq!(slot, state);
}
