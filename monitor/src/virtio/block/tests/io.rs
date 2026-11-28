use super::{BOUNCE, FLUSH_FEATURE, Guest, LIMIT_FEATURES, SEGMENT_SIZE};

#[test]
fn reads_block_identity_and_little_endian_capacity() {
    let guest = Guest::new(0x0000_0001_2345_6789, true);
    assert_eq!(guest.block.read(0x008), 2);
    assert_eq!(
        guest.block.read(0x010),
        (FLUSH_FEATURE | LIMIT_FEATURES) as u32
    );
    assert_eq!(guest.block.read(0x100), 0x2345_6789);
    assert_eq!(guest.block.read(0x104), 1);
    assert_eq!(guest.block.read(0x107), 0);
    assert_eq!(guest.block.read(0x108), SEGMENT_SIZE as u32);
    assert_eq!(
        guest.block.read(0x10c) as usize * guest.block.read(0x108) as usize,
        BOUNCE
    );
    assert_eq!(guest.block.read(0x110), 0);
}
