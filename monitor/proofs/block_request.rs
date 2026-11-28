#[path = "../src/virtio/block_request.rs"]
mod block_request;

use block_request::{Error, Request};

#[kani::proof]
fn block_requests_match_mathematical_disk_bounds() {
    let command: u32 = kani::any();
    let sector: u64 = kani::any();
    let data_len: usize = kani::any();
    let capacity_sectors: u64 = kani::any();
    let bounce_limit: usize = kani::any();
    let mut header: [u8; 16] = kani::any();
    header[..4].copy_from_slice(&command.to_le_bytes());
    header[8..].copy_from_slice(&sector.to_le_bytes());

    let offset = u128::from(sector) * 512;
    let end = offset + data_len as u128;
    let capacity = u128::from(capacity_sectors) * 512;
    let expected = match command {
        0 | 1 if data_len % 512 != 0 => Err(Error::UnalignedLength),
        0 | 1 if data_len > bounce_limit => Err(Error::BounceLimit),
        0 | 1 if end > capacity => Err(Error::Capacity),
        0 | 1 if end > u128::from(u64::MAX) => Err(Error::OffsetOverflow),
        0 => Ok(Request::Read {
            offset: offset as u64,
            len: data_len,
        }),
        1 => Ok(Request::Write {
            offset: offset as u64,
            len: data_len,
        }),
        4 if sector == 0 && data_len == 0 => Ok(Request::Flush),
        4 => Err(Error::InvalidFlush),
        _ => Err(Error::Unsupported(command)),
    };

    assert_eq!(
        Request::parse(&header, data_len, capacity_sectors, bounce_limit),
        expected
    );
}
