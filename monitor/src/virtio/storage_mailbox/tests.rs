mod exchange;
mod rejected;
mod reset;

use super::*;

const DATA_LEN: usize = 512;

fn published_header(shared: &MailboxMemory) -> Header {
    assert_eq!(u32::from_le(shared.state.load(Ordering::Acquire)), REQUEST);
    shared.header()
}

fn respond(shared: &MailboxMemory, status: u32, data: &[u8]) {
    shared.write_payload(data);
    shared.status.store(status.to_le(), Ordering::Relaxed);
    shared.state.store(RESPONSE.to_le(), Ordering::Release);
}

fn read_sector(offset: u64) -> Request {
    Request::Read {
        offset,
        len: DATA_LEN,
    }
}

#[cfg(mailbox_trace)]
mod trace;
