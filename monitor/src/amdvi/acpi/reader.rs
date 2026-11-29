use super::AcpiError;

#[cfg(kani)]
#[path = "reader_proof.rs"]
mod proof;

pub(crate) struct Region<'a> {
    pub address: u64,
    pub bytes: &'a [u8],
}

pub(crate) struct FirmwareMemory<'a>(&'a [Region<'a>]);

impl<'a> FirmwareMemory<'a> {
    /// Regions must be sorted and disjoint. Each table fits in one region.
    pub(crate) fn new(regions: &'a [Region<'a>]) -> Result<Self, AcpiError> {
        let mut previous_end = 1;
        for region in regions {
            if region.address < previous_end || region.bytes.is_empty() {
                return Err(AcpiError::InvalidRegion);
            }
            previous_end = region
                .address
                .checked_add(region.bytes.len() as u64)
                .ok_or(AcpiError::InvalidRegion)?;
        }
        Ok(Self(regions))
    }

    pub(crate) fn read(&self, address: u64, length: usize) -> Result<&'a [u8], AcpiError> {
        if address == 0 || length == 0 {
            return Err(AcpiError::MissingSpan);
        }
        address
            .checked_add(length as u64)
            .ok_or(AcpiError::MissingSpan)?;
        let index = self.0.partition_point(|region| region.address <= address);
        let index = index.checked_sub(1).ok_or(AcpiError::MissingSpan)?;
        let region = &self.0[index];
        let offset =
            usize::try_from(address - region.address).map_err(|_| AcpiError::MissingSpan)?;
        let end = offset.checked_add(length).ok_or(AcpiError::MissingSpan)?;
        region.bytes.get(offset..end).ok_or(AcpiError::MissingSpan)
    }
}
