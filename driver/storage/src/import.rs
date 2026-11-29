use std::{
    ffi::{OsStr, c_uint},
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{FileExt, MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const STAGE_PREFIX: &str = ".sill-import-";

unsafe extern "C" {
    fn geteuid() -> c_uint;
}

/// Copies a stable, pre-opened regular file into the driver's own directory.
/// `size` is the required whole-image size. `limit` bounds bytes per import.
/// The caller controls the directory and keeps the source unchanged during copy.
/// The destination filesystem must support hard links.
/// Publication makes the complete image visible at `name` without replacing an
/// existing entry. The directory entry has no power-loss durability guarantee.
/// An interrupted process or failed unlink can leave a private staging name.
pub fn import_raw(
    directory: &File,
    name: &OsStr,
    source: &File,
    size: u64,
    limit: u64,
) -> io::Result<()> {
    if size == 0 || size > limit || size > i64::MAX as u64 {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "invalid import size",
        ));
    }
    if !valid_name(name) {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "invalid image name",
        ));
    }
    let directory = owned_directory(directory)?;
    let metadata = source.metadata()?;
    if !metadata.is_file() || metadata.len() != size {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "source is not a regular image of the configured size",
        ));
    }

    let (stage, mut file) = Stage::create(&directory)?;
    let mut chunk = [0; 64 * 1024];
    let mut offset = 0;
    while offset < size {
        let count = (size - offset).min(chunk.len() as u64) as usize;
        source.read_exact_at(&mut chunk[..count], offset)?;
        file.write_all(&chunk[..count])?;
        offset += count as u64;
    }
    if source.metadata()?.len() != size {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "source size changed during import",
        ));
    }
    file.sync_all()?;
    fs::hard_link(&stage.0, directory.join(name))
}

pub(crate) fn valid_name(name: &OsStr) -> bool {
    Path::new(name).file_name() == Some(name)
        && !name.as_encoded_bytes().starts_with(STAGE_PREFIX.as_bytes())
        && !name.as_encoded_bytes().contains(&0)
}

pub(crate) fn owned_by_caller(metadata: &fs::Metadata) -> bool {
    // SAFETY: geteuid has no arguments or memory preconditions.
    metadata.uid() == unsafe { geteuid() }
}

pub(crate) fn owned_directory(directory: &File) -> io::Result<PathBuf> {
    let metadata = directory.metadata()?;
    if !metadata.is_dir() || !owned_by_caller(&metadata) || metadata.mode() & 0o022 != 0 {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            "unsafe import directory",
        ));
    }
    Ok(PathBuf::from(format!(
        "/proc/self/fd/{}",
        directory.as_raw_fd()
    )))
}

/// Removes the temporary name on normal exit, including copy/publication errors.
struct Stage(PathBuf);

impl Stage {
    fn create(directory: &Path) -> io::Result<(Self, File)> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        loop {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = directory.join(format!("{STAGE_PREFIX}{}-{id}", std::process::id()));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
            {
                Ok(file) => return Ok((Self(path), file)),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
