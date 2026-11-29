#[path = "acpi/reader.rs"]
mod reader;

pub(crate) use reader::{FirmwareMemory, Region};

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum AcpiError {
    InvalidRegion,
    MissingSpan,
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
