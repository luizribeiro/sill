use super::Slots;

fn check_entry_failure(peer: bool, already_running: bool, shutdown_exit: bool) {
    const COMMAND: u16 = 0x5e0;
    let mut slots = Slots::new(true);
    assert_eq!(
        slots.access(true, COMMAND, 4, false, 0x0101),
        Some((0, None))
    );
    assert_eq!(
        slots.access(true, COMMAND, 4, false, 0x0201),
        Some((0, None))
    );
    slots.get_mut(!peer).unwrap().record_entry(true);

    let failed = slots.get_mut(peer).unwrap();
    if already_running {
        failed.record_entry(true);
    }
    failed.record_entry(false);
    failed.record_exit(shutdown_exit);
    failed.record_entry(true);
    assert!(!failed.runnable());
    assert!(slots.get(!peer).unwrap().runnable());

    let (id, status_port, other_id, other_port) = if peer {
        (2, 0x5e8, 1, 0x5e4)
    } else {
        (1, 0x5e4, 2, 0x5e8)
    };
    assert_eq!(
        slots.access(true, COMMAND, 4, false, (id << 8) | 1),
        Some((0, None))
    );
    assert_eq!(
        slots.access(true, COMMAND, 4, true, 0),
        Some((0x0301, None))
    );
    assert_eq!(
        slots.access(true, status_port, 4, true, 0),
        Some((0x0200_0401 | (id << 16), None))
    );
    assert_eq!(
        slots.access(true, other_port, 4, true, 0),
        Some((0x0201 | (other_id << 16), None))
    );
}

#[cfg(test)]
#[test]
fn reports_entry_failure_before_or_after_the_first_successful_entry() {
    for peer in [false, true] {
        for already_running in [false, true] {
            check_entry_failure(peer, already_running, false);
            check_entry_failure(peer, already_running, true);
        }
    }
}

#[cfg(kani)]
#[kani::proof]
fn invalid_entry_keeps_its_wire_reason_and_preserves_peer_state() {
    check_entry_failure(kani::any(), kani::any(), kani::any());
}
