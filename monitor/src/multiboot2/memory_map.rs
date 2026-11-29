use super::{Error, read_u32};

pub(super) fn to_multiboot1<'a>(bytes: &[u8], out: &'a mut [u8]) -> Result<&'a [u8], Error> {
    let header = bytes.get(..8).ok_or(Error::MemoryMap)?;
    let entry_size = read_u32(header) as usize;
    let entries = &bytes[8..];
    if entry_size < 24
        || !entry_size.is_multiple_of(8)
        || read_u32(&header[4..]) != 0
        || entries.is_empty()
        || !entries.len().is_multiple_of(entry_size)
    {
        return Err(Error::MemoryMap);
    }
    let length = 24usize
        .checked_mul(entries.len() / entry_size)
        .ok_or(Error::MemoryMap)?;
    let out = out.get_mut(..length).ok_or(Error::MemoryMap)?;
    for (entry, target) in entries
        .chunks_exact(entry_size)
        .zip(out.chunks_exact_mut(24))
    {
        target[..4].copy_from_slice(&20u32.to_le_bytes());
        target[4..].copy_from_slice(&entry[..20]);
    }
    Ok(out)
}
