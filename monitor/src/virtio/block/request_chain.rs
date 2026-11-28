use super::{
    super::{block_request, block_request::HEADER_SIZE},
    Chain, IO_ERROR, Request, UNSUPPORTED,
};

pub(super) fn parse(
    chain: &Chain,
    ram: &[u8],
    capacity: u64,
    bounce_limit: usize,
    flush_negotiated: bool,
) -> Result<Request, u8> {
    let mut header = [0; HEADER_SIZE];
    chain.copy_out(ram, 0, &mut header).map_err(|_| IO_ERROR)?;
    let readable_data = chain.readable_len() - HEADER_SIZE;
    let writable_data = chain.writable_len().checked_sub(1).ok_or(IO_ERROR)?;
    let data_len = readable_data + writable_data;
    let request = Request::parse(&header, data_len, capacity, bounce_limit).map_err(|error| {
        if matches!(error, block_request::Error::Unsupported(_)) {
            UNSUPPORTED
        } else {
            IO_ERROR
        }
    })?;
    match request {
        Request::Read { .. } if readable_data != 0 => Err(IO_ERROR),
        Request::Write { .. } if writable_data != 0 => Err(IO_ERROR),
        Request::Flush if !flush_negotiated => Err(UNSUPPORTED),
        request => Ok(request),
    }
}
