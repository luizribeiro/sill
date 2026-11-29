use super::FirmwareRom;

#[kani::proof]
fn firmware_rom_admission_and_leaf_permissions() {
    let base: usize = kani::any();
    let size: usize = kani::any();
    let guest: usize = kani::any();
    kani::assume(guest & 4095 == 0);

    let rom = FirmwareRom::new(base, size);
    let admitted = base != 0
        && base & 4095 == 0
        && size != 0
        && size <= 0x400000
        && size & 4095 == 0
        && base as u128 + size as u128 <= 0x8000000;
    assert_eq!(rom.is_some(), admitted);

    if let Some(rom) = rom {
        let high_end = 0x1_0000_0000usize;
        let low_end = 0x100000usize;
        let distance = if guest < high_end && guest >= high_end - size {
            Some(high_end - guest)
        } else if guest < low_end && guest >= low_end - size.min(0x20000) {
            Some(low_end - guest)
        } else {
            None
        };
        let entry = rom.page(guest);
        assert_eq!(entry.is_some(), distance.is_some());
        if let Some(distance) = distance {
            let entry = entry.unwrap();
            assert_eq!(entry & 4095, 5);
            assert_eq!(entry as usize & !4095, base + size - distance);
            assert!(entry as usize & !4095 < 0x8000000);
        }
    }
}
