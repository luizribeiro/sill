use super::PciConfig;

#[kani::proof]
fn unsupported_selections_return_absent_device_at_every_data_width() {
    let address: u32 = kani::any();
    let [register, device_function, bus, control] = address.to_le_bytes();
    kani::assume(
        register % 4 != 0 || !matches!(device_function, 0 | 0xb) || bus != 0 || control != 0x80,
    );
    let (port, width, absent) = kani::any_where(|(port, width, absent)| {
        matches!(
            (*port, *width, *absent),
            (0xcfc..=0xcff, 1, 0xff) | (0xcfc | 0xcfe, 2, 0xffff) | (0xcfc, 4, u32::MAX)
        )
    });
    let mut pci = PciConfig::default();
    pci.access(0xcf8, 4, Some(address));
    assert_eq!(pci.access(port, width, None), Some(absent));
}

#[kani::proof]
fn malformed_accesses_cannot_read_or_modify_configuration() {
    let address = kani::any();
    let port = kani::any();
    let width = kani::any();
    kani::assume(!matches!(
        (port, width),
        (0xcf8, 4) | (0xcfc..=0xcff, 1) | (0xcfc | 0xcfe, 2) | (0xcfc, 4)
    ));
    let mut pci = PciConfig::default();
    pci.access(0xcf8, 4, Some(address));
    assert_eq!(pci.access(port, width, None), None);
    assert_eq!(pci.access(port, width, Some(kani::any())), None);
    assert_eq!(pci.access(0xcf8, 4, None), Some(address));
}
