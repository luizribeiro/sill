mod exchange;
mod rejected;
mod reset;

use super::*;

const DATA_LEN: usize = 512;

fn published_header(shared: &MailboxMemory) -> Header {
    assert_eq!(u32::from_le(shared.state.load(Ordering::Acquire)), REQUEST);
    shared.header()
}

fn read_sector(offset: u64) -> Request {
    Request::Read {
        offset,
        len: DATA_LEN,
    }
}
