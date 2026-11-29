use std::{
    fs::{File, read_to_string},
    io::{self, ErrorKind},
    os::{fd::AsRawFd, unix::fs::FileExt},
};

mod attachment;
mod device;
pub mod image;
mod import;
mod mailbox;
pub mod upload;

pub use attachment::{
    AttachmentManifest, AttachmentPublication, MANIFEST_NAME, import_attachment, open_attachment,
    open_declared_attachment, validate_block_length,
};
pub use device::{serve_mailbox, serve_peer_mailbox};
pub use import::import_raw;
pub use mailbox::{MAILBOX_SIZE, Mailbox, MailboxSession};

pub const IMAGE_SIZE: u64 = 1024 * 1024;

pub struct Volume {
    file: File,
    base: u64,
    capacity: u64,
    writable: bool,
}

impl Volume {
    /// Owns an extent of a regular file opened for reading and writing. The caller
    /// must reserve the extent and keep the file size and descriptor flags stable.
    pub fn new(file: File, base: u64, capacity: u64) -> io::Result<Self> {
        Self::from_file(file, base, capacity, true)
    }

    /// Owns an extent of a regular file opened for reading only.
    /// The caller must keep the backing file size stable.
    pub fn new_read_only(file: File, base: u64, capacity: u64) -> io::Result<Self> {
        Self::from_file(file, base, capacity, false)
    }

    fn from_file(file: File, base: u64, capacity: u64, writable: bool) -> io::Result<Self> {
        let end = base
            .checked_add(capacity)
            .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "volume extent overflows"))?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "volume backing must be a regular file",
            ));
        }
        if end > metadata.len() {
            return Err(io::Error::new(
                ErrorKind::UnexpectedEof,
                "volume extent exceeds backing file",
            ));
        }
        check_file_flags(&file, writable)?;
        Ok(Self {
            file,
            base,
            capacity,
            writable,
        })
    }

    pub fn capacity(&self) -> u64 {
        self.capacity
    }

    pub fn read(&mut self, offset: u64, data: &mut [u8]) -> io::Result<()> {
        let position = self.file_offset(offset, data.len())?;
        self.file.read_exact_at(data, position)
    }

    pub fn write(&mut self, offset: u64, data: &[u8]) -> io::Result<()> {
        if !self.writable {
            return Err(io::Error::new(
                ErrorKind::PermissionDenied,
                "volume is read-only",
            ));
        }
        let position = self.file_offset(offset, data.len())?;
        self.file.write_all_at(data, position)
    }

    /// Read-only volumes have no dirty data to flush.
    pub fn flush(&mut self) -> io::Result<()> {
        if !self.writable {
            return Ok(());
        }
        loop {
            match self.file.sync_all() {
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                result => return result,
            }
        }
    }

    fn file_offset(&self, offset: u64, length: usize) -> io::Result<u64> {
        let length = u64::try_from(length)
            .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "request length overflows"))?;
        if offset
            .checked_add(length)
            .is_none_or(|end| end > self.capacity)
        {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "request exceeds volume extent",
            ));
        }
        Ok(self.base + offset)
    }
}

fn check_file_flags(file: &File, writable: bool) -> io::Result<()> {
    const ACCESS_MODE: u32 = 0o3;
    const READ_ONLY: u32 = 0o0;
    const READ_WRITE: u32 = 0o2;
    const APPEND: u32 = 0o2000;
    const PATH_ONLY: u32 = 0o10000000;

    // Linux applies O_APPEND even to pwrite, which would bypass the extent bounds.
    let info = read_to_string(format!("/proc/self/fdinfo/{}", file.as_raw_fd()))?;
    let flags = info
        .lines()
        .find_map(|line| line.strip_prefix("flags:"))
        .and_then(|value| u32::from_str_radix(value.trim(), 8).ok())
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "missing descriptor flags"))?;
    let (mask, expected, message) = if writable {
        (
            ACCESS_MODE | APPEND | PATH_ONLY,
            READ_WRITE,
            "volume backing requires read/write access without append",
        )
    } else {
        (
            ACCESS_MODE | PATH_ONLY,
            READ_ONLY,
            "volume backing requires read-only access",
        )
    };
    if flags & mask != expected {
        return Err(io::Error::new(ErrorKind::InvalidInput, message));
    }
    Ok(())
}
