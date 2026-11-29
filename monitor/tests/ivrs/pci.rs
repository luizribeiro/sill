#[path = "pci_fixture.rs"]
mod fixture;

use crate::{
    amdvi_pci::{Capability, Error, Function, corroborate},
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

#[test]
fn requires_the_exact_function_offset_type_and_aperture() {
    let mut unit = units().into_iter().next().unwrap();
    for function in [
        Function {
            segment: 1,
            ..FUNCTION
        },
        Function {
            requester: 0,
            ..FUNCTION
        },
    ] {
        assert_eq!(
            corroborate(&unit, function, &CAPTURED),
            Err(Error::Identity)
        );
    }
    for (offset, value, error) in [
        (0x06, 0, Error::Chain),
        (0x0e, 2, Error::Chain),
        (0x34, 0, Error::Capability),
        (0x40, 1, Error::Capability),
        (0x42, 1, Error::Capability),
        (0x46, 0, Error::Address),
        (0x48, 1, Error::Address),
    ] {
        let mut config = CAPTURED;
        config[offset] = value;
        assert_eq!(corroborate(&unit, FUNCTION, &config), Err(error));
    }
    assert_eq!(
        corroborate(&unit, FUNCTION, &[0xff; 256]),
        Err(Error::MissingFunction)
    );
    unit.capability_offset = 0x44;
    assert_eq!(
        corroborate(&unit, FUNCTION, &CAPTURED),
        Err(Error::Capability)
    );
    unit.capability_offset = 0x5c;
    assert_eq!(
        corroborate(&unit, FUNCTION, &CAPTURED),
        Err(Error::Capability)
    );
}

#[test]
fn rejects_cycles_bad_pointers_overlaps_and_truncated_capabilities() {
    let unit = units().into_iter().next().unwrap();
    for (byte, value) in [
        (0x34, 0x3c),
        (0x34, 0x41),
        (0x41, 0x40),
        (0x41, 0x44),
        (0x41, 0x4c),
        (0x41, 0x50),
        (0x41, 0x54),
        (0x41, 0x60),
    ] {
        let mut config = CAPTURED;
        config[byte] = value;
        assert_eq!(corroborate(&unit, FUNCTION, &config), Err(Error::Chain));
    }
    let mut config = CAPTURED;
    config[0x41] = 0x54;
    config[0x43] &= !0x10;
    assert!(corroborate(&unit, FUNCTION, &config).is_ok());
    for (offset, features) in [(0xf0, 0), (0xec, 0x10), (0xfc, 0x10)] {
        let mut config = CAPTURED;
        config[0x41] = offset;
        let start = usize::from(offset);
        config[start..start + 4].copy_from_slice(&[0x0f, 0, 3, features]);
        assert_eq!(corroborate(&unit, FUNCTION, &config), Err(Error::Chain));
    }
}

#[test]
fn resolves_distinct_units_by_capability_offset_on_a_single_function() {
    for (offset, features) in [(0xec, 0), (0xe8, 0x10)] {
        let mut unit = units().into_iter().next().unwrap();
        let mut config = CAPTURED;
        config[0x41] = offset;
        let start = usize::from(offset);
        config[start..start + 4].copy_from_slice(&[0x0f, 0, 3, features]);
        config[start + 4..start + 12].copy_from_slice(&0x2_0000_4000u64.to_le_bytes());
        assert_eq!(corroborate(&unit, FUNCTION, &config).unwrap().offset, 0x40);
        unit.capability_offset = u16::from(offset);
        unit.mmio_base = 0x2_0000_4000;
        assert_eq!(
            corroborate(&unit, FUNCTION, &config).unwrap().offset,
            u16::from(offset)
        );
    }
}

#[test]
fn walks_all_conventional_capability_slots_before_reporting_absence() {
    let unit = units().into_iter().next().unwrap();
    let mut config = [0; 256];
    config[..2].copy_from_slice(&CAPTURED[..2]);
    config[0x06] = 0x10;
    config[0x34] = 0x40;
    for offset in (0x40..=0xfc_u8).step_by(4) {
        config[usize::from(offset)] = 1;
        config[usize::from(offset) + 1] = offset.checked_add(4).unwrap_or(0);
    }
    assert_eq!(
        corroborate(&unit, FUNCTION, &config),
        Err(Error::Capability)
    );
    config[0xfd] = 0x40;
    assert_eq!(corroborate(&unit, FUNCTION, &config), Err(Error::Chain));
}

#[path = "../../src/boot_verification/amdvi_pci_policy.rs"]
mod policy;

#[test]
fn emulated_policy_qualifies_the_bridge_and_function_before_extra_reads() {
    let mut unit = units().into_iter().next().unwrap();
    let bridge = 0x8000_0000;
    let identity = 0x8000_0800;
    let mut reads = Vec::new();
    assert_eq!(
        policy::corroborate(&unit, |key| {
            reads.push(key);
            u32::MAX
        }),
        Err(policy::Error::Bridge)
    );
    assert_eq!(reads, [bridge]);
    reads.clear();
    assert_eq!(
        policy::corroborate(&unit, |key| {
            reads.push(key);
            if key == bridge {
                0x29c0_8086
            } else {
                0x1237_8086
            }
        }),
        Err(policy::Error::Device)
    );
    assert_eq!(reads, [bridge, identity]);

    unit.segment = 1;
    assert_eq!(
        policy::corroborate(&unit, |_| panic!("segment mismatch accessed PCI")),
        Err(policy::Error::Segment)
    );
}

#[test]
fn qualified_read_path_only_fetches_headers_and_the_matching_aperture() {
    let unit = units().into_iter().next().unwrap();
    let bridge = 0x8000_0000;
    let mut reads = Vec::new();
    let matched = policy::corroborate(&unit, |key| {
        reads.push(key);
        if key == bridge {
            return 0x29c0_8086;
        }
        assert_eq!(key & !0xff, 0x8000_0800);
        let offset = usize::from(key as u8);
        u32::from_le_bytes(CAPTURED[offset..offset + 4].try_into().unwrap())
    });
    assert_eq!(matched.unwrap().mmio_base, 0xfed8_0000);
    assert_eq!(reads[0], bridge);
    assert_eq!(
        reads[1..].iter().map(|key| *key as u8).collect::<Vec<_>>(),
        [0, 4, 0x0c, 0x34, 0x60, 0x5c, 0x58, 0x40, 0x44, 0x48],
    );
}
