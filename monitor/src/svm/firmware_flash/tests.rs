use super::*;

#[test]
fn switches_between_independent_array_and_status_reads() {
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
