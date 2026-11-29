use std::{
    ffi::OsStr,
    fs::{self, DirBuilder, File},
    io::{self, ErrorKind},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use super::rename::rename_without_replacing;

pub(super) struct Stage {
    pub(super) path: PathBuf,
    published: bool,
}

impl Stage {
    pub(super) fn create(parent: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let seq = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!(".sill-attachment-{}-{seq}", std::process::id());
            let path = parent.join(&name);
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => {
                    return Ok(Self {
                        path,
                        published: false,
                    });
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }
}

impl Stage {
    pub(super) fn publish(&mut self, parent: &File, name: &OsStr) -> io::Result<()> {
        rename_without_replacing(parent, self.path.file_name().unwrap(), name)?;
        self.published = true;
        Ok(())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if !self.published {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
