use super::{super::block_request::SECTOR_SIZE, Error, Header, PAYLOAD_SIZE, Request};

pub(super) const READ: u32 = 0;
const WRITE: u32 = 1;
const FLUSH: u32 = 4;

pub(super) fn header(
    request: Request,
    write_data: Option<&[u8]>,
    ticket: u64,
) -> Result<Header, Error> {
    let (op, offset, len) = match request {
        Request::Read { offset, len } if write_data.is_none() => (READ, offset, len),
        Request::Write { offset, len } if write_data.is_some_and(|data| data.len() == len) => {
            (WRITE, offset, len)
        }
        Request::Flush if write_data.is_none() => (FLUSH, 0, 0),
        _ => return Err(Error::InvalidRequest),
    };
    if len > PAYLOAD_SIZE
        || !len.is_multiple_of(SECTOR_SIZE)
        || !offset.is_multiple_of(SECTOR_SIZE as u64)
        || offset.checked_add(len as u64).is_none()
    {
        return Err(Error::InvalidRequest);
    }
    Ok(Header {
        op,
        ticket,
        offset,
        len: len as u32,
    })
}
