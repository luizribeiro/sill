#[path = "../src/virtio/block_request.rs"]
mod block_request;

use block_request::{Error, HEADER_SIZE, Request, SECTOR_SIZE};

fn header(command: u32, sector: u64) -> [u8; HEADER_SIZE] {
    let mut header = [0; HEADER_SIZE];
    header[..4].copy_from_slice(&command.to_le_bytes());
    header[8..].copy_from_slice(&sector.to_le_bytes());
    header
}

#[test]
fn recognizes_little_endian_commands() {
    let sector = 0x0102_0304;
    let offset = sector * SECTOR_SIZE as u64;
    let len = 4096;
    for (command, expected) in [
        (0, Request::Read { offset, len }),
        (1, Request::Write { offset, len }),
    ] {
        let mut input = header(command, sector);
        input[4..8].copy_from_slice(&0x1234_u32.to_le_bytes());
        assert_eq!(Request::parse(&input, len, sector + 8, len), Ok(expected));
    }
    assert_eq!(Request::parse(&header(4, 0), 0, 0, 0), Ok(Request::Flush));
}

#[test]
fn rejects_truncated_and_unsupported_headers() {
    for input in [&[][..], &[0; HEADER_SIZE - 1], &[0; HEADER_SIZE + 1]] {
        assert_eq!(Request::parse(input, 0, 0, 0), Err(Error::HeaderSize));
    }
    assert_eq!(
        Request::parse(&header(11, 0), 0, 0, 0),
        Err(Error::Unsupported(11))
    );
    for (sector, len) in [(1, 0), (0, SECTOR_SIZE)] {
        assert_eq!(
            Request::parse(&header(4, sector), len, 0, 0),
            Err(Error::InvalidFlush)
        );
    }
}

#[test]
fn permits_an_empty_transfer_at_the_end_of_the_device() {
    assert_eq!(
        Request::parse(&header(0, 64), 0, 64, 0),
        Ok(Request::Read {
            offset: 32768,
            len: 0
        })
    );
    assert_eq!(
        Request::parse(&header(0, 65), 0, 64, 0),
        Err(Error::Capacity)
    );
}

#[test]
fn rejects_data_that_exceeds_the_bounce_buffer_or_device() {
    for (sector, length, bounce, expected) in [
        (4, 511, 4096, Error::UnalignedLength),
        (4, 1024, 512, Error::BounceLimit),
        (63, 1024, 4096, Error::Capacity),
        (64, 512, 4096, Error::Capacity),
        (u64::MAX, 512, 4096, Error::Capacity),
    ] {
        assert_eq!(
            Request::parse(&header(1, sector), length, 64, bounce),
            Err(expected)
        );
    }
}

#[test]
fn rejects_a_byte_offset_or_end_that_cannot_fit_in_u64() {
    let sector = u64::MAX / SECTOR_SIZE as u64;
    for start in [sector, sector + 1] {
        assert_eq!(
            Request::parse(&header(0, start), SECTOR_SIZE, u64::MAX, 4096),
            Err(Error::OffsetOverflow)
        );
    }
    assert_eq!(
        Request::parse(&header(0, u64::MAX), SECTOR_SIZE, u64::MAX, 4096),
        Err(Error::Capacity)
    );
}
