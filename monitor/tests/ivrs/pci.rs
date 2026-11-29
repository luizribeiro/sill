#[path = "pci_fixture.rs"]
mod fixture;

use crate::{
    amdvi_pci::{Capability, Function, corroborate},
    discovery::TABLE,
    ivrs::{Descriptor, Ivhd, Ivrs},
};
use fixture::CAPTURED;

const FUNCTION: Function = Function {
    segment: 0,
    requester: 8,
};

fn units() -> [Ivhd<'static>; 2] {
    let parsed = Ivrs::parse(&TABLE).unwrap();
    let mut descriptors = parsed.descriptors();
    let [
        Some(Descriptor::Hardware(first)),
        Some(Descriptor::Hardware(second)),
        None,
    ] = core::array::from_fn(|_| descriptors.next())
    else {
        panic!("expected two hardware descriptors in QEMU capture");
    };
    [first, second]
}

#[test]
fn corroborates_both_captured_firmware_descriptors() {
    for unit in units() {
        assert_eq!(
            corroborate(&unit, FUNCTION, &CAPTURED),
            Ok(Capability {
                function: FUNCTION,
                offset: 0x40,
                mmio_base: 0xfed8_0000,
                aperture_enabled: false,
            })
        );
    }
    let mut config = CAPTURED;
    config[0x44] |= 1;
    assert!(
        corroborate(&units().into_iter().next().unwrap(), FUNCTION, &config)
            .unwrap()
            .aperture_enabled
    );
}
