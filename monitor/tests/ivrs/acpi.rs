use crate::{
    acpi::{FirmwareMemory, Region, find_ivrs},
    discovery::TABLE,
};

const ROOT: u64 = 0x10000;
const IVRS: u64 = 0x20000;
const HIGH_IVRS: u64 = (1 << 32) | IVRS;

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
