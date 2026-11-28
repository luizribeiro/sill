#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub start: u64,
    /// Exclusive physical end address.
    pub end: u64,
    pub kind: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapError {
    TruncatedSize,
    ShortEntry,
    TruncatedEntry,
    ExtentOverflow,
}

/// Walk the exact Multiboot v1 map byte slice. Validate the entire iterator before
/// using any reported RAM.
pub fn regions(bytes: &[u8]) -> impl Iterator<Item = Result<Region, MapError>> + '_ {
    let mut remaining = Some(bytes);
    core::iter::from_fn(move || {
        Some(parse_entry(remaining.take()?).map(|(region, rest)| {
            remaining = (!rest.is_empty()).then_some(rest);
            region
        }))
    })
}

fn parse_entry(bytes: &[u8]) -> Result<(Region, &[u8]), MapError> {
    let (size, body) = bytes
        .split_first_chunk::<4>()
        .ok_or(MapError::TruncatedSize)?;
    let size = u32::from_le_bytes(*size);
    if size < 20 {
        return Err(MapError::ShortEntry);
    }
    let (entry, rest) = body
        .split_at_checked(size as usize)
        .ok_or(MapError::TruncatedEntry)?;
    let start = u64::from_le_bytes(entry[..8].try_into().unwrap());
    let length = u64::from_le_bytes(entry[8..16].try_into().unwrap());
    let end = start.checked_add(length).ok_or(MapError::ExtentOverflow)?;
    let kind = u32::from_le_bytes(entry[16..20].try_into().unwrap());
    Ok((Region { start, end, kind }, rest))
}
