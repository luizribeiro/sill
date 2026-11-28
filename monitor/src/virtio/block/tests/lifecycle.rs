use super::{super::Completion, DATA, Guest, HEADER, HEADER_SIZE, RAM_SIZE, SECTOR_SIZE, STATUS};
use crate::virtio::Error;

#[test]
fn cancels_device_and_queue_reset_with_a_distinct_next_request_id() {
    for reset in [0x044, 0x070] {
        let mut guest = Guest::new(2, true);
        guest.request(4, 0, None);
        let stale = guest.block.dispatch(&mut guest.ram).unwrap().unwrap().id;
        guest.block.write(reset, 0);
        assert!(
            !guest
                .block
                .complete(&mut guest.ram, stale, Completion::Ack)
                .unwrap()
        );
        assert_eq!(guest.used(0), (0, 0, 0));
        assert_eq!(guest.ram[STATUS], 0xff);

        guest.block.write(0x070, 0);
        guest.ram.fill(0);
        guest.initialize(true);
        guest.request(4, 0, None);
        let current = guest.block.dispatch(&mut guest.ram).unwrap().unwrap().id;
        assert_ne!(stale, current);
        assert!(
            !guest
                .block
                .complete(&mut guest.ram, stale, Completion::Ack)
                .unwrap()
        );
        assert!(
            guest
                .block
                .complete(&mut guest.ram, current, Completion::Ack)
                .unwrap()
        );
        assert!(
            !guest
                .block
                .complete(&mut guest.ram, current, Completion::Ack)
                .unwrap()
        );
        assert_eq!(guest.used(0), (1, 0, 1));
    }
}

#[test]
fn permits_only_one_inflight_request_bound_to_its_guest_ram() {
    let mut guest = Guest::new(2, true);
    guest.request(4, 0, None);
    let header = HEADER + HEADER_SIZE;
    guest.ram.copy_within(HEADER..header, header);
    guest.descriptor(2, header, HEADER_SIZE, false, Some(3));
    guest.descriptor(3, STATUS + 1, 1, true, None);
    guest.publish(2);
    let first = guest.block.dispatch(&mut guest.ram).unwrap().unwrap().id;
    assert!(guest.block.dispatch(&mut guest.ram).unwrap().is_none());
    let mut other_ram = vec![0x77; RAM_SIZE];
    assert_eq!(
        guest.block.complete(&mut other_ram, first, Completion::Ack),
        Err(Error::Memory)
    );
    assert_eq!(other_ram, vec![0x77; RAM_SIZE]);
    assert!(
        guest
            .block
            .complete(&mut guest.ram, first, Completion::Ack)
            .unwrap()
    );
    let second = guest.block.dispatch(&mut guest.ram).unwrap().unwrap().id;
    assert_ne!(first, second);
    assert!(
        guest
            .block
            .complete(&mut guest.ram, second, Completion::Ack)
            .unwrap()
    );
    assert_eq!(guest.used(1), (2, 2, 1));
}

#[test]
fn converts_backend_errors_or_wrong_read_lengths_to_io_errors() {
    let mut guest = Guest::new(2, true);
    let short = [0x11; SECTOR_SIZE - 1];
    let long = [0x22; SECTOR_SIZE + 1];
    for (index, response) in [
        Completion::Read(&short),
        Completion::Read(&long),
        Completion::Ack,
        Completion::IoError,
    ]
    .into_iter()
    .enumerate()
    {
        guest.request(0, 0, Some((SECTOR_SIZE, true)));
        guest.ram[DATA..DATA + SECTOR_SIZE].fill(0x99);
        let id = guest.block.dispatch(&mut guest.ram).unwrap().unwrap().id;
        assert!(guest.block.complete(&mut guest.ram, id, response).unwrap());
        assert_eq!(guest.ram[STATUS], 1);
        assert_eq!(
            guest.used(index),
            (index as u16 + 1, 0, SECTOR_SIZE as u32 + 1)
        );
        assert_eq!(guest.ram[DATA..DATA + SECTOR_SIZE], [0; SECTOR_SIZE]);
    }
}
