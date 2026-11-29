use std::{
    ffi::{c_char, c_int, c_uint},
    fs::File,
    io::{self, Read, Write},
    net::TcpStream,
    os::fd::FromRawFd,
    time::Instant,
};

use super::protocol::{Status, input_error};
use crate::IMAGE_SIZE;

const MFD_CLOEXEC: c_uint = 1;

unsafe extern "C" {
    fn memfd_create(name: *const c_char, flags: c_uint) -> c_int;
}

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

pub(super) fn image(input: &mut impl Read) -> Result<File, Status> {
    // SAFETY: The name is NUL-terminated and the flag needs no other argument.
    let fd = unsafe { memfd_create(c"sill-upload".as_ptr(), MFD_CLOEXEC) };
    if fd < 0 {
        return Err(Status::Unavailable);
    }
    // SAFETY: memfd_create returned an owned regular file descriptor.
    let mut file = unsafe { File::from_raw_fd(fd) };
    let mut block = [0; 16 * 1024];
    let mut remaining = IMAGE_SIZE as usize;
    while remaining != 0 {
        let bytes = remaining.min(block.len());
        input.read_exact(&mut block[..bytes]).map_err(input_error)?;
        file.write_all(&block[..bytes])
            .map_err(|_| Status::Unavailable)?;
        remaining -= bytes;
    }
    match input.read_exact(&mut [0]) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(file),
        Ok(()) => Err(Status::Invalid),
        Err(error) => Err(input_error(error)),
    }
}
