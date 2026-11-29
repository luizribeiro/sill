use crate::{
    acpi::{AcpiError, FirmwareMemory, Region, find_ivrs},
    discovery::TABLE,
    ivrs::ParseError,
};

const ROOT: u64 = 0x10000;
const IVRS: u64 = 0x20000;
const HIGH_IVRS: u64 = (1 << 32) | IVRS;
const OTHER: u64 = 0x30000;

fn checksum(bytes: &mut [u8], offset: usize) {
    bytes[offset] = 0;
    bytes[offset] = 0u8.wrapping_sub(bytes.iter().copied().fold(0, u8::wrapping_add));
}

fn rsdp(rsdt: u32, xsdt: Option<u64>) -> Vec<u8> {
    let mut bytes = vec![0; if xsdt.is_some() { 36 } else { 20 }];
    bytes[..8].copy_from_slice(b"RSD PTR ");
    bytes[16..20].copy_from_slice(&rsdt.to_le_bytes());
    if let Some(xsdt) = xsdt {
        bytes[15] = 2;
        bytes[20..24].copy_from_slice(&36u32.to_le_bytes());
        bytes[24..32].copy_from_slice(&xsdt.to_le_bytes());
    }
    checksum(&mut bytes[..20], 8);
    if xsdt.is_some() {
        checksum(&mut bytes, 32);
    }
    bytes
}

fn table(signature: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0; 36 + payload.len()];
    bytes[..4].copy_from_slice(signature);
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes[8] = 1;
    bytes[36..].copy_from_slice(payload);
    checksum(&mut bytes, 9);
    bytes
}

