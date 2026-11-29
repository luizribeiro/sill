use std::{
    fs::{self, OpenOptions},
    io::{Cursor, Read},
    num::NonZeroU64,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
};

use crate::IMAGE_SIZE;

use super::{
    auth,
    protocol::{self, Request, Status},
    select, upload,
};

const TOKEN: [u8; 32] = [0x71; 32];

fn header(token: [u8; 32], mode: u8, size: u32) -> Vec<u8> {
    let mut header = b"SILLUP01".to_vec();
    header.extend(token);
    header.push(mode);
    header.extend(size.to_be_bytes());
    header
}

fn process(
    input: &mut impl Read,
    directory: &std::fs::File,
    token: &[u8; 32],
    entropy: &mut impl Read,
) -> (Status, u64) {
    process_at_capacity(input, directory, token, IMAGE_SIZE, entropy)
}

fn process_at_capacity(
    input: &mut impl Read,
    directory: &std::fs::File,
    token: &[u8; 32],
    capacity: u64,
    entropy: &mut impl Read,
) -> (Status, u64) {
    match protocol::request(input, token, capacity) {
        Ok(Request::Upload { read_only, bytes }) => {
            upload(input, directory, read_only, bytes, entropy)
        }
        Ok(Request::Select(_)) => (Status::Unavailable, 0),
        Err(status) => (status, 0),
    }
}

#[test]
fn selection_requires_token_nonzero_id_and_end_of_input() {
    let selection = |token: [u8; 32], id: u64| {
        let mut record = b"SILLSEL1".to_vec();
        record.extend(token);
        record.extend(id.to_be_bytes());
        record
    };
    let id = u64::MAX - 8;
    let record = selection(TOKEN, id);
    assert!(matches!(
        protocol::request(&mut &record[..], &TOKEN, IMAGE_SIZE),
        Ok(Request::Select(found)) if found.get() == id
    ));
    let mut trailing = record.clone();
    trailing.push(0);
    for (record, expected) in [
        (selection([0x72; 32], id), Status::Unauthorized),
        (selection(TOKEN, 0), Status::Invalid),
        (record[..record.len() - 1].to_vec(), Status::Invalid),
        (trailing, Status::Invalid),
    ] {
        assert_eq!(
            protocol::request(&mut &record[..], &TOKEN, IMAGE_SIZE).err(),
            Some(expected)
        );
    }
}

fn header_v2(token: [u8; 32], mode: u8, bytes: u64) -> Vec<u8> {
    let mut header = b"SILLUP02".to_vec();
    header.extend(token);
    header.push(mode);
    header.extend(bytes.to_be_bytes());
    header
}

#[test]
fn sized_upload_header_preserves_bytes_and_requires_matching_capacity() {
    let large = (1 << 32) + 2 * IMAGE_SIZE;
    let valid = header_v2(TOKEN, 1, large);
    assert!(matches!(
        protocol::request(&mut &valid[..], &TOKEN, large),
        Ok(Request::Upload { read_only: true, bytes }) if bytes == large
    ));
    for (record, expected) in [
        (header(TOKEN, 1, IMAGE_SIZE as u32), Status::Invalid),
        (header_v2(TOKEN, 1, 2 * IMAGE_SIZE), Status::Invalid),
        (header_v2(TOKEN, 2, large), Status::Invalid),
        (header_v2([0x72; 32], 1, large), Status::Unauthorized),
        (valid[..valid.len() - 1].to_vec(), Status::Invalid),
    ] {
        assert_eq!(
            protocol::request(&mut &record[..], &TOKEN, large).err(),
            Some(expected)
        );
    }
}

struct Directory(PathBuf);

