use crate::ivrs::Ivhd;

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

/// Corroborate one firmware descriptor against the snapshot of its PCI function.
pub(crate) fn corroborate(
    unit: &Ivhd<'_>,
    function: Function,
    config: &[u8; CONFIG_BYTES],
) -> Result<Capability, Error> {
    if (function.segment, function.requester) != (unit.segment, unit.requester) {
        return Err(Error::Identity);
    }
    if config[..2] == [0xff, 0xff] {
        return Err(Error::MissingFunction);
    }
    if config[0x06] & (1 << 4) == 0 || config[0x0e] & 0x7f > 1 {
        return Err(Error::Chain);
    }

    let raw_address = find_aperture(config, unit.capability_offset)?;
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

fn find_aperture(config: &[u8; CONFIG_BYTES], target: u16) -> Result<u64, Error> {
    let mut offset = config[0x34];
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

        let header = &config[usize::from(offset)..];
        if header[0] == SECURE_DEVICE && header[2] & 7 == AMDVI_CAP_TYPE {
            // Range and Misc0 follow the aperture. CapExt adds Misc1.
            let dwords = 5 + usize::from(header[3] & 0x10 != 0);
            let capability = header.get(..4 * dwords).ok_or(Error::Chain)?;
            let body_slots = slot * ((1 << dwords) - 2);
            if seen & body_slots != 0 {
                return Err(Error::Chain);
            }
            bodies |= body_slots;
            if u16::from(offset) == target {
                matched = Some(u64::from_le_bytes(capability[4..12].try_into().unwrap()));
            }
        }
        offset = header[1];
    }
    matched.ok_or(Error::Capability)
}

#[cfg(test)]
#[test]
fn follows_reachable_capabilities_and_rejects_self_references() {
    let mut config = [0; CONFIG_BYTES];
    config[0x34] = 0x60;
    config[0x61] = 0x40;
    config[0x40] = 0x0f;
    config[0x42] = 3;
    config[0x46] = 0xd8;
    assert_eq!(find_aperture(&config, 0x40), Ok(0x00d8_0000));
    config[0x41] = 0x40;
    assert_eq!(find_aperture(&config, 0x40), Err(Error::Chain));
}
