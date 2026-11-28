use super::Transport;

#[test]
fn one_queue_device_exposes_its_own_identity_and_features_across_reset() {
    let mut transport = Transport::<1>::new(2, 1 << 9);
    assert_eq!(transport.read(0x008), 2);
    assert_eq!(transport.read(0x010), 1 << 9);
    transport.write(0x014, 1);
    assert_eq!(transport.read(0x010), 1);

    transport.write(0x030, 1);
    assert_eq!(transport.read(0x034), 0);
    transport.write(0x030, 0);
    assert!(transport.read(0x034) >= 8);
    transport.write(0x038, 8);
    transport.write(0x044, 1);
    assert_eq!(transport.read(0x044), 1);

    transport.write(0x070, 3);
    transport.write(0x024, 1);
    transport.write(0x020, 1);
    transport.write(0x024, 0);
    transport.write(0x020, 1 << 9);
    transport.write(0x070, 15);
    assert!(transport.active());
    assert!(transport.negotiated(1 << 9));

    transport.write(0x070, 0);
    assert!(!transport.active());
    assert!(!transport.negotiated(1 << 9));
    assert_eq!(transport.read(0x044), 0);
    assert_eq!(transport.read(0x070), 0);
    assert!(!transport.interrupt_pending());
    assert_eq!(transport.read(0x008), 2);
    assert_eq!(transport.read(0x010), 1 << 9);
}
