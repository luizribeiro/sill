#[path = "../src/svm/legacy/rtc.rs"]
mod rtc;

use rtc::Rtc;

#[kani::proof]
fn each_guest_owns_an_inert_rtc_index() {
    let mut first = Rtc::unavailable();
    let mut peer = Rtc::unavailable();
    let index: u8 = kani::any();
    let peer_index: u8 = kani::any();
    let data: u8 = kani::any();
    let port: u16 = kani::any();
    kani::assume(port != 0x70 && port != 0x71);

    assert!(peer.write(0x70, peer_index));
    let peer_data = peer.read(0x71);
    assert!(first.write(0x70, index));
    assert_eq!(first.read(0x70), Some(index));
    let expected = if (0x0a..=0x0d).contains(&(index & 0x7f)) {
        0
    } else {
        0xff
    };
    assert_eq!(first.read(0x71), Some(expected));
    assert!(first.write(0x71, data));
    assert!(!first.write(port, data));
    assert_eq!(first.read(port), None);
    assert_eq!(first.read(0x70), Some(index));
    assert_eq!(first.read(0x71), Some(expected));
    assert_eq!(peer.read(0x70), Some(peer_index));
    assert_eq!(peer.read(0x71), peer_data);
}
