use super::{
    super::{Completion, Dispatch, Request},
    BOUNCE, DATA, FLUSH_FEATURE, Guest, LIMIT_FEATURES, SECTOR_SIZE, SEGMENT_SIZE, STATUS,
};

struct MemoryDisk {
    bytes: [u8; 3 * SECTOR_SIZE],
    flushes: usize,
}

impl MemoryDisk {
    fn service(&mut self, dispatch: Dispatch<'_>) -> Completion<'_> {
        match dispatch.request {
            Request::Read { offset, len } => {
                let start = offset as usize;
                Completion::Read(&self.bytes[start..start + len])
            }
            Request::Write { offset, len } => {
                let start = offset as usize;
                self.bytes[start..start + len].copy_from_slice(dispatch.write_data.unwrap());
                Completion::Ack
            }
            Request::Flush => {
                self.flushes += 1;
                Completion::Ack
            }
        }
    }
}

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

#[test]
fn dispatches_write_read_and_flush_to_a_memory_disk() {
    let mut guest = Guest::new(3, true);
    let mut disk = MemoryDisk {
        bytes: [0; 3 * SECTOR_SIZE],
        flushes: 0,
    };
    let data: [u8; SECTOR_SIZE] = core::array::from_fn(|index| index as u8 ^ 0x9a);
    guest.request(1, 1, Some((SECTOR_SIZE, false)));
    guest.ram[DATA..DATA + SECTOR_SIZE].copy_from_slice(&data);
    let dispatch = guest.block.dispatch(&mut guest.ram).unwrap().unwrap();
    let id = dispatch.id;
    assert_eq!(dispatch.write_data, Some(data.as_slice()));
    let completion = disk.service(dispatch);
    assert!(
        guest
            .block
            .complete(&mut guest.ram, id, completion)
            .unwrap()
    );
    assert_eq!(guest.used(0), (1, 0, 1));
    assert_eq!(guest.ram[STATUS], 0);
    assert_eq!(&disk.bytes[SECTOR_SIZE..2 * SECTOR_SIZE], &data);
    assert!(guest.block.interrupt_pending());
    guest.block.write(0x064, 1);
    assert!(!guest.block.interrupt_pending());

    guest.request(0, 1, Some((SECTOR_SIZE, true)));
    guest.ram[DATA..DATA + SECTOR_SIZE].fill(0);
    let dispatch = guest.block.dispatch(&mut guest.ram).unwrap().unwrap();
    let id = dispatch.id;
    assert!(dispatch.write_data.is_none());
    let completion = disk.service(dispatch);
    assert!(
        guest
            .block
            .complete(&mut guest.ram, id, completion)
            .unwrap()
    );
    assert_eq!(guest.used(1), (2, 0, SECTOR_SIZE as u32 + 1));
    assert_eq!(&guest.ram[DATA..DATA + SECTOR_SIZE], &data);
    assert_eq!(guest.ram[STATUS], 0);

    guest.request(4, 0, None);
    let dispatch = guest.block.dispatch(&mut guest.ram).unwrap().unwrap();
    let id = dispatch.id;
    assert!(dispatch.write_data.is_none());
    let completion = disk.service(dispatch);
    assert!(
        guest
            .block
            .complete(&mut guest.ram, id, completion)
            .unwrap()
    );
    assert_eq!(guest.used(2), (3, 0, 1));
    assert_eq!(guest.ram[STATUS], 0);
    assert_eq!(disk.flushes, 1);
}
