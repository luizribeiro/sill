use crate::{
    amdvi_pci::{self, Capability, Function, selector},
    ivrs::Ivhd,
};

const Q35_BRIDGE: Function = Function {
    segment: 0,
    requester: 0,
};
const Q35_BRIDGE_ID: u32 = 0x29c0_8086;
const AMDVI_ID: u32 = 0x1419_1022;

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Error {
    Segment,
    Bridge,
    Device,
    Configuration(amdvi_pci::Error),
}

pub(super) fn corroborate(
    unit: &Ivhd<'_>,
    mut read_word: impl FnMut(u32) -> u32,
) -> Result<Capability, Error> {
    let function = Function {
        segment: unit.segment,
        requester: unit.requester,
    };
    let device = selector(function, 0).ok_or(Error::Segment)?;
    let bridge = selector(Q35_BRIDGE, 0).ok_or(Error::Bridge)?;
    if read_word(bridge) != Q35_BRIDGE_ID {
        return Err(Error::Bridge);
    }
    let device_id = read_word(device);
    if device_id != AMDVI_ID {
        return Err(Error::Device);
    }

    amdvi_pci::corroborate_with(unit, function, |offset| {
        if offset == 0 {
            Some(device_id)
        } else {
            selector(function, offset).map(&mut read_word)
        }
    })
    .map_err(Error::Configuration)
}