#[test]
fn selects_rsdt_for_legacy_and_xsdt_for_a_nonzero_extended_address() {
    let legacy = table(b"RSDT", &(IVRS as u32).to_le_bytes());
    let modern = table(b"XSDT", &HIGH_IVRS.to_le_bytes());
    for (rsdp, root, address) in [
        (rsdp(ROOT as u32, None), &legacy, IVRS),
        (rsdp(ROOT as u32, Some(0)), &legacy, IVRS),
        (rsdp(1, Some(ROOT)), &modern, HIGH_IVRS),
    ] {
        let regions = [
            Region {
                address: ROOT,
                bytes: root,
            },
            Region {
                address,
                bytes: &TABLE,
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
}

#[test]
fn rejects_bad_rsdp_signature_lengths_revision_and_either_checksum() {
    let valid = rsdp(ROOT as u32, Some(ROOT));
    let memory = FirmwareMemory::new(&[]).unwrap();
    for length in 0..valid.len() {
        assert!(find_ivrs(&valid[..length], &memory).is_err());
    }
    for offset in [8, 32] {
        let mut bad = valid.clone();
        bad[offset] ^= 1;
        assert_eq!(find_ivrs(&bad, &memory).err(), Some(AcpiError::Checksum));
    }
    for offset in [0, 15, 20] {
        let mut bad = valid.clone();
        bad[offset] ^= if offset == 15 { 3 } else { 1 };
        checksum(&mut bad[..20], 8);
        checksum(&mut bad, 32);
        assert_eq!(find_ivrs(&bad, &memory).err(), Some(AcpiError::Rsdp));
    }
    assert_eq!(
        find_ivrs(&rsdp(0, Some(0)), &memory).err(),
        Some(AcpiError::Rsdp)
    );
}

#[test]
fn rejects_short_overlapping_unsorted_or_wrapping_memory_spans() {
    let bytes = [0; 16];
    let region = |address| Region {
        address,
        bytes: &bytes,
    };
    for regions in [
        [region(16), region(31)],
        [region(32), region(16)],
        [region(0), region(16)],
        [region(16), region(u64::MAX - 15)],
    ] {
        assert_eq!(
            FirmwareMemory::new(&regions).err(),
            Some(AcpiError::InvalidRegion)
        );
    }
    let regions = [region(16), region(32), region(100)];
    let memory = FirmwareMemory::new(&regions).unwrap();
    assert!(core::ptr::eq(memory.read(17, 15).unwrap(), &bytes[1..]));
    for (address, length) in [
        (0, 1),
        (15, 1),
        (16, 0),
        (17, 16),
        (48, 1),
        (99, 1),
        (u64::MAX, 2),
    ] {
        assert_eq!(memory.read(address, length), Err(AcpiError::MissingSpan));
    }
}

#[test]
fn requires_the_selected_root_and_full_ivrs_to_fit_checked_spans() {
    let rsdp = rsdp(1, Some(ROOT));
    let valid = table(b"XSDT", &IVRS.to_le_bytes());
    let mut bad_checksum = valid.clone();
    bad_checksum[9] ^= 1;
    let mut bad_revision = valid.clone();
    bad_revision[8] = 2;
    checksum(&mut bad_revision, 9);
    for (root, ivrs, error) in [
        (&valid[..35], TABLE.as_slice(), AcpiError::MissingSpan),
        (&valid[..43], TABLE.as_slice(), AcpiError::MissingSpan),
        (
            valid.as_slice(),
            &TABLE[..TABLE.len() - 1],
            AcpiError::MissingSpan,
        ),
        (
            table(b"XSDT", &[0]).as_slice(),
            TABLE.as_slice(),
            AcpiError::Root,
        ),
        (
            table(b"RSDT", &IVRS.to_le_bytes()).as_slice(),
            TABLE.as_slice(),
            AcpiError::Root,
        ),
        (bad_revision.as_slice(), TABLE.as_slice(), AcpiError::Root),
        (
            bad_checksum.as_slice(),
            TABLE.as_slice(),
            AcpiError::Checksum,
        ),
    ] {
        let regions = [
            Region {
                address: ROOT,
                bytes: root,
            },
            Region {
                address: IVRS,
                bytes: ivrs,
            },
        ];
        assert_eq!(
            find_ivrs(&rsdp, &FirmwareMemory::new(&regions).unwrap()).err(),
            Some(error)
        );
    }
    let mut ivrs = TABLE;
    ivrs[9] ^= 1;
    let regions = [
        Region {
            address: ROOT,
            bytes: &valid,
        },
        Region {
            address: IVRS,
            bytes: &ivrs,
        },
    ];
    let result = find_ivrs(&rsdp, &FirmwareMemory::new(&regions).unwrap());
    assert_eq!(result.err(), Some(AcpiError::Ivrs(ParseError::Checksum)));
}

#[test]
fn only_reports_absence_after_reading_every_header_and_rejects_duplicates() {
    let rsdp = rsdp(1, Some(ROOT));
    let non_ivrs = table(b"APIC", &[]);
    for (addresses, duplicate_bytes, error) in [
        ([IVRS, IVRS], &TABLE[..], Some(AcpiError::DuplicateIvrs)),
        ([IVRS, OTHER], &TABLE[..], Some(AcpiError::DuplicateIvrs)),
        ([IVRS, OTHER], &TABLE[..35], Some(AcpiError::MissingSpan)),
        ([IVRS, 0], &TABLE[..], Some(AcpiError::MissingSpan)),
        ([OTHER, OTHER], &non_ivrs[..], None),
    ] {
        let payload = addresses.map(u64::to_le_bytes).concat();
        let root = table(b"XSDT", &payload);
        let regions = [
            Region {
                address: ROOT,
                bytes: &root,
            },
            Region {
                address: IVRS,
                bytes: &TABLE,
            },
            Region {
                address: OTHER,
                bytes: duplicate_bytes,
            },
        ];
        let result = find_ivrs(&rsdp, &FirmwareMemory::new(&regions).unwrap());
        match error {
            Some(error) => assert_eq!(result.err(), Some(error)),
            None => assert!(result.unwrap().is_none()),
        }
    }
}
