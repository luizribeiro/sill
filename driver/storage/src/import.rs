use std::{
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const STAGE_PREFIX: &str = ".sill-import-";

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

#[cfg(test)]
#[test]
fn drops_the_owned_staging_entry() {
    let (stage, file) = Stage::create(&std::env::temp_dir()).unwrap();
    let path = stage.0.clone();
    assert!(file.metadata().unwrap().is_file());
    assert!(path.exists());
    drop(stage);
    assert!(!path.exists());
}
