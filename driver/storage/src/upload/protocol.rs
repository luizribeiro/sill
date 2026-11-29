use std::{
    io::{self, Read},
    num::NonZeroU64,
};

use crate::IMAGE_SIZE;

pub(super) const TOKEN_SIZE: usize = 32;
const MAGIC_SIZE: usize = 8;
const PREFIX_SIZE: usize = MAGIC_SIZE + TOKEN_SIZE;

pub(super) enum Request {
    Upload { read_only: bool, bytes: u64 },
    Select(NonZeroU64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub(super) enum Status {
    Success = 0,
    Invalid = 1,
    Unauthorized = 2,
    Unavailable = 3,
    VisibleButSyncFailed = 4,
}

pub(super) fn request(
    input: &mut impl Read,
    token: &[u8; TOKEN_SIZE],
    capacity_bytes: u64,
) -> Result<Request, Status> {
    let mut header = [0; PREFIX_SIZE];
    input.read_exact(&mut header).map_err(input_error)?;
    let magic = &header[..MAGIC_SIZE];
    let mut metadata = [0; 9];
    let length = match magic {
        b"SILLUP01" => 5,
        b"SILLUP02" => 9,
        b"SILLSEL1" => 8,
        _ => return Err(Status::Invalid),
    };
    input
        .read_exact(&mut metadata[..length])
        .map_err(input_error)?;
    let unequal = token
        .iter()
        .zip(&header[MAGIC_SIZE..])
        .fold(0, |diff, (left, right)| diff | (left ^ right));
    if std::hint::black_box(unequal) != 0 {
        return Err(Status::Unauthorized);
    }
    if magic == b"SILLSEL1" {
        let id = NonZeroU64::new(u64::from_be_bytes(metadata[..8].try_into().unwrap()))
            .ok_or(Status::Invalid)?;
        end(input)?;
        return Ok(Request::Select(id));
    }
    let bytes = if magic == b"SILLUP01" {
        let bytes = u64::from(u32::from_be_bytes(metadata[1..5].try_into().unwrap()));
        if bytes != IMAGE_SIZE {
            return Err(Status::Invalid);
        }
        bytes
    } else {
        u64::from_be_bytes(metadata[1..].try_into().unwrap())
    };
    match (metadata[0], bytes == capacity_bytes) {
        (mode @ 0..=1, true) => Ok(Request::Upload {
            read_only: mode == 1,
            bytes,
        }),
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