impl Directory {
    fn new(kind: &str) -> (Self, std::fs::File) {
        let path = std::env::temp_dir().join(format!("sill-upload-{kind}-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        let directory = std::fs::File::open(&path).unwrap();
        (Self(path), directory)
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn sized_upload_publishes_the_capacity_used_for_selection() {
    let capacity = 2 * IMAGE_SIZE;
    let (scratch, directory) = Directory::new("sized");
    let mut record = header_v2(TOKEN, 1, capacity);
    record.resize(record.len() + capacity as usize, 0x31);
    let id = NonZeroU64::new(13).unwrap();
    assert_eq!(
        process_at_capacity(
            &mut &record[..],
            &directory,
            &TOKEN,
            capacity,
            &mut Cursor::new(id.get().to_be_bytes())
        ),
        (Status::Success, id.get())
    );
    assert_eq!(
        select::load(&directory, id, true, IMAGE_SIZE).err(),
        Some(Status::Unavailable)
    );
    let mut volume = select::load(&directory, id, true, capacity).unwrap();
    let mut tail = [0; 512];
    volume.read(capacity - 512, &mut tail).unwrap();
    assert_eq!(tail, [0x31; 512]);
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
}

#[test]
fn publishes_only_the_declared_attachment_length() {
    let (scratch, directory) = Directory::new("capacity");
    let id = NonZeroU64::new(12).unwrap();
    let body = [0x31; 512];
    let mut entropy = Cursor::new(id.get().to_be_bytes());
    assert_eq!(
        upload(&mut &body[..511], &directory, true, 512, &mut entropy),
        (Status::Invalid, 0)
    );
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 0);
    assert_eq!(
        upload(&mut &body[..], &directory, true, 512, &mut entropy),
        (Status::Success, id.get())
    );
    let mut volume = select::load(&directory, id, true, 512).unwrap();
    let mut tail = [0; 512];
    volume.read(0, &mut tail).unwrap();
    assert_eq!(tail, body);
}

#[test]
fn denies_wrong_token_size_mode_and_incomplete_or_overlong_image() {
    let (scratch, directory) = Directory::new("denied");
    let cases = [
        (
            header([0x72; 32], 0, IMAGE_SIZE as u32),
            Status::Unauthorized,
        ),
        (header(TOKEN, 0, IMAGE_SIZE as u32 - 1), Status::Invalid),
        (header(TOKEN, 2, IMAGE_SIZE as u32), Status::Invalid),
        (header(TOKEN, 0, IMAGE_SIZE as u32), Status::Invalid),
        (b"SILLUP01".to_vec(), Status::Invalid),
    ];
    for (record, expected) in cases {
        assert_eq!(
            process(
                &mut Cursor::new(record),
                &directory,
                &TOKEN,
                &mut Cursor::new([])
            ),
            (expected, 0)
        );
    }
    let mut record = header(TOKEN, 0, IMAGE_SIZE as u32);
    record.resize(record.len() + IMAGE_SIZE as usize + 1, 0);
    assert_eq!(
        process(
            &mut Cursor::new(record),
            &directory,
            &TOKEN,
            &mut Cursor::new([])
        ),
        (Status::Invalid, 0)
    );
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 0);
}

#[test]
fn publishes_exact_read_only_bytes_after_retrying_a_collision() {
    let (scratch, directory) = Directory::new("published");
    fs::create_dir(scratch.0.join("attachment-7")).unwrap();
    let mut record = header(TOKEN, 1, IMAGE_SIZE as u32);
    record.resize(record.len() + IMAGE_SIZE as usize, 0x9c);
    let entropy: Vec<_> = [0u64, 7, 8]
        .into_iter()
        .flat_map(u64::to_be_bytes)
        .collect();
    assert_eq!(
        process(
            &mut Cursor::new(record),
            &directory,
            &TOKEN,
            &mut Cursor::new(entropy)
        ),
        (Status::Success, 8)
    );
    let id = NonZeroU64::new(8).unwrap();
    assert_eq!(
        select::load(&directory, id, false, IMAGE_SIZE).err(),
        Some(Status::Invalid)
    );
    assert_eq!(
        select::load(&directory, NonZeroU64::new(9).unwrap(), true, IMAGE_SIZE).err(),
        Some(Status::Unavailable)
    );
    assert_eq!(
        select::load(&directory, id, true, 2 * IMAGE_SIZE).err(),
        Some(Status::Unavailable)
    );
    let mut volume = select::load(&directory, id, true, IMAGE_SIZE).unwrap();
    let mut bytes = vec![0; IMAGE_SIZE as usize];
    volume.read(0, &mut bytes).unwrap();
    assert_eq!(bytes, vec![0x9c; IMAGE_SIZE as usize]);
    assert_eq!(
        volume.write(0, &[0]).unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 2);
}

#[test]
fn streams_into_private_storage_before_publishing() {
    struct ObservedInput<'a> {
        bytes: Cursor<Vec<u8>>,
        directory: &'a Path,
        observed: bool,
    }

    impl Read for ObservedInput<'_> {
        fn read(&mut self, data: &mut [u8]) -> std::io::Result<usize> {
            if self.bytes.position() == self.bytes.get_ref().len() as u64 {
                let paths: Vec<_> = fs::read_dir(self.directory)
                    .unwrap()
                    .map(|entry| entry.unwrap().path())
                    .collect();
                assert_eq!(paths.len(), 1);
                let stage = &paths[0];
                assert!(
                    stage
                        .file_name()
                        .unwrap()
                        .as_encoded_bytes()
                        .starts_with(b".sill-attachment-")
                );
                assert_eq!(
                    fs::metadata(stage.join("disk.raw")).unwrap().len(),
                    IMAGE_SIZE
                );
                assert!(!stage.join("attachment.meta").exists());
                self.observed = true;
            }
            self.bytes.read(data)
        }
    }

    let (scratch, directory) = Directory::new("streamed");
    let mut record = header(TOKEN, 0, IMAGE_SIZE as u32);
    record.resize(record.len() + IMAGE_SIZE as usize, 0x42);
    let mut input = ObservedInput {
        bytes: Cursor::new(record),
        directory: &scratch.0,
        observed: false,
    };
    let id = 42u64;
    assert_eq!(
        process(
            &mut input,
            &directory,
            &TOKEN,
            &mut Cursor::new(id.to_be_bytes())
        ),
        (Status::Success, id)
    );
    assert!(input.observed);
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
    assert!(scratch.0.join("attachment-42/disk.raw").is_file());
}

#[test]
fn token_requires_private_permissions_without_following_symlinks() {
    let (scratch, _) = Directory::new("token");
    let token = scratch.0.join("token");
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&token)
        .unwrap();
    fs::write(&token, TOKEN).unwrap();
    fs::set_permissions(&token, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(auth::load(token.as_os_str()).is_err());
    fs::set_permissions(&token, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(auth::load(token.as_os_str()).unwrap(), TOKEN);
    let alias = scratch.0.join("alias");
    std::os::unix::fs::symlink(&token, &alias).unwrap();
    assert!(auth::load(alias.as_os_str()).is_err());
}
