use super::{AcpiError, checksum};

const LEGACY_BYTES: usize = 20;
const EXTENDED_BYTES: usize = 36;

pub(super) struct Root {
    pub address: u64,
    pub signature: &'static [u8; 4],
    pub entry_bytes: usize,
}

pub(super) fn root(rsdp: &[u8]) -> Result<Root, AcpiError> {
    let legacy = rsdp.get(..LEGACY_BYTES).ok_or(AcpiError::Rsdp)?;
    if !legacy.starts_with(b"RSD PTR ") {
        return Err(AcpiError::Rsdp);
    }
    checksum(legacy)?;
    let rsdt = u32::from_le_bytes(legacy[16..20].try_into().unwrap());
    match legacy[15] {
        0 if rsdp.len() == LEGACY_BYTES => {}
        2.. if rsdp.len() >= EXTENDED_BYTES => {
            let length = u32::from_le_bytes(rsdp[20..24].try_into().unwrap()) as usize;
            if length != rsdp.len() {
                return Err(AcpiError::Rsdp);
            }
            checksum(rsdp)?;
            let xsdt = u64::from_le_bytes(rsdp[24..32].try_into().unwrap());
            if xsdt != 0 {
                return Ok(Root {
                    address: xsdt,
                    signature: b"XSDT",
                    entry_bytes: 8,
                });
            }
        }
        _ => return Err(AcpiError::Rsdp),
    }
    if rsdt == 0 {
        return Err(AcpiError::Rsdp);
    }
    Ok(Root {
        address: u64::from(rsdt),
        signature: b"RSDT",
        entry_bytes: 4,
    })
}

#[cfg(test)]
#[test]
fn the_rsdp_uses_legacy_checksum_before_the_root_address() {
    let mut bytes = [0u8; 20];
    bytes[..8].copy_from_slice(b"RSD PTR ");
    bytes[16] = 1;
    assert_eq!(root(&bytes).err(), Some(AcpiError::Checksum));
    bytes[8] = 0u8.wrapping_sub(bytes.iter().copied().fold(0u8, u8::wrapping_add));
    let root = root(&bytes).unwrap();
    assert_eq!(root.signature, b"RSDT");
    assert_eq!(root.address, 1);
    assert_eq!(root.entry_bytes, 4);
}
