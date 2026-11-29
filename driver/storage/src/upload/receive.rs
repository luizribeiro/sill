use std::{
    io::{self, Read, Write},
    net::TcpStream,
    time::Instant,
};

use super::protocol::{Status, end, input_error};

pub(super) struct DeadlineRead<'a>(pub &'a TcpStream, pub Instant);

impl Read for DeadlineRead<'_> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let timeout = self.1.saturating_duration_since(Instant::now());
        if timeout.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.0.set_read_timeout(Some(timeout))?;
        self.0.read(output)
    }
}

pub(super) fn image(
    input: &mut impl Read,
    output: &mut impl Write,
    bytes: u64,
) -> Result<(), Status> {
    let mut block = [0; 16 * 1024];
    let mut remaining = bytes;
    while remaining != 0 {
        let bytes = remaining.min(block.len() as u64) as usize;
        input.read_exact(&mut block[..bytes]).map_err(input_error)?;
        output
            .write_all(&block[..bytes])
            .map_err(|_| Status::Unavailable)?;
        remaining -= bytes as u64;
    }
    end(input)
}
