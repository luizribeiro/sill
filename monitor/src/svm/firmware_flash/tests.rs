use super::*;

#[test]
fn matches_the_stock_ovmf_flash_detection_sequence() {
    let mut array = [0xff; SECTOR_BYTES];
    array[16] = 0x8d;
    let mut flash = Flash::new(&mut array).unwrap();

    assert_eq!(flash.read(16), Some(0x8d));
    assert_eq!(flash.write(16, 0x50), Some(()));
    assert!(flash.array_visible());
    assert_eq!(flash.read(16), Some(0x8d));
    assert_eq!(flash.write(16, 0x70), Some(()));
    assert!(!flash.array_visible());
    assert_eq!(flash.read(16), Some(0));

    for value in [0x10, 0x8d, 0x70] {
        assert_eq!(flash.write(16, value), Some(()));
    }
    assert_eq!(flash.read(16), Some(READY));
    assert_eq!(flash.write(16, 0xff), Some(()));
    assert!(flash.array_visible());
    assert_eq!(flash.read(16), Some(0x8d));
}

#[test]
fn describes_the_actual_variable_bank_erase_geometry() {
    let mut array = [0xff; 132 * SECTOR_BYTES];
    let len = array.len();
    let mut flash = Flash::new(&mut array).unwrap();
    assert_eq!(flash.read(len), None);
    assert_eq!(flash.write(len, 0x98), None);
    assert_eq!(flash.read(0x10), Some(0xff));
    assert_eq!(flash.write(0x55, 0x98), Some(()));
    assert!(!flash.array_visible());
    let info: [u8; 4] = core::array::from_fn(|index| flash.read(0x10 + index).unwrap());
    assert_eq!(info, *b"QRY\x01");
    let erase: [u8; 5] = core::array::from_fn(|index| flash.read(0x2c + index).unwrap());
    assert_eq!(erase, [1, 131, 0, 16, 0]);
    assert_eq!(flash.read(0x27), Some(14));
    assert_eq!(flash.write(0x55, 0xff), Some(()));
    assert_eq!(flash.read(0x10), Some(0xff));

    assert!(Flash::new(&mut []).is_none());
    assert!(Flash::new(&mut array[..SECTOR_BYTES - 1]).is_none());
}

#[test]
fn programs_only_zeroes_and_reports_illegal_set_bits() {
    let mut array = [0xff; SECTOR_BYTES];
    let mut flash = Flash::new(&mut array).unwrap();
    for (command, data, status) in [(0x10, 0x55, READY), (0x40, 0xcc, READY | PROGRAM_ERROR)] {
        assert_eq!(flash.write(12, command), Some(()));
        assert_eq!(flash.write(12, data), Some(()));
        assert_eq!(flash.read(0), Some(status));
    }
    assert_eq!(flash.write(0, 0x50), Some(()));
    assert_eq!(flash.read(12), Some(0x44));
    assert_eq!(flash.read(13), Some(0xff));
    assert_eq!(flash.write(12, 0x10), Some(()));
    assert_eq!(flash.write(13, 0), Some(()));
    assert_eq!(flash.read(13), Some(READY | PROGRAM_ERROR));
    assert_eq!(flash.write(0, 0xff), Some(()));
    assert_eq!(flash.read(13), Some(0xff));
}

#[test]
fn erases_only_the_prepared_sector_after_matching_confirmation() {
    let mut array = [0x44; SECTOR_BYTES * 2];
    let mut flash = Flash::new(&mut array).unwrap();
    assert_eq!(flash.write(1, 0x20), Some(()));
    assert_eq!(flash.write(SECTOR_BYTES, 0xd0), Some(()));
    assert_eq!(flash.read(0), Some(READY | ERASE_ERROR));
    assert_eq!(flash.write(0, 0x50), Some(()));
    assert!(flash.array.iter().all(|byte| *byte == 0x44));

    assert_eq!(flash.write(SECTOR_BYTES + 4, 0x20), Some(()));
    assert!(flash.array.iter().all(|byte| *byte == 0x44));
    assert_eq!(flash.write(SECTOR_BYTES + 8, 0xd0), Some(()));
    assert_eq!(flash.read(0), Some(READY));
    assert_eq!(flash.write(0, 0xff), Some(()));
    assert!(flash.array[..SECTOR_BYTES].iter().all(|byte| *byte == 0x44));
    assert!(flash.array[SECTOR_BYTES..].iter().all(|byte| *byte == 0xff));
}
