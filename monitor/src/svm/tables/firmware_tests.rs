use super::{FirmwareRom, FirmwareTables, NestedTables, PAGE_SIZE};
use crate::{
    Aligned,
    memory::{GUEST_BASE, GuestRam},
};

#[test]
fn firmware_rom_requires_aligned_exclusive_monitor_backing() {
    for (base, size) in [
        (0, PAGE_SIZE),
        (0x1001, PAGE_SIZE),
        (0x1000, 0),
        (0x1000, PAGE_SIZE + 1),
        (0x1000, (4 << 20) + PAGE_SIZE),
        (GUEST_BASE - PAGE_SIZE, PAGE_SIZE * 2),
        (usize::MAX - PAGE_SIZE + 1, PAGE_SIZE),
    ] {
        assert!(FirmwareRom::new(base, size).is_none());
    }
    assert!(FirmwareRom::new(GUEST_BASE - PAGE_SIZE, PAGE_SIZE).is_some());
}

#[test]
fn installed_pages_protect_both_rom_addresses_without_mapping_gaps() {
    let host = 0x20_0000;
    let ram = GuestRam { base: GUEST_BASE };
    for size in [PAGE_SIZE, 128 << 10, 3_653_632, 4 << 20] {
        let rom = FirmwareRom::new(host, size).unwrap();
        let mut nested = NestedTables::zero();
        nested.pd[1] = 0x8020_0087;
        nested.pdpt[0] = 0x1007;
        let mut tables = Aligned(FirmwareTables::zero());
        let tables = &mut tables.0;
        tables.install(&mut nested, ram, rom);

        assert_eq!(nested.pd[0], tables.low.as_ptr() as u64 | 7);
        assert_eq!(nested.pd[1], 0x8020_0087);
        assert_eq!(nested.pdpt[0], 0x1007);
        assert_eq!(nested.pdpt[1..3], [0, 0]);
        assert_eq!(nested.pdpt[3], tables.high_directory.as_ptr() as u64 | 7);
        assert!(tables.high_directory[..510].iter().all(|entry| *entry == 0));

        let legacy_pages = size.min(128 << 10) / PAGE_SIZE;
        for (index, &entry) in tables.low.iter().enumerate() {
            let gpa = index * PAGE_SIZE;
            let expected = if (256 - legacy_pages..256).contains(&index) {
                (host + size - (0x100000 - gpa)) as u64 | 5
            } else {
                (ram.base + gpa) as u64 | 7
            };
            assert_eq!(entry, expected);
        }
        let high_pages = size / PAGE_SIZE;
        for (index, &entry) in tables.high.iter().flatten().enumerate() {
            let expected = if index < 1024 - high_pages {
                0
            } else {
                (host + (index - (1024 - high_pages)) * PAGE_SIZE) as u64 | 5
            };
            assert_eq!(entry, expected);
        }
        assert_eq!(tables.high_directory[510] != 0, high_pages > 512);
        assert_eq!(
            tables.high_directory[511],
            tables.high[1].as_ptr() as u64 | 7
        );
        assert!(
            tables.high_directory[510] == 0
                || tables.high_directory[510] == tables.high[0].as_ptr() as u64 | 7
        );
    }
}

#[test]
fn variable_array_visibility_preserves_code_and_legacy_aliases() {
    let host = 0x20_0000;
    let code = FirmwareRom::new(host, (2 << 20) - PAGE_SIZE).unwrap();
    let var_host = 0x40_0000;
    let window = code.variable_window(var_host, 2 * PAGE_SIZE).unwrap();
    assert_eq!(window.guest(), 0xffdf_f000);
    assert_eq!(window.offset(window.guest() - 1), None);
    assert_eq!(window.offset(window.guest()), Some(0));
    assert_eq!(window.offset(window.guest() + window.bytes()), None);

    let mut root = NestedTables::zero();
    let mut tables = Aligned(FirmwareTables::zero());
    tables
        .0
        .install(&mut root, GuestRam { base: GUEST_BASE }, code);
    let low = tables.0.low;
    let high = tables.0.high;
    let directory = tables.0.high_directory;
    tables.0.set_variable_pages(window, true);
    assert_eq!(tables.0.low, low);
    assert_eq!(tables.0.high[0][..511], high[0][..511]);
    assert_eq!(tables.0.high[1][1..], high[1][1..]);
    assert_eq!(tables.0.high[0][511], (1 << 63) | var_host as u64 | 5);
    assert_eq!(
        tables.0.high[1][0],
        (1 << 63) | (var_host + PAGE_SIZE) as u64 | 5
    );
    assert_ne!(tables.0.high_directory[510], 0);

    tables.0.set_variable_pages(window, false);
    assert_eq!(tables.0.low, low);
    assert_eq!(tables.0.high, high);
    assert_eq!(tables.0.high_directory, directory);
}
