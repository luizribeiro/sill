use sill_storage::Volume;
use std::{
    fs::{File, OpenOptions, remove_file},
    io::{self, ErrorKind},
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

#[path = "../src/mailbox/operation.rs"]
mod mailbox_operation;
#[path = "volume/operation.rs"]
mod operation;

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

    fn reopen(&self) -> File {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.0)
            .unwrap()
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
fn persists_an_extent_and_preserves_its_neighbors() {
    let (scratch, file) = ScratchFile::create(1536);
    let mut whole_file = Volume::new(file, 0, 1536).unwrap();
    whole_file.write(0, &[0x13; 1536]).unwrap();
    drop(whole_file);

    let mut volume = Volume::new(scratch.reopen(), 512, 512).unwrap();
    assert_eq!(volume.capacity(), 512);
    let payload = [0xa5; 512];
    volume.write(0, &payload).unwrap();
    volume.flush().unwrap();
    drop(volume);

    let mut whole_file = Volume::new(scratch.reopen(), 0, 1536).unwrap();
    let mut data = [0; 1536];
    whole_file.read(0, &mut data).unwrap();
    assert_eq!(&data[..512], &[0x13; 512]);
    assert_eq!(&data[512..1024], &payload);
    assert_eq!(&data[1024..], &[0x13; 512]);
}

#[test]
fn rejects_crossing_the_extent_or_overflowing_offsets() {
    let (_scratch, file) = ScratchFile::create(1536);
    let mut volume = Volume::new(file, 512, 512).unwrap();
    volume.write(511, &[0x42]).unwrap();
    volume.write(512, &[]).unwrap();
    volume.read(512, &mut []).unwrap();
    assert_error(volume.write(511, &[0xff; 2]), ErrorKind::InvalidInput);
    assert_error(volume.read(512, &mut [0]), ErrorKind::InvalidInput);
    assert_error(volume.read(513, &mut []), ErrorKind::InvalidInput);
    assert_error(volume.write(u64::MAX, &[1]), ErrorKind::InvalidInput);

    let mut last = [0];
    volume.read(511, &mut last).unwrap();
    assert_eq!(last, [0x42]);
}

#[test]
fn reports_short_backing_and_short_reads() {
    let (scratch, file) = ScratchFile::create(512);
    assert_error(Volume::new(file, 512, 1), ErrorKind::UnexpectedEof);
    assert_error(
        Volume::new(scratch.reopen(), u64::MAX, 1),
        ErrorKind::InvalidInput,
    );
    let mut volume = Volume::new(scratch.reopen(), 0, 512).unwrap();
    scratch.reopen().set_len(256).unwrap();
    assert_error(volume.read(0, &mut [0; 512]), ErrorKind::UnexpectedEof);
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
    assert_error(
        Volume::new(File::open(&scratch.0).unwrap(), 0, 512),
        ErrorKind::InvalidInput,
    );
}
