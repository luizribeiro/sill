use sill_storage::Volume;
use std::{
    fs::{File, OpenOptions, remove_file},
    io::{self, ErrorKind},
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct ScratchFile(PathBuf);

impl ScratchFile {
    fn create(length: u64) -> (Self, File) {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
        loop {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("sill-volume-{}-{id}", std::process::id()));
            match File::create_new(&path) {
                Ok(file) => {
                    let scratch = Self(path);
                    file.set_len(length).unwrap();
                    return (scratch, file);
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => panic!("create scratch file: {error}"),
            }
        }
    }
}

impl Drop for ScratchFile {
    fn drop(&mut self) {
        let _ = remove_file(&self.0);
    }
}

fn assert_error<T>(result: io::Result<T>, expected: ErrorKind) {
    assert_eq!(result.err().unwrap().kind(), expected);
}

#[test]
fn reads_only_within_the_extent() {
    let (_scratch, file) = ScratchFile::create(1024);
    let mut volume = Volume::new(file, 512, 512).unwrap();
    assert_eq!(volume.capacity(), 512);
    volume.write(511, &[42]).unwrap();
    let mut actual = [0];
    volume.read(511, &mut actual).unwrap();
    assert_eq!(actual, [42]);
    assert_error(volume.write(512, &[0]), ErrorKind::InvalidInput);
    assert_eq!(
        volume.read(512, &mut [0]).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
}

#[test]
fn rejects_descriptors_that_cannot_write_at_an_offset() {
    let (scratch, _file) = ScratchFile::create(512);
    let append = OpenOptions::new()
        .read(true)
        .append(true)
        .open(&scratch.0)
        .unwrap();
    assert_error(Volume::new(append, 0, 512), ErrorKind::InvalidInput);
}
