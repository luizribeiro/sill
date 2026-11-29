use super::{FwCfg, RepInput};

#[kani::proof]
#[kani::unwind(7)]
fn selector_resets_the_fifo_for_legacy_and_unsupported_items() {
    let selector: u32 = kani::any();
    let value = selector as u16 & 0xbfff;
    kani::assume(!matches!(value, 0x19 | 0x20));
    let expected = match value {
        0 => [0x51, 0x45, 0x4d, 0x55, 0, 0],
        1 => [1, 0, 0, 0, 0, 0],
        _ => [0; 6],
    };
    let mut device = FwCfg::test_device();
    assert_eq!(device.read_byte(), 0x51);
    assert_eq!(device.access(0x510, 2, Some(selector)), Some(0));
    for byte in expected {
        assert_eq!(device.access(0x511, 1, Some(kani::any())), Some(0));
        assert_eq!(device.access(0x511, 1, None), Some(u32::from(byte)));
    }
    assert_eq!(device.access(0x510, 2, Some(selector)), Some(0));
    assert_eq!(device.read_byte(), expected[0]);
}

#[kani::proof]
fn unsupported_accesses_preserve_the_fifo() {
    let port = kani::any();
    let width = kani::any();
    let output = kani::any();
    kani::assume(!matches!(
        (port, width, output),
        (0x510, 2, Some(_)) | (0x511, 1, _)
    ));
    let mut device = FwCfg::test_device();
    assert_eq!(device.read_byte(), 0x51);
    assert_eq!(device.access(port, width, output), None);
    assert_eq!(device.read_byte(), 0x45);
}

#[kani::proof]
#[kani::unwind(7)]
fn rep_advances_only_for_successful_stores() {
    let count: u64 = kani::any_where(|count| *count <= 5);
    let limit: u64 = kani::any_where(|limit| *limit <= 4);
    let backwards: bool = kani::any();
    let reject_by_bounds: bool = kani::any();
    let first = if backwards { 3u64 } else { 0 };
    let mut device = FwCfg::test_device();
    let mut ram = [0x55; 4];
    let mut rep = RepInput {
        address: first,
        remaining: count,
    };
    let result = rep.write_chunk(&mut device, &mut ram, backwards, |_, address| {
        let step = if backwards {
            first.wrapping_sub(address)
        } else {
            address
        };
        if step < limit {
            Some(address as usize)
        } else {
            reject_by_bounds.then_some(4)
        }
    });
    let done = count.min(limit);
    assert_eq!(result, (count == done).then_some(true));
    assert_eq!(rep.remaining, count - done);
    let expected_address = if backwards {
        first.wrapping_sub(done)
    } else {
        done
    };
    assert_eq!(rep.address, expected_address);
    for (index, actual) in ram.iter().enumerate() {
        let step = if backwards { 3 - index } else { index };
        assert_eq!(
            *actual,
            if step < done as usize {
                b"QEMU"[step]
            } else {
                0x55
            }
        );
    }
    assert_eq!(
        device.read_byte(),
        b"QEMU".get(done as usize).copied().unwrap_or(0)
    );
}
