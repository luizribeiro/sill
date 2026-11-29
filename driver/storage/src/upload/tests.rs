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
    match protocol::request(input, token) {
        Ok(Request::Upload { read_only }) => upload(input, directory, read_only, entropy),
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
        protocol::request(&mut &record[..], &TOKEN),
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
            protocol::request(&mut &record[..], &TOKEN).err(),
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
        select::load(&directory, id, false).err(),
        Some(Status::Invalid)
    );
    assert_eq!(
        select::load(&directory, NonZeroU64::new(9).unwrap(), true).err(),
        Some(Status::Unavailable)
    );
    let mut volume = select::load(&directory, id, true).unwrap();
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
    struct ObserveEof<'a>(&'a Path, &'a mut bool);

    impl Read for ObserveEof<'_> {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            let entry = fs::read_dir(self.0).unwrap().next().unwrap().unwrap();
            let size = fs::metadata(entry.path().join("disk.raw")).unwrap().len();
            assert_eq!(size, IMAGE_SIZE);
            *self.1 = true;
            Ok(0)
        }
    }

    let (scratch, directory) = Directory::new("streamed");
    let mut record = header(TOKEN, 0, IMAGE_SIZE as u32);
    record.resize(record.len() + IMAGE_SIZE as usize, 0x42);
    let mut observed = false;
    let mut input = Cursor::new(record).chain(ObserveEof(&scratch.0, &mut observed));
    assert_eq!(
        process(
            &mut input,
            &directory,
            &TOKEN,
            &mut Cursor::new(42u64.to_be_bytes())
        ),
        (Status::Success, 42)
    );
    assert!(observed);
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
