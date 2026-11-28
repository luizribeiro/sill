pub const HEADER_SIZE: usize = 16;
pub const SECTOR_SIZE: usize = 512;

const READ: u32 = 0;
const WRITE: u32 = 1;
const FLUSH: u32 = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    HeaderSize,
    Unsupported(u32),
    InvalidFlush,
    OffsetOverflow,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Request {
    Read { offset: u64, len: usize },
    Write { offset: u64, len: usize },
    Flush,
}

impl Request {
    pub fn parse(
        header: &[u8],
        data_len: usize,
        _capacity_sectors: u64,
        _bounce_limit: usize,
    ) -> Result<Self, Error> {
        let header: &[u8; HEADER_SIZE] = header.try_into().map_err(|_| Error::HeaderSize)?;
        let command = u32::from_le_bytes(header[..4].try_into().unwrap());
        let sector = u64::from_le_bytes(header[8..].try_into().unwrap());
        match command {
            READ | WRITE => {
                let offset = sector
                    .checked_mul(SECTOR_SIZE as u64)
                    .ok_or(Error::OffsetOverflow)?;
                if command == READ {
                    Ok(Self::Read {
                        offset,
                        len: data_len,
                    })
                } else {
                    Ok(Self::Write {
                        offset,
                        len: data_len,
                    })
                }
            }
            FLUSH if sector == 0 && data_len == 0 => Ok(Self::Flush),
            FLUSH => Err(Error::InvalidFlush),
            command => Err(Error::Unsupported(command)),
        }
    }
}
