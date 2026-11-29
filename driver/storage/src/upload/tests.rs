use std::{
    fs::{self, OpenOptions},
    io::Cursor,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
};

use crate::IMAGE_SIZE;

use super::{auth, protocol::{self, Status}, receive};

const TOKEN: [u8; 32] = [0x71; 32];

fn header(token: [u8; 32], mode: u8, size: u32) -> Vec<u8> {
    let mut header = b"SILLUP01".to_vec();
    header.extend(token);
    header.push(mode);
    header.extend(size.to_be_bytes());
    header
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
fn rejects_bad_upload_metadata() {
    let read = |token, mode, len| protocol::header(&mut Cursor::new(header(token, mode, len)), &TOKEN);
    assert_eq!(read(TOKEN, 1, IMAGE_SIZE as u32), Ok(true));
    assert_eq!(read([0x72; 32], 1, IMAGE_SIZE as u32), Err(Status::Unauthorized));
    assert_eq!(read(TOKEN, 1, 0), Err(Status::Invalid));
    assert_eq!(read(TOKEN, 2, IMAGE_SIZE as u32), Err(Status::Invalid));
    assert_eq!(protocol::reply(Status::Published, 1), [0, 0, 0, 0, 0, 0, 0, 0, 1]);
}

#[test]
fn receives_one_exact_image_through_eof() {
    let mut content = vec![0x71; IMAGE_SIZE as usize];
    let file = receive::image(&mut Cursor::new(&content)).unwrap();
    assert_eq!(file.metadata().unwrap().len(), IMAGE_SIZE);
    content.push(0);
    assert_eq!(receive::image(&mut Cursor::new(&content)).unwrap_err(), Status::Invalid);
    assert_eq!(receive::image(&mut Cursor::new([0])).unwrap_err(), Status::Invalid);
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
