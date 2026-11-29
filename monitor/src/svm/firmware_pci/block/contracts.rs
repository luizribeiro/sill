use super::*;

#[cfg(test)]
#[test]
fn exposes_the_block_function_only_at_its_opted_in_pci_address() {
    let mut config = super::super::PciConfig::new(true);
    config.access(0xcf8, 4, Some(SELECT));
    assert_eq!(config.access(0xcfc, 4, None), Some(u32::MAX));
    config.enable_block();
    assert_eq!(config.access(0xcfc, 4, None), Some(0x1042_1af4));
    assert_eq!(config.access(0xcfe, 2, None), Some(0x1042));
    for invalid in [
        SELECT | 1,
        SELECT | 0x100,
        SELECT | 0x10000,
        SELECT | 0x1000000,
    ] {
        config.access(0xcf8, 4, Some(invalid));
        assert_eq!(config.access(0xcfc, 4, None), Some(u32::MAX));
    }
}

#[cfg(test)]
#[test]
fn exposes_a_read_only_capability_list_and_gateable_memory_bar() {
    let mut config = BlockConfig::default();
    let all = u32::MAX;
    assert_eq!(config.access(0, all, Some(0)), 0x1042_1af4);
    assert_eq!(config.access(0x2c, all, Some(0)), 0x1042_1af4);
    assert_eq!(config.access(0x34, all, Some(0)), 0x40);
    for (address, next, size, kind, offset, length) in [
        (0x40, 0x50, 16, 1, COMMON, COMMON_BYTES),
        (0x50, 0x64, 20, 2, NOTIFY, NOTIFY_STRIDE),
        (0x64, 0x74, 16, 3, ISR, 1),
        (0x74, 0x84, 16, 4, DEVICE, DEVICE_BYTES),
    ] {
        assert_eq!(
            config.access(address, all, Some(0)).to_le_bytes(),
            [9, next, size, kind],
        );
        assert_eq!(config.access(address + 4, all, None), 0);
        assert_eq!(config.access(address + 8, all, None), offset);
        assert_eq!(config.access(address + 12, all, None), length);
    }
    assert_eq!(config.access(0x60, all, None), NOTIFY_STRIDE);
    assert_eq!(config.access(0x84, all, Some(0)), header(0, 20, 5));
    assert_eq!(config.indirect_offset(4), None);
    config.access(0x90, all, Some(4));
    config.access(0x8c, all, Some(DEVICE));
    assert_eq!(config.indirect_offset(4), Some(DEVICE));
    assert_eq!(config.indirect_offset(2), None);
    config.access(0x8c, all, Some(ISR));
    assert_eq!(config.indirect_offset(4), None);
    config.access(0x88, all, Some(1));
    config.access(0x90, all, Some(1));
    assert_eq!(config.indirect_offset(1), None);

    assert_eq!(config.access(0x10, all, Some(all)), 0xffff_f000);
    assert_eq!(config.access(4, all, Some(6)), 0x0010_0006);
    assert!(!config.dma_enabled());
    let base = u64::from(APERTURE_START);
    config.access(0x10, all, Some(APERTURE_START));
    assert!(config.dma_enabled());
    assert_eq!(config.mmio_offset(base - 1, 1), None);
    assert_eq!(config.mmio_offset(base + 4092, 4), Some(4092));
    assert_eq!(config.mmio_offset(base + 4093, 4), None);

    config.access(4, 0xff, Some(MEMORY));
    assert_eq!(config.mmio_offset(base, 1), Some(0));
    assert!(!config.dma_enabled());
    config.access(4, 0xff, Some(BUS_MASTER));
    assert_eq!(config.mmio_offset(base, 1), None);
    assert!(!config.dma_enabled());
}

#[cfg(kani)]
#[kani::proof]
fn mmio_and_dma_use_only_the_admitted_emulated_bar() {
    let bar: u32 = kani::any();
    let command: u32 = kani::any();
    let guest = kani::any();
    let width = kani::any();
    let mut config = BlockConfig::default();
    config.access(0x10, u32::MAX, Some(bar));
    config.access(4, u32::MAX, Some(command));
    let base = u64::from(bar & 0xffff_f000);
    let admitted = (0x8000_0000..0xf000_0000).contains(&base);
    assert_eq!(config.dma_enabled(), admitted && command & 6 == 6);
    let decoded = config.mmio_offset(guest, width);
    let expected = admitted
        && command & 2 == 2
        && matches!(width, 1 | 2 | 4)
        && guest >= base
        && guest <= base + 4096 - u64::from(width);
    assert_eq!(decoded.is_some(), expected);
    if let Some(offset) = decoded {
        assert_eq!(base + u64::from(offset), guest);
    }
}

#[cfg(kani)]
#[kani::proof]
fn indirect_access_is_confined_to_a_declared_device_region() {
    let bar: u8 = kani::any();
    let offset: u32 = kani::any();
    let length: u32 = kani::any();
    let width: u8 = kani::any();
    let mut cfg = BlockConfig::default();
    cfg.access(0x88, u32::MAX, Some(u32::from(bar)));
    cfg.access(0x8c, u32::MAX, Some(offset));
    cfg.access(0x90, u32::MAX, Some(length));
    let admitted = match width {
        1 | 2 | 4 if bar == 0 && length == u32::from(width) => {
            let end = u64::from(offset) + u64::from(width);
            offset % length == 0
                && (end <= 0x38
                    || (offset >= 0x100 && end <= 0x104)
                    || (offset == 0x200 && end <= 0x201)
                    || (offset >= 0x300 && end <= 0x340))
        }
        _ => false,
    };
    assert_eq!(cfg.indirect_offset(width), admitted.then_some(offset));
}
