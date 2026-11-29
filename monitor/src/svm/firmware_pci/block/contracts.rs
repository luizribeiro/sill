use super::*;

#[cfg(test)]
#[test]
fn exposes_a_gateable_memory_bar() {
    let mut config = BlockConfig::default();
    let all = u32::MAX;
    assert_eq!(config.access(0, all, Some(0)), 0x1042_1af4);
    assert_eq!(config.access(0x2c, all, Some(0)), 0x1042_1af4);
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
