use std::{
    fs::File,
    io::{self, ErrorKind},
    os::unix::fs::FileExt,
};

pub struct Volume {
    file: File,
    base: u64,
    capacity: u64,
}

impl Volume {
    /// Owns a regular file extent whose size must remain stable.
    pub fn new(file: File, base: u64, capacity: u64) -> io::Result<Self> {
        let end = base
            .checked_add(capacity)
            .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "volume extent overflows"))?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "volume backing must be a regular file",
            ));
        }
        if end > metadata.len() {
            return Err(io::Error::new(
                ErrorKind::UnexpectedEof,
                "volume extent exceeds backing file",
            ));
        }
        Ok(Self {
            file,
            base,
            capacity,
        })
    }

    pub fn capacity(&self) -> u64 {
        self.capacity
    }

    pub fn read(&mut self, offset: u64, data: &mut [u8]) -> io::Result<()> {
        let position = self.file_offset(offset, data.len())?;
        self.file.read_exact_at(data, position)
    }

    fn file_offset(&self, offset: u64, length: usize) -> io::Result<u64> {
        let length = u64::try_from(length)
            .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "request length overflows"))?;
        if offset
            .checked_add(length)
            .is_none_or(|end| end > self.capacity)
        {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "request exceeds volume extent",
            ));
        }
        Ok(self.base + offset)
    }
}
