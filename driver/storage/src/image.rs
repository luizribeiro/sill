use std::{
    ffi::{CString, OsStr, c_char, c_int},
    fs::File,
    io::{self, ErrorKind},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    },
};

use crate::Volume;

const O_PATH: c_int = 0o10000000;
const O_CLOEXEC: c_int = 0o2000000;
const O_NONBLOCK: c_int = 0o4000;
const O_NOFOLLOW: c_int = 0o400000;

unsafe extern "C" {
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
}

pub fn open_volume(path: &OsStr, read_only: bool) -> io::Result<Volume> {
    let (backing, length) = open_regular(path, read_only)?;
    if read_only {
        Volume::new_read_only(backing, 0, length)
    } else {
        Volume::new(backing, 0, length)
    }
}

pub fn pin(path: &OsStr) -> io::Result<File> {
    pin_flags(path, 0)
}

pub(crate) fn pin_no_follow(path: &OsStr) -> io::Result<File> {
    pin_flags(path, O_NOFOLLOW)
}

fn pin_flags(path: &OsStr, flags: c_int) -> io::Result<File> {
    let path = CString::new(path.as_bytes())?;
    loop {
        // OpenOptions masks O_PATH on musl. SAFETY: The path is NUL-terminated
        // and these flags require no variadic mode argument.
        let fd = unsafe { open(path.as_ptr(), O_PATH | O_CLOEXEC | flags) };
        if fd >= 0 {
            // SAFETY: open returned a new descriptor and transfers its ownership.
            return Ok(unsafe { File::from_raw_fd(fd) });
        }
        let error = io::Error::last_os_error();
        if error.kind() != ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

pub fn open_regular(path: &OsStr, read_only: bool) -> io::Result<(File, u64)> {
    reopen_regular(&pin(path)?, read_only)
}

pub(crate) fn reopen_regular(image: &File, read_only: bool) -> io::Result<(File, u64)> {
    let metadata = image.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "image must be a regular file",
        ));
    }
    // Reopen the inspected inode through its still-open descriptor.
    let backing = File::options()
        .read(true)
        .write(!read_only)
        .custom_flags(O_NONBLOCK)
        .open(format!("/proc/self/fd/{}", image.as_raw_fd()))?;
    Ok((backing, metadata.len()))
}
