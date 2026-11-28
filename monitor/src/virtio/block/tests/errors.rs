use super::{super::Completion, BOUNCE, DATA, Guest, HEADER, HEADER_SIZE, SECTOR_SIZE, STATUS};
use crate::virtio::Error;

#[test]
fn short_header_with_status_completes_a_zeroed_prefix() {
    let mut guest = Guest::new(2, true);
    guest.header(0, 0);
    guest.descriptor(0, HEADER, HEADER_SIZE - 1, false, Some(1));
    guest.descriptor(1, DATA, SECTOR_SIZE, true, Some(2));
    guest.descriptor(2, STATUS, 1, true, None);
    guest.ram[DATA..DATA + SECTOR_SIZE].fill(0x45);
    guest.ram[STATUS] = 0xff;
    guest.publish(0);
    assert!(guest.block.dispatch(&mut guest.ram).unwrap().is_none());
    assert_eq!(guest.ram[DATA..DATA + SECTOR_SIZE], [0; SECTOR_SIZE]);
    assert_eq!(guest.ram[STATUS], 1);
    assert_eq!(guest.used(0), (1, 0, SECTOR_SIZE as u32 + 1));
    assert_eq!(guest.block.read(0x070), 15);
}

#[test]
fn oversized_writable_payload_resets_without_touching_ram() {
    let mut guest = Guest::new(64, true);
    let len = BOUNCE + SECTOR_SIZE;
    guest.request(0, 0, Some((len, true)));
    guest.ram[DATA..DATA + len].fill(0xb6);
    let original = guest.ram.clone();
    assert!(matches!(
        guest.block.dispatch(&mut guest.ram),
        Err(Error::Descriptor)
    ));
    assert_eq!(guest.ram, original);
    assert_eq!(guest.block.read(0x070) & 64, 64);
}

#[test]
fn stale_completion_after_reset_cannot_write_a_read_payload() {
    let mut guest = Guest::new(2, true);
    guest.request(0, 0, Some((SECTOR_SIZE, true)));
    let first = guest.block.dispatch(&mut guest.ram).unwrap().unwrap().id;
    guest.block.write(0x070, 0);
    guest.ram.fill(0);
    guest.initialize(true);
    guest.request(0, 0, Some((SECTOR_SIZE, true)));
    let current = guest.block.dispatch(&mut guest.ram).unwrap().unwrap().id;
    guest.ram[DATA..DATA + SECTOR_SIZE].fill(0x81);
    let original = guest.ram.clone();
    assert!(
        !guest
            .block
            .complete(
                &mut guest.ram,
                first,
                Completion::Read(&[0x13; SECTOR_SIZE])
            )
            .unwrap()
    );
    assert_eq!(guest.ram, original);
    assert!(
        guest
            .block
            .complete(
                &mut guest.ram,
                current,
                Completion::Read(&[0x55; SECTOR_SIZE])
            )
            .unwrap()
    );
    assert_eq!(guest.ram[DATA..DATA + SECTOR_SIZE], [0x55; SECTOR_SIZE]);
    assert_eq!(guest.ram[STATUS], 0);
}
