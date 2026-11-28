use super::Error;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Span {
    pub(super) start: usize,
    pub(super) end: usize,
}

impl Span {
    pub(super) fn checked(address: u64, size: usize, ram_size: usize) -> Result<Self, Error> {
        let start = usize::try_from(address).map_err(|_| Error::Memory)?;
        let end = start.checked_add(size).ok_or(Error::Memory)?;
        if end > ram_size {
            return Err(Error::Memory);
        }
        Ok(Self { start, end })
    }

    pub(super) fn len(self) -> usize {
        self.end - self.start
    }

    pub(super) fn overlaps(self, other: Self) -> bool {
        self.len() != 0 && other.len() != 0 && self.start < other.end && other.start < self.end
    }
}

pub(super) fn read<const N: usize>(ram: &[u8], address: usize) -> Result<[u8; N], Error> {
    let span = Span::checked(address as u64, N, ram.len())?;
    Ok(ram[span.start..span.end].try_into().unwrap())
}

pub(super) fn read_u16(ram: &[u8], address: usize) -> Result<u16, Error> {
    Ok(u16::from_le_bytes(read(ram, address)?))
}
