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
