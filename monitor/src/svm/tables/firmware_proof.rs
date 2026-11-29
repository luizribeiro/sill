use super::FirmwareRom;

#[kani::proof]
fn firmware_rom_admission_and_leaf_permissions() {
    let base: usize = kani::any();
    let size: usize = kani::any();
    let guest: usize = kani::any();
    let byte_address: usize = kani::any();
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
        assert_eq!(
            rom.contains_high_code_byte(byte_address),
            (high_end - size..high_end).contains(&byte_address)
        );
        if let Some(distance) = distance {
            let entry = entry.unwrap();
            assert_eq!(entry & 4095, 5);
            assert_eq!(entry as usize & !4095, base + size - distance);
            assert!(entry as usize & !4095 < 0x8000000);
        }
    }
}

#[kani::proof]
fn firmware_variable_window_excludes_rom_and_guest_ram_backing() {
    let code_host: usize = kani::any();
    let code_size: usize = kani::any();
    let Some(rom) = FirmwareRom::new(code_host, code_size) else {
        return;
    };
    let vars_host: usize = kani::any();
    let vars_size: usize = kani::any();
    let address: usize = kani::any();
    let window = rom.variable_window(vars_host, vars_size);
    let vars_end = vars_host as u128 + vars_size as u128;
    let code_end = code_host as u128 + code_size as u128;
    assert_eq!(
        window.is_some(),
        vars_size > 0
            && vars_size % 4096 == 0
            && vars_host >= 4096
            && vars_host % 4096 == 0
            && vars_size as u128 + code_size as u128 <= 0x400000
            && vars_end <= 0x0800_0000
            && (vars_end <= code_host as u128 || vars_host as u128 >= code_end)
    );
    if let Some(window) = window {
        assert_eq!(window.host(), vars_host);
        assert_eq!(window.bytes(), vars_size);
        assert_eq!(window.guest() + window.bytes() + code_size, 0x1_0000_0000);
        if let Some(offset) = window.offset(address) {
            assert!(offset < vars_size);
            assert_eq!(window.guest() + offset, address);
            assert!(!rom.contains(address));
        }
    }
}
