use std::io::{self, Read};

use crate::IMAGE_SIZE;

pub(super) const TOKEN_SIZE: usize = 32;
const MAGIC: &[u8; 8] = b"SILLUP01";
const TOKEN_END: usize = MAGIC.len() + TOKEN_SIZE;
const MODE_END: usize = TOKEN_END + 1;
const HEADER_SIZE: usize = MODE_END + 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub(super) enum Status {
    Success = 0,
    Invalid = 1,
    Unauthorized = 2,
    Unavailable = 3,
    VisibleButSyncFailed = 4,
}

pub(super) fn header(input: &mut impl Read, token: &[u8; TOKEN_SIZE]) -> Result<bool, Status> {
    let mut header = [0; HEADER_SIZE];
    input.read_exact(&mut header).map_err(input_error)?;
    if &header[..MAGIC.len()] != MAGIC {
        return Err(Status::Invalid);
    }
    let received = &header[MAGIC.len()..TOKEN_END];
    let unequal = token
        .iter()
        .zip(received)
        .fold(0, |diff, (left, right)| diff | (left ^ right));
    if std::hint::black_box(unequal) != 0 {
        return Err(Status::Unauthorized);
    }
    let length = u32::from_be_bytes(header[MODE_END..].try_into().unwrap());
    match (header[TOKEN_END], u64::from(length) == IMAGE_SIZE) {
        (0, true) => Ok(false),
        (1, true) => Ok(true),
        _ => Err(Status::Invalid),
    }
}

pub(super) fn end(input: &mut impl Read) -> Result<(), Status> {
    match input.read_exact(&mut [0]) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(()),
        Ok(()) => Err(Status::Invalid),
        Err(error) => Err(input_error(error)),
    }
}

pub(super) fn input_error(error: io::Error) -> Status {
    match error.kind() {
        io::ErrorKind::UnexpectedEof | io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => {
            Status::Invalid
        }
        _ => Status::Unavailable,
    }
}

pub(super) fn reply(status: Status, id: u64) -> [u8; 9] {
    let mut record = [0; 9];
    record[0] = status as u8;
    record[1..].copy_from_slice(&id.to_be_bytes());
    record
}
