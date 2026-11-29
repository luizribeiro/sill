use super::PciConfig;

#[kani::proof]
fn unsupported_selections_return_absent_device_at_every_data_width() {
    let address: u32 = kani::any();
    let isa_serial: bool = kani::any();
    let block: bool = kani::any();
    let [register, device_function, bus, control] = address.to_le_bytes();
    let supported = matches!(device_function, 0 | 0xb)
        || (isa_serial && device_function == 8)
        || (block && device_function == 0x10);
    kani::assume(register % 4 != 0 || !supported || bus != 0 || control != 0x80);
    let (port, width, absent) = kani::any_where(|(port, width, absent)| {
        matches!(
            (*port, *width, *absent),
            (0xcfc..=0xcff, 1, 0xff) | (0xcfc | 0xcfe, 2, 0xffff) | (0xcfc, 4, u32::MAX)
        )
    });
    let mut pci = PciConfig::new(isa_serial);
    if block {
        pci.enable_block();
    }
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

#[kani::proof]
fn pm_base_writes_merge_only_the_selected_lanes() {
    let prior: u16 = kani::any();
    let value: u32 = kani::any();
    let (port, width): (u16, u8) = kani::any_where(|access| {
        matches!(access, (0xcfc..=0xcff, 1) | (0xcfc | 0xcfe, 2) | (0xcfc, 4))
    });
    let mut pci = PciConfig::default();
    pci.access(0xcf8, 4, Some(0x8000_0b80));
    pci.access(0xcfc, 1, Some(1));
    pci.access(0xcf8, 4, Some(0x8000_0b40));
    pci.access(0xcfc, 4, Some(u32::from(prior)));
    pci.access(port, width, Some(value));

    let offset = usize::from(port - 0xcfc);
    let count = usize::from(width);
    let mut bytes = u32::from(prior).to_le_bytes();
    bytes[offset..offset + count].copy_from_slice(&value.to_le_bytes()[..count]);
    let base = u32::from_le_bytes(bytes) & 0xffc0;
    assert_eq!(pci.access(0xcfc, 4, None), Some(base | 1));
    assert_eq!(pci.pm_timer_port(), (base == 0xb000).then_some(0xb008));
}

#[kani::proof]
fn unsupported_pci_writes_cannot_move_or_disable_the_pm_timer() {
    let address: u32 = kani::any();
    kani::assume(!matches!(address, 0x8000_0b40 | 0x8000_0b80));
    let port = kani::any();
    let width = kani::any();
    kani::assume(port != 0xcf8);
    let mut pci = PciConfig::default();
    pci.access(0xcf8, 4, Some(0x8000_0b40));
    pci.access(0xcfc, 4, Some(0xb000));
    pci.access(0xcf8, 4, Some(0x8000_0b80));
    pci.access(0xcfc, 1, Some(1));
    pci.access(0xcf8, 4, Some(address));
    pci.access(port, width, Some(kani::any()));
    assert_eq!(pci.pm_timer_port(), Some(0xb008));
}
