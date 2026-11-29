use crate::{
    amdvi_pci::{Capability, Function},
    inspection::{Aperture, Error, Observation},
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
const PLAN: [u64; 5] = [
    0xfed8_0018,
    0xfed8_0000,
    0xfed8_0008,
    0xfed8_0010,
    0xfed8_0030,
];

#[test]
fn rejects_physical_disabled_and_unqualified_targets_without_a_reader() {
    assert_eq!(
        Aperture::admit(false, &CAPABILITY).err(),
        Some(Error::Platform)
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

#[test]
fn reports_features_after_control_and_configured_bases_check_zero() {
    let ap = Aperture::admit(true, &CAPABILITY).unwrap();
    let mut read = Vec::new();
    let result = ap.observe(|address| {
        read.push(address);
        Some(if address == 0xfed8_0030 { 0x2dd3 } else { 0 })
    });
    assert_eq!(ap.page(), 0xfed8_0000..0xfed8_1000);
    assert_eq!(read, PLAN);
    assert_eq!(
        result,
        Ok(Observation {
            extended_features: 0x2dd3
        })
    );
}

#[test]
fn aborts_on_the_first_inaccessible_or_configured_register() {
    let ap = Aperture::admit(true, &CAPABILITY).unwrap();
    for (fault, failed) in [(None, Error::Unavailable), (Some(1), Error::Configured)] {
        let limit = if fault.is_none() { 5 } else { 4 };
        for stop_at in &PLAN[..limit] {
            let mut read = Vec::new();
            let result = ap.observe(|address| {
                read.push(address);
                if address == *stop_at { fault } else { Some(0) }
            });
            assert_eq!(result.as_ref().err(), Some(&failed));
            assert_eq!(read.last(), Some(stop_at));
            assert!(PLAN.starts_with(&read));
        }
    }
}

#[test]
fn authorizes_only_complete_aligned_reads_and_a_supervisor_uc_nx_leaf() {
    let ap = Aperture::admit(true, &CAPABILITY).unwrap();
    assert_eq!(ap.read_only_uc_leaf(), 0x8000_0000_fed8_0019);
    assert_eq!(ap.read_offset(0xfed8_0ff8), Some(0xff8));
    for address in [
        0,
        0xfed7_fff8,
        0xfed8_0001,
        0xfed8_0fff,
        0xfed8_1000,
        u64::MAX,
    ] {
        assert_eq!(ap.read_offset(address), None);
    }
}
