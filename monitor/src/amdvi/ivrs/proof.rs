use super::{Descriptor, IvhdFeatures, decode, split_block};

#[kani::proof]
fn bounded_block_split_consumes_exactly_the_length_on_success() {
    let bytes: [u8; 64] = kani::any();
    let len = kani::any_where(|len: &usize| *len <= bytes.len());
    let bytes = &bytes[..len];
    let expected = usize::from(u16::from_le_bytes(
        bytes
            .get(2..4)
            .and_then(|field| field.try_into().ok())
            .unwrap_or([0, 0]),
    ));
    let result = split_block(bytes);
    assert_eq!(result.is_ok(), len >= 6 && expected >= 6 && expected <= len);
    if let Ok((block, tail)) = result {
        assert!(core::ptr::eq(block, &bytes[..expected]));
        assert!(core::ptr::eq(tail, &bytes[expected..]));
        assert!(tail.len() < bytes.len());
    }
}

#[kani::proof]
fn recognized_ivhd_fields_are_bounded_before_borrowing_the_tail() {
    let bytes: [u8; 64] = kani::any();
    let len = kani::any_where(|len: &usize| (6..=bytes.len()).contains(len));
    let block = &bytes[..len];
    let prefix = match block[0] {
        0x10 => 24,
        0x11 => 40,
        kind => {
            assert!(
                matches!(decode(block), Ok(Descriptor::Opaque { kind: actual, bytes })
                if actual == kind && core::ptr::eq(bytes, block))
            );
            return;
        }
    };
    let result = decode(block);
    if len < prefix {
        assert!(result.is_err());
        return;
    }
    let cap = u16::from_le_bytes([block[6], block[7]]);
    let base = u64::from_le_bytes(block[8..16].try_into().unwrap());
    let valid = len >= prefix + 4
        && len % 4 == 0
        && cap >= 0x40
        && cap < 0xf5
        && cap & 3 == 0
        && base & 0x3fff == 0
        && base > 0
        && u128::from(base) + 0x4000 <= u128::from(u64::MAX);
    assert_eq!(result.is_ok(), valid);
    if let Ok(descriptor) = result {
        let Descriptor::Hardware(unit) = descriptor else {
            panic!("recognized IVHD was not decoded");
        };
        assert_eq!((unit.capability_offset, unit.mmio_base), (cap, base));
        assert!(core::ptr::eq(unit.entries, &block[prefix..]));
        assert_eq!(
            matches!(unit.features, IvhdFeatures::Type11 { .. }),
            prefix == 40
        );
    }
}
