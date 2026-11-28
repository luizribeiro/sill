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
