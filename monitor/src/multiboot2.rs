use core::ops::Range;

#[path = "multiboot2/memory_map.rs"]
mod memory_map;

pub(crate) const MAGIC: u32 = 0x36d76289;
pub(crate) const MAX_INFO_BYTES: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Error {
    Info,
    Tag,
    MissingTag,
    DuplicateTag,
    Command,
    MemoryMap,
    Module,
    BootServices,
}

pub(crate) struct BootInfo<'a> {
    bytes: &'a [u8],
    command: &'a [u8],
    memory_map: &'a [u8],
    pub(crate) rsdp: Option<&'a [u8]>,
}

impl<'a> BootInfo<'a> {
    pub(crate) fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        if bytes.len() < 16
            || bytes.len() > MAX_INFO_BYTES
            || !bytes.len().is_multiple_of(8)
            || read_u32(bytes) as usize != bytes.len()
            || read_u32(&bytes[4..]) != 0
        {
            return Err(Error::Info);
        }
        let mut command = None;
        let mut memory_map = None;
        let mut old_rsdp = None;
        let mut new_rsdp = None;
        let mut remaining = &bytes[8..];
        loop {
            let (kind, payload, tail) = tag(remaining)?;
            match kind {
                0 if payload.is_empty() && tail.is_empty() => break,
                0 => return Err(Error::Tag),
                1 => set_once(&mut command, payload)?,
                3 => return Err(Error::Module),
                6 => set_once(&mut memory_map, payload)?,
                14 => set_once(&mut old_rsdp, payload)?,
                15 => set_once(&mut new_rsdp, payload)?,
                18 => return Err(Error::BootServices),
                _ => {}
            }
            remaining = tail;
        }
        let command = command.ok_or(Error::MissingTag)?;
        let command = command.strip_suffix(&[0]).ok_or(Error::Command)?;
        if command.contains(&0) {
            return Err(Error::Command);
        }
        Ok(Self {
            bytes,
            command,
            memory_map: memory_map.ok_or(Error::MissingTag)?,
            rsdp: new_rsdp.or(old_rsdp),
        })
    }

    pub(crate) fn span(&self, address: u32) -> Range<u64> {
        let address = u64::from(address);
        address..address + self.bytes.len() as u64
    }

    pub(crate) fn command(&self) -> &[u8] {
        self.command
    }

    pub(crate) fn memory_map<'out>(&self, out: &'out mut [u8]) -> Result<&'out [u8], Error> {
        memory_map::to_multiboot1(self.memory_map, out)
    }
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
fn the_complete_boot_handoff_needs_command_and_map_tags() {
    let bytes = [16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 0];
    assert_eq!(BootInfo::parse(&bytes).err(), Some(Error::MissingTag));
}
