pub(super) const MACS: [[u8; 6]; 3] = [[2, 0, 0, 0, 0, 1], [2, 0, 0, 0, 0, 2], [2, 0, 0, 0, 0, 3]];

pub(super) fn delivers(source: usize, target: usize, packet: &[u8], routed: bool) -> bool {
    if source == target || (source != 0 && target != 0) {
        return false;
    }
    if !routed {
        return true;
    }
    if packet.len() < 14 || (source != 0 && packet[6..12] != MACS[source]) {
        return false;
    }
    packet[0] & 1 != 0 || packet[..6] == MACS[target]
}

#[cfg(test)]
#[test]
fn ports_route_unicast_and_keep_application_traffic_on_the_driver_link() {
    let mut frame = [0; 14];
    frame[..6].copy_from_slice(&MACS[2]);
    for target in 0..MACS.len() {
        assert_eq!(delivers(0, target, &frame, true), target == 2);
    }
    frame[..6].fill(0xff);
    for target in 0..MACS.len() {
        assert_eq!(delivers(0, target, &frame, true), target != 0);
    }
    frame[6..12].copy_from_slice(&MACS[1]);
    assert!(delivers(1, 0, &frame, true));
    assert!(!delivers(1, 2, &frame, true));
    assert!(!delivers(2, 0, &frame, true));
    assert!(!delivers(1, 0, &frame[..13], true));
    frame[..6].copy_from_slice(&MACS[2]);
    assert!(!delivers(1, 0, &frame, true));
}
