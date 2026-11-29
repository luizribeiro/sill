use super::FwCfg;

#[kani::proof]
#[kani::unwind(7)]
fn selector_resets_the_fifo_and_only_fixed_items_supply_bytes() {
    let selector: u32 = kani::any();
    let value = selector as u16 & 0xbfff;
    let expected = match value {
        0 => [0x51, 0x45, 0x4d, 0x55, 0, 0],
        1 => [1, 0, 0, 0, 0, 0],
        _ => [0; 6],
    };
    let mut device = FwCfg::default();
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
    let mut device = FwCfg::default();
    assert_eq!(device.read_byte(), 0x51);
    assert_eq!(device.access(port, width, output), None);
    assert_eq!(device.read_byte(), 0x45);
}
