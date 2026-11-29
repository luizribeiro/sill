use crate::{
    amdvi_pci::{Capability, Function},
    inspection::{Aperture, Error},
};

const CAPABILITY: Capability = Capability {
    function: Function {
        segment: 0,
        requester: 0x10,
    },
    offset: 0x40,
    mmio_base: 0xfed8_0000,
    aperture_enabled: true,
};
#[test]
fn rejects_physical_disabled_and_unqualified_targets_without_a_reader() {
    assert_eq!(
        Aperture::admit(false, &CAPABILITY).err(),
        Some(Error::Platform)
    );
    assert_eq!(
        Aperture::admit(true, &CAPABILITY).unwrap().page(),
        0xfed8_0000..0xfed8_1000
    );
    let mut capability = CAPABILITY;
    capability.aperture_enabled = false;
    assert_eq!(
        Aperture::admit(true, &capability).err(),
        Some(Error::Disabled)
    );
    capability.aperture_enabled = true;
    capability.function.segment = 1;
    assert_eq!(
        Aperture::admit(true, &capability).err(),
        Some(Error::Location)
    );
    capability.function.segment = 0;
    for address in [0, 0xfed8_1000, u64::MAX] {
        capability.mmio_base = address;
        assert_eq!(
            Aperture::admit(true, &capability).err(),
            Some(Error::Location)
        );
    }
}
