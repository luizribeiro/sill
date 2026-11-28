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
    UnalignedLength,
    BounceLimit,
    Capacity,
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
        capacity_sectors: u64,
        bounce_limit: usize,
    ) -> Result<Self, Error> {
        let header: &[u8; HEADER_SIZE] = header.try_into().map_err(|_| Error::HeaderSize)?;
        let command = u32::from_le_bytes(header[..4].try_into().unwrap());
        let sector = u64::from_le_bytes(header[8..].try_into().unwrap());
        match command {
            READ | WRITE => {
                let offset = transfer_offset(sector, data_len, capacity_sectors, bounce_limit)?;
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

fn transfer_offset(
    sector: u64,
    len: usize,
    capacity_sectors: u64,
    bounce_limit: usize,
) -> Result<u64, Error> {
    if !len.is_multiple_of(SECTOR_SIZE) {
        return Err(Error::UnalignedLength);
    }
    if len > bounce_limit {
        return Err(Error::BounceLimit);
    }
    let len = u64::try_from(len).map_err(|_| Error::OffsetOverflow)?;
    sector
        .checked_add(len / SECTOR_SIZE as u64)
        .filter(|&end| end <= capacity_sectors)
        .ok_or(Error::Capacity)?;
    let offset = sector
        .checked_mul(SECTOR_SIZE as u64)
        .ok_or(Error::OffsetOverflow)?;
    offset.checked_add(len).ok_or(Error::OffsetOverflow)?;
    Ok(offset)
}
