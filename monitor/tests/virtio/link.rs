use crate::net_link::NetLink;

use super::fixtures::{FRAME, QueueFixture, negotiate};

#[test]
fn completes_transmit_when_peer_is_offline_without_replaying_the_frame() {
    let mut link = NetLink::new();
    let mut sender = [0; 4096];
    let mut receiver = [0; 4096];

    let tx = QueueFixture::init(link.interface(0), 1, 0x100);
    negotiate(link.interface(0), 0);
    link.interface(0).write(0x70, 15);
    sender[0x80c..0x80c + FRAME.len()].copy_from_slice(FRAME);
    tx.descriptor(&mut sender, 0, 0x800, (12 + FRAME.len()) as u32, 0, 0);
    tx.publish(&mut sender, 0);

    assert_eq!(
        link.service([Some(&mut sender), None, None], false),
        [Ok(()); 3]
    );
    assert_eq!(tx.used_index(&sender), 1);

    let rx = QueueFixture::init(link.interface(1), 0, 0x100);
    negotiate(link.interface(1), 0);
    link.interface(1).write(0x70, 15);
    rx.descriptor(&mut receiver, 0, 0x800, 128, 2, 0);
    rx.publish(&mut receiver, 0);

    assert_eq!(
        link.service([Some(&mut sender), Some(&mut receiver), None], false),
        [Ok(()); 3]
    );
    assert_eq!(rx.used_index(&receiver), 0);
}
