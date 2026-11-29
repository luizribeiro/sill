#[path = "acpi/reader.rs"]
mod reader;
#[path = "acpi/rsdp.rs"]
mod rsdp;

pub(crate) use reader::{FirmwareMemory, Region};

use crate::ivrs::{Ivrs, ParseError};

const HEADER_BYTES: usize = 36;

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum AcpiError {
    InvalidRegion,
    MissingSpan,
    Rsdp,
    Root,
    Checksum,
    DuplicateIvrs,
    Ivrs(ParseError),
}

/// Search the selected ACPI root using only supplied immutable table memory.
pub(crate) fn find_ivrs<'a>(
    rsdp: &[u8],
    memory: &FirmwareMemory<'a>,
) -> Result<Option<Ivrs<'a>>, AcpiError> {
    let root = rsdp::root(rsdp)?;
    let root_table = table(memory, root.address, root.signature)?;
    if root_table[8] != 1 {
        return Err(AcpiError::Root);
    }
    checksum(root_table)?;
    let entries = &root_table[HEADER_BYTES..];
    if !entries.len().is_multiple_of(root.entry_bytes) {
        return Err(AcpiError::Root);
    }

    let mut ivrs = None;
    for entry in entries.chunks_exact(root.entry_bytes) {
        let mut address = [0; 8];
        address[..root.entry_bytes].copy_from_slice(entry);
        let address = u64::from_le_bytes(address);
        if memory.read(address, HEADER_BYTES)?.starts_with(b"IVRS")
            && ivrs.replace(address).is_some()
        {
            return Err(AcpiError::DuplicateIvrs);
        }
    }
    ivrs.map(|address| Ivrs::parse(table(memory, address, b"IVRS")?).map_err(AcpiError::Ivrs))
        .transpose()
}

fn table<'a>(
    memory: &FirmwareMemory<'a>,
    address: u64,
    signature: &[u8; 4],
) -> Result<&'a [u8], AcpiError> {
    let header = memory.read(address, HEADER_BYTES)?;
    let length = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
    if !header.starts_with(signature) || length < HEADER_BYTES {
        return Err(AcpiError::Root);
    }
    memory.read(address, length)
}

fn checksum(bytes: &[u8]) -> Result<(), AcpiError> {
    if bytes.iter().copied().fold(0u8, u8::wrapping_add) == 0 {
        Ok(())
    } else {
        Err(AcpiError::Checksum)
    }
}

#[cfg(test)]
#[test]
fn a_read_cannot_join_two_authorized_regions() {
    let bytes = [0; 8];
    let regions = [
        Region {
            address: 1,
            bytes: &bytes,
        },
        Region {
            address: 9,
            bytes: &bytes,
        },
    ];
    let firmware = FirmwareMemory::new(&regions).unwrap();
    assert_eq!(firmware.read(8, 1), Ok(&bytes[..1]));
    assert_eq!(firmware.read(8, 2), Err(AcpiError::MissingSpan));
}

#[cfg(test)]
#[test]
fn finds_the_signed_ivrs_table_in_a_complete_root() {
    let mut root = [0u8; 40];
    root[..4].copy_from_slice(b"RSDT");
    root[4] = 40;
    root[8] = 1;
    root[36..].copy_from_slice(&4096u32.to_le_bytes());
    root[9] = 0u8.wrapping_sub(root.iter().copied().fold(0, u8::wrapping_add));
    let mut rsdp = [0u8; 20];
    rsdp[..8].copy_from_slice(b"RSD PTR ");
    rsdp[16] = 1;
    rsdp[8] = 0u8.wrapping_sub(rsdp.iter().copied().fold(0, u8::wrapping_add));
    let regions = [
        Region {
            address: 1,
            bytes: &root,
        },
        Region {
            address: 4096,
            bytes: &crate::discovery::TABLE,
        },
    ];
    let memory = FirmwareMemory::new(&regions).unwrap();
    assert_eq!(
        find_ivrs(&rsdp, &memory)
            .unwrap()
            .unwrap()
            .descriptors()
            .count(),
        2
    );
}
