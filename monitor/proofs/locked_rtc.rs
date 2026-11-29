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

    assert!(peer.write(0x70, peer_index, || 0));
    let peer_data = peer.read(0x71, || 0);
    assert!(first.write(0x70, index, || 0));
    assert_eq!(first.read(0x70, || 0), Some(index));
    let expected = if (0x0a..=0x0d).contains(&(index & 0x7f)) {
        0
    } else {
        0xff
    };
    assert_eq!(first.read(0x71, || 0), Some(expected));
    assert!(first.write(0x71, data, || 0));
    assert!(!first.write(port, data, || 0));
    assert_eq!(first.read(port, || 0), None);
    assert_eq!(first.read(0x70, || 0), Some(index));
    assert_eq!(first.read(0x71, || 0), Some(expected));
    assert_eq!(peer.read(0x70, || 0), Some(peer_index));
    assert_eq!(peer.read(0x71, || 0), peer_data);
}

#[kani::proof]
fn firmware_high_memory_registers_preserve_the_guest_extent() {
    let bytes = u64::from(kani::any::<u32>());
    let mut firmware = Rtc::firmware(bytes, core::num::NonZeroU64::MIN, 0);
    let mut peer = Rtc::unavailable();
    let read = |rtc: &mut Rtc, index: u8| {
        assert!(rtc.write(0x70, index | 0x80, || 0));
        assert_eq!(rtc.read(0x70, || 0), Some(index | 0x80));
        assert!(rtc.write(0x71, kani::any(), || 0));
        rtc.read(0x71, || 0).unwrap()
    };
    let actual = u64::from(u16::from_le_bytes([
        read(&mut firmware, 0x34),
        read(&mut firmware, 0x35),
    ]));
    let total_blocks = bytes >> 16;
    if total_blocks < 256 {
        assert_eq!(actual, 0);
    } else {
        assert_eq!(actual + 256, total_blocks);
    }
    assert_eq!(read(&mut peer, 0x34), 0xff);
    assert_eq!(read(&mut peer, 0x35), 0xff);
}
