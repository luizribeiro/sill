use std::io::Cursor;

use crate::IMAGE_SIZE;

use super::{protocol::{self, Status}, receive};

const TOKEN: [u8; 32] = [0x71; 32];

fn header(token: [u8; 32], mode: u8, size: u32) -> Vec<u8> {
    let mut header = b"SILLUP01".to_vec();
    header.extend(token);
    header.push(mode);
    header.extend(size.to_be_bytes());
    header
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
