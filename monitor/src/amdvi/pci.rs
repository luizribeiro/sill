use crate::ivrs::Ivhd;

#[path = "pci/selector.rs"]
mod mechanism;
pub(crate) use mechanism::selector;

#[cfg(kani)]
#[path = "pci/proof.rs"]
mod proof;

pub(crate) const CONFIG_BYTES: usize = 256;
const SECURE_DEVICE: u8 = 0x0f;
const AMDVI_CAP_TYPE: u8 = 3;
const APERTURE_MASK: u64 = !0x3fff;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Function {
    pub segment: u16,
    pub requester: u16,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Capability {
    pub function: Function,
    pub offset: u16,
    pub mmio_base: u64,
    pub aperture_enabled: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Error {
    Identity,
    MissingFunction,
    Chain,
    Capability,
    Address,
}

/// Corroborate one firmware descriptor against a captured PCI function.
#[cfg(any(test, kani))]
pub(crate) fn corroborate(
    unit: &Ivhd<'_>,
    function: Function,
    config: &[u8; CONFIG_BYTES],
) -> Result<Capability, Error> {
    corroborate_with(unit, function, |offset| {
        let start = usize::from(offset);
        let bytes = config.get(start..start + 4)?;
        Some(u32::from_le_bytes(bytes.try_into().unwrap()))
    })
}

pub(crate) fn corroborate_with(
    unit: &Ivhd<'_>,
    function: Function,
    mut read: impl FnMut(u8) -> Option<u32>,
) -> Result<Capability, Error> {
    if (function.segment, function.requester) != (unit.segment, unit.requester) {
        return Err(Error::Identity);
    }
    if read(0).ok_or(Error::Chain)? as u16 == u16::MAX {
        return Err(Error::MissingFunction);
    }
    let status = read(0x04).ok_or(Error::Chain)? >> 16;
    let header_type = (read(0x0c).ok_or(Error::Chain)? >> 16) & 0x7f;
    if status & (1 << 4) == 0 || header_type > 1 {
        return Err(Error::Chain);
    }

    let raw_address = find_aperture(&mut read, unit.capability_offset)?;
    let mmio_base = raw_address & APERTURE_MASK;
    if mmio_base == 0 || mmio_base != unit.mmio_base {
        return Err(Error::Address);
    }
    Ok(Capability {
        function,
        offset: unit.capability_offset,
        mmio_base,
        aperture_enabled: raw_address & 1 != 0,
    })
}

fn find_aperture(read: &mut impl FnMut(u8) -> Option<u32>, target: u16) -> Result<u64, Error> {
    let mut offset = read(0x34).ok_or(Error::Chain)? as u8;
    let mut seen = 0u64;
    let mut bodies = 0u64;
    let mut matched = None;
    while offset != 0 {
        if offset < 0x40 || !offset.is_multiple_of(4) {
            return Err(Error::Chain);
        }
        let slot = 1u64 << ((offset - 0x40) / 4);
        if (seen | bodies) & slot != 0 {
            return Err(Error::Chain);
        }
        seen |= slot;

        let [id, next, info, features] = read(offset).ok_or(Error::Chain)?.to_le_bytes();
        if id == SECURE_DEVICE && info & 7 == AMDVI_CAP_TYPE {
            // Range and Misc0 follow the aperture. CapExt adds Misc1.
            let dwords = 5 + usize::from(features & 0x10 != 0);
            let body_slots = slot * ((1 << dwords) - 2);
            if usize::from(offset) + 4 * dwords > CONFIG_BYTES || seen & body_slots != 0 {
                return Err(Error::Chain);
            }
            bodies |= body_slots;
            if u16::from(offset) == target {
                matched = Some(offset);
            }
        }
        offset = next;
    }

    let offset = matched.ok_or(Error::Capability)?;
    let low = read(offset + 4).ok_or(Error::Chain)?;
    let high = read(offset + 8).ok_or(Error::Chain)?;
    Ok((u64::from(high) << 32) | u64::from(low))
}
