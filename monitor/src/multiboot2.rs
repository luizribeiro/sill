#[path = "multiboot2/memory_map.rs"]
mod memory_map;

#[derive(Debug, Eq, PartialEq)]
enum Error {
    MemoryMap,
    Tag,
    DuplicateTag,
}

fn set_once<'a>(slot: &mut Option<&'a [u8]>, bytes: &'a [u8]) -> Result<(), Error> {
    if slot.replace(bytes).is_some() {
        return Err(Error::DuplicateTag);
    }
    Ok(())
}

fn tag(bytes: &[u8]) -> Result<(u32, &[u8], &[u8]), Error> {
    let header = bytes.get(..8).ok_or(Error::Tag)?;
    let kind = read_u32(header);
    let length = read_u32(&header[4..]) as usize;
    let end = length.checked_next_multiple_of(8).ok_or(Error::Tag)?;
    Ok((
        kind,
        bytes.get(8..length).ok_or(Error::Tag)?,
        bytes.get(end..).ok_or(Error::Tag)?,
    ))
}

fn read_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().unwrap())
}

#[cfg(test)]
#[test]
fn multiboot2_tag_padding_must_fit() {
    let header = [9, 0, 0, 0, 9, 0, 0, 0, 3];
    assert_eq!(tag(&header).err(), Some(Error::Tag));
    let mut padded = [0; 16];
    padded[..9].copy_from_slice(&header);
    assert_eq!(tag(&padded).unwrap(), (9, &[3][..], &[][..]));
}
