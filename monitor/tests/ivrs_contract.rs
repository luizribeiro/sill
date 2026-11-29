#[path = "../src/amdvi/pci.rs"]
mod amdvi_pci;

#[path = "../src/amdvi/ivrs.rs"]
mod ivrs;

#[path = "../src/amdvi/acpi.rs"]
mod acpi;

#[path = "ivrs/acpi.rs"]
mod acpi_contract;

#[path = "ivrs/discovery.rs"]
mod discovery;

use ivrs::{Descriptor, Ivrs, ParseError};

fn repair(table: &mut [u8]) {
    let length = u32::try_from(table.len()).unwrap();
    table[4..8].copy_from_slice(&length.to_le_bytes());
    table[9] = 0;
    table[9] = 0u8.wrapping_sub(table.iter().copied().fold(0u8, u8::wrapping_add));
}

#[test]
fn rejects_inexact_or_corrupt_tables() {
    let bytes = discovery::TABLE;
    for len in 0..bytes.len() {
        assert_eq!(Ivrs::parse(&bytes[..len]).err(), Some(ParseError::Header));
    }
    let mut appended = bytes.to_vec();
    appended.push(0);
    assert_eq!(Ivrs::parse(&appended).err(), Some(ParseError::Header));
    let mut wrong = bytes;
    wrong[3] = b'T';
    assert_eq!(Ivrs::parse(&wrong).err(), Some(ParseError::Header));
    wrong[3] = b'S';
    wrong[9] ^= 1;
    assert_eq!(Ivrs::parse(&wrong).err(), Some(ParseError::Checksum));
}

#[test]
fn rejects_bad_block_extents_and_recognized_prefixes() {
    for length in [0u16, 4, 23, u16::MAX] {
        let mut table = discovery::TABLE;
        table[50..52].copy_from_slice(&length.to_le_bytes());
        repair(&mut table);
        assert_eq!(Ivrs::parse(&table).err(), Some(ParseError::BlockLength));
    }
    let mut short = discovery::TABLE[..92 + 39].to_vec();
    short[94..96].copy_from_slice(&39u16.to_le_bytes());
    repair(&mut short);
    assert_eq!(Ivrs::parse(&short).err(), Some(ParseError::BlockLength));
}

#[test]
fn retains_opaque_records_and_duplicate_identities_in_order() {
    let mut table = discovery::TABLE.to_vec();
    table[48] = 0x40;
    table.extend_from_slice(&discovery::TABLE[92..]);
    repair(&mut table);
    let parsed = Ivrs::parse(&table).unwrap();
    let descriptors: Vec<_> = parsed.descriptors().collect();
    assert_eq!(
        descriptors[0],
        Descriptor::Opaque {
            kind: 0x40,
            bytes: &table[48..92]
        },
    );
    assert_eq!(descriptors.len(), 3);
    assert_eq!(descriptors[1], descriptors[2]);
}

#[test]
fn rejects_invalid_static_ivhd_encoding_in_either_record() {
    for base in [48, 92] {
        for capability in [0u16, 0x41, 0xf8, 0x140] {
            let mut table = discovery::TABLE;
            table[base + 6..base + 8].copy_from_slice(&capability.to_le_bytes());
            repair(&mut table);
            assert_eq!(Ivrs::parse(&table).err(), Some(ParseError::IvhdEncoding));
        }
        for address in [0u64, 0xfed8_0001, 0xfed8_1000, u64::MAX - 0x3fff] {
            let mut table = discovery::TABLE;
            table[base + 8..base + 16].copy_from_slice(&address.to_le_bytes());
            repair(&mut table);
            assert_eq!(Ivrs::parse(&table).err(), Some(ParseError::IvhdEncoding));
        }
    }
}

#[test]
fn rejects_ivhd_without_a_whole_device_entry_word() {
    for (start, prefix) in [(48, 24), (92, 40)] {
        for extra in [0, 1, 5, 7] {
            let length = prefix + extra;
            let mut table = discovery::TABLE[..start + length].to_vec();
            table[start + 2..start + 4].copy_from_slice(&(length as u16).to_le_bytes());
            repair(&mut table);
            assert_eq!(Ivrs::parse(&table).err(), Some(ParseError::BlockLength));
        }
    }
}

#[path = "ivrs/pci_fixture.rs"]
mod pci_fixture;

#[test]
fn matches_the_exact_firmware_aperture() {
    let table = Ivrs::parse(&discovery::TABLE).unwrap();
    let Some(Descriptor::Hardware(ivhd)) = table.descriptors().next() else {
        panic!()
    };
    let function = amdvi_pci::Function {
        segment: 0,
        requester: 8,
    };
    let result = amdvi_pci::corroborate(&ivhd, function, &pci_fixture::CAPTURED);
    assert_eq!(result.unwrap().mmio_base, ivhd.mmio_base);
}
