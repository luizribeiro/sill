use sill_storage::{Mailbox, Volume};
use std::{
    fs::{File, OpenOptions, remove_file},
    io::{self, ErrorKind},
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

#[path = "../src/image.rs"]
mod image;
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
fn opens_the_regular_image_as_a_volume_and_rejects_a_directory() {
    let (scratch, file) = ScratchFile::create(512);
    let mut volume = image::open_volume(scratch.0.as_os_str()).unwrap();
    let payload = [0x29; 512];
    volume.write(0, &payload).unwrap();
    drop(volume);
    let mut reopened = Volume::new(file, 0, 512).unwrap();
    let mut readback = [0; 512];
    reopened.read(0, &mut readback).unwrap();
    assert_eq!(readback, payload);
    assert_error(
        image::open_volume(scratch.0.parent().unwrap().as_os_str()),
        ErrorKind::InvalidInput,
    );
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

#[test]
fn validates_mapping_and_publishes_one_response_without_touching_the_header() {
    let words = [const { std::sync::atomic::AtomicU32::new(0) }; 1025];
    let base = std::ptr::NonNull::from(&words).cast::<u8>();
    // SAFETY: The memory stays live and the test peer observes state ownership.
    let mut mailbox = unsafe {
        assert!(Mailbox::from_mapping(base, 4095).is_none());
        assert!(Mailbox::from_mapping(base.add(1), 4096).is_none());
        Mailbox::from_mapping(base, size_of_val(&words)).unwrap()
    };
    let (_scratch, file) = ScratchFile::create(8);
    let mut volume = Volume::new(file, 0, 8).unwrap();
    volume.write(4, &[0xa5; 4]).unwrap();
    assert!(!mailbox.poll(&mut volume));
    let header = [0u32, 42, 0, 4, 0, 4].map(u32::to_le);
    for (slot, value) in words[1..7].iter().zip(header) {
        slot.store(value, Ordering::Relaxed);
    }
    words[7].store(1u32.to_le(), Ordering::Relaxed);
    words[0].store(1u32.to_le(), Ordering::Release);
    assert!(mailbox.poll(&mut volume));
    assert_eq!(words[0].load(Ordering::Acquire), 2u32.to_le());
    let reply = std::array::from_fn(|index| words[1 + index].load(Ordering::Relaxed));
    assert_eq!(reply, header);
    assert_eq!(words[7].load(Ordering::Relaxed), 0);
    assert_eq!(words[1024].load(Ordering::Relaxed), 0xa5a5a5a5);
    assert!(!mailbox.poll(&mut volume));
}
