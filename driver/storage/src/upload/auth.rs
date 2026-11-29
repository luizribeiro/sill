use std::{
    ffi::OsStr,
    io::{self, Read},
    os::unix::fs::MetadataExt,
};

use crate::{image, import::owned_by_caller};

use super::protocol::TOKEN_SIZE;

pub(super) fn load(path: &OsStr) -> io::Result<[u8; TOKEN_SIZE]> {
    let pinned = image::pin_no_follow(path)?;
    let (mut file, length) = image::reopen_regular(&pinned, true)?;
    let metadata = file.metadata()?;
    if !owned_by_caller(&metadata) || metadata.mode() & 0o077 != 0 || length != TOKEN_SIZE as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "upload token must be a private owner-controlled 32-byte regular file",
        ));
    }
    let mut token = [0; TOKEN_SIZE];
    file.read_exact(&mut token)?;
    if file.read(&mut [0])? != 0 || token.iter().all(|byte| *byte == 0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid upload token",
        ));
    }
    Ok(token)
}
