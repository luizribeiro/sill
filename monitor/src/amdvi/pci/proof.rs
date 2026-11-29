use super::{Capability, Function, Ivhd, corroborate};
use crate::ivrs::IvhdFeatures;

const FUNCTION: Function = Function {
    segment: 0,
    requester: 8,
};

#[kani::proof]
#[kani::unwind(6)]
fn matches_only_the_reachable_typed_aperture_of_the_named_function() {
    let id: u8 = kani::any();
    let info: u8 = kani::any();
    let next: u8 = kani::any();
    let features: u8 = kani::any();
    let raw: u64 = kani::any();
    let base: u64 = kani::any();
    let has_list: bool = kani::any();
    let head_reaches_unit: bool = kani::any();
    let function = Function {
        segment: kani::any(),
        requester: kani::any(),
    };
    let unit = Ivhd {
        flags: 0,
        requester: FUNCTION.requester,
        capability_offset: 0x40,
        mmio_base: base,
        segment: FUNCTION.segment,
        information: 0,
        features: IvhdFeatures::Type10 { reporting: 0 },
        entries: &[],
    };
    let mut config = [0; 256];
    config[0] = 0x22;
    config[6] = if has_list { 0x10 } else { 0 };
    config[0x34] = if head_reaches_unit { 0x40 } else { 0 };
    config[0x40..0x44].copy_from_slice(&[id, next, info, features]);
    config[0x44..0x4c].copy_from_slice(&raw.to_le_bytes());
    let actual = corroborate(&unit, function, &config);

    let end = if features & 0x10 == 0 { 0x54 } else { 0x58 };
    let expected = function == FUNCTION
        && has_list
        && head_reaches_unit
        && id == 0x0f
        && info % 8 == 3
        && (next == 0 || (next >= end && next % 4 == 0))
        && (raw & !0x3fff) == base
        && base != 0;
    assert_eq!(actual.is_ok(), expected);
    if let Ok(capability) = actual {
        assert_eq!(
            capability,
            Capability {
                function,
                offset: 0x40,
                mmio_base: base,
                aperture_enabled: raw % 2 == 1,
            }
        );
    }
}
