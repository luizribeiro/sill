use super::{super::Completion, BOUNCE, DATA, Guest, HEADER, HEADER_SIZE, SECTOR_SIZE, STATUS};
use crate::virtio::Error;

#[test]
fn accepts_split_header_and_a_shared_data_and_status_descriptor() {
    let mut guest = Guest::new(2, true);
    guest.header(0, 0);
    guest.descriptor(0, HEADER, 8, false, Some(1));
    guest.descriptor(1, HEADER + 8, 8, false, Some(2));
    guest.descriptor(2, DATA, SECTOR_SIZE + 1, true, None);
    guest.ram[DATA + SECTOR_SIZE] = 0xff;
    guest.publish(0);
    let id = guest.block.dispatch(&mut guest.ram).unwrap().unwrap().id;
    let data = [0x9a; SECTOR_SIZE];
    assert!(
        guest
            .block
            .complete(&mut guest.ram, id, Completion::Read(&data))
            .unwrap()
    );
    assert_eq!(&guest.ram[DATA..DATA + SECTOR_SIZE], &data);
    assert_eq!(guest.ram[DATA + SECTOR_SIZE], 0);
    assert_eq!(guest.used(0), (1, 0, SECTOR_SIZE as u32 + 1));
}

#[test]
fn rejects_reversed_directions_beyond_capacity_and_over_bounce_limit() {
    for (command, sector, len, writable) in [
        (0, 0, SECTOR_SIZE, false),
        (1, 0, SECTOR_SIZE, true),
        (0, 64, SECTOR_SIZE, true),
        (1, 0, BOUNCE + SECTOR_SIZE, false),
        (0, 0, SECTOR_SIZE - 1, true),
    ] {
        let mut guest = Guest::new(64, true);
        guest.request(command, sector, Some((len, writable)));
        guest.ram[DATA..DATA + len].fill(0xab);
        assert!(guest.block.dispatch(&mut guest.ram).unwrap().is_none());
        assert_eq!(guest.ram[STATUS], 1);
        assert_eq!(
            guest.used(0),
            (1, 0, (if writable { len } else { 0 }) as u32 + 1)
        );
        assert_eq!(
            guest.ram[DATA..DATA + len],
            vec![if writable { 0 } else { 0xab }; len]
        );
    }
}

#[test]
fn rejects_missing_status_and_readable_descriptors_after_writable_descriptors() {
    for bad_order in [false, true] {
        let mut guest = Guest::new(4, true);
        guest.header(0, 0);
        if bad_order {
            guest.descriptor(0, DATA, SECTOR_SIZE, true, Some(1));
            guest.descriptor(1, HEADER, HEADER_SIZE, false, Some(2));
            guest.descriptor(2, STATUS, 1, true, None);
        } else {
            guest.descriptor(0, HEADER, HEADER_SIZE, false, None);
        }
        guest.publish(0);
        assert!(matches!(
            guest.block.dispatch(&mut guest.ram),
            Err(Error::Descriptor)
        ));
        assert_eq!(guest.used(0), (0, 0, 0));
        assert_eq!(guest.block.read(0x070) & 64, 64);
    }
}

#[test]
fn completes_unnegotiated_flush_and_unknown_commands_as_unsupported() {
    let mut guest = Guest::new(4, false);
    for (index, command) in [4, 11].into_iter().enumerate() {
        guest.request(command, 0, None);
        assert!(guest.block.dispatch(&mut guest.ram).unwrap().is_none());
        assert_eq!(guest.ram[STATUS], 2);
        assert_eq!(guest.used(index), (index as u16 + 1, 0, 1));
    }
    assert_eq!(guest.block.read(0x070), 15);
}
