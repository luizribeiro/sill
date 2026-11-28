use super::{
    super::{Completion, Request},
    BOUNCE, DATA, Guest, HEADER, HEADER_SIZE, SECTOR_SIZE, SEGMENT_SIZE, STATUS,
};

const SECOND_SEGMENT: usize = DATA + 2 * SEGMENT_SIZE;

#[test]
fn reads_and_writes_two_noncontiguous_segments_at_the_bounce_limit() {
    let blocks = (BOUNCE / SECTOR_SIZE) as u64;
    let mut guest = Guest::new(blocks * 2, true);
    let mut data = [0x1b; BOUNCE];
    data[SEGMENT_SIZE..].fill(0x82);

    for (index, command) in [1, 0].into_iter().enumerate() {
        let read = command == 0;
        guest.header(command, blocks);
        guest.descriptor(0, HEADER, HEADER_SIZE, false, Some(1));
        guest.descriptor(1, DATA, SEGMENT_SIZE, read, Some(2));
        guest.descriptor(2, SECOND_SEGMENT, SEGMENT_SIZE, read, Some(3));
        guest.descriptor(3, STATUS, 1, true, None);
        guest.ram[STATUS] = 0xff;
        guest.publish(0);
        if !read {
            guest.ram[DATA..DATA + SEGMENT_SIZE].copy_from_slice(&data[..SEGMENT_SIZE]);
            guest.ram[SECOND_SEGMENT..SECOND_SEGMENT + SEGMENT_SIZE]
                .copy_from_slice(&data[SEGMENT_SIZE..]);
        } else {
            guest.ram[DATA..SECOND_SEGMENT + SEGMENT_SIZE].fill(0x44);
        }
        let dispatch = guest.block.dispatch(&mut guest.ram).unwrap().unwrap();
        let id = dispatch.id;
        let completion = if read {
            assert_eq!(
                dispatch.request,
                Request::Read {
                    offset: BOUNCE as u64,
                    len: BOUNCE
                }
            );
            assert!(dispatch.write_data.is_none());
            Completion::Read(&data)
        } else {
            assert_eq!(
                dispatch.request,
                Request::Write {
                    offset: BOUNCE as u64,
                    len: BOUNCE
                }
            );
            assert_eq!(dispatch.write_data, Some(data.as_slice()));
            Completion::Ack
        };
        assert!(
            guest
                .block
                .complete(&mut guest.ram, id, completion)
                .unwrap()
        );
        let written = if read { BOUNCE as u32 + 1 } else { 1 };
        assert_eq!(guest.used(index), (index as u16 + 1, 0, written));
        assert_eq!(guest.ram[STATUS], 0);
        if read {
            assert_eq!(guest.ram[DATA..DATA + SEGMENT_SIZE], data[..SEGMENT_SIZE]);
            assert_eq!(
                guest.ram[SECOND_SEGMENT..SECOND_SEGMENT + SEGMENT_SIZE],
                data[SEGMENT_SIZE..]
            );
            assert_eq!(
                guest.ram[DATA + SEGMENT_SIZE..SECOND_SEGMENT],
                [0x44; SEGMENT_SIZE]
            );
        }
    }
}
