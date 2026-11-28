use super::{super::Completion, DATA, Guest, HEADER, HEADER_SIZE, RAM_SIZE, SECTOR_SIZE, STATUS};
use crate::virtio::Error;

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
