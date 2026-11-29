use super::*;

#[kani::proof]
fn programming_changes_only_the_selected_byte_and_never_sets_a_bit() {
    let selected: usize = kani::any_where(|offset| *offset < SECTOR_BYTES);
    let observed: usize = kani::any_where(|offset| *offset < SECTOR_BYTES);
    let prior: u8 = kani::any();
    let data: u8 = kani::any();
    let mut array = [0xff; SECTOR_BYTES];
    array[selected] = prior;
    let mut flash = Flash::new(&mut array).unwrap();

    assert_eq!(flash.write(selected, 0x10), Some(()));
    assert_eq!(flash.array[selected], prior);
    assert_eq!(flash.write(selected, data), Some(()));
    let status = if data & !prior == 0 {
        READY
    } else {
        READY | PROGRAM_ERROR
    };
    assert_eq!(flash.read(observed), Some(status));
    assert_eq!(flash.write(selected, 0xff), Some(()));
    assert_eq!(
        flash.read(observed),
        Some(if selected == observed {
            prior & data
        } else {
            0xff
        })
    );
}

#[kani::proof]
fn erase_sector_span_stays_within_the_accepted_geometry() {
    let last_sector: u16 = kani::any();
    let bytes = (usize::from(last_sector) + 1) * SECTOR_BYTES;
    let offset: usize = kani::any_where(|offset| *offset < bytes);
    let span = sector_span(offset);
    assert!(span.start.is_multiple_of(SECTOR_BYTES));
    assert_eq!(span.end - span.start, SECTOR_BYTES);
    assert!(span.contains(&offset));
    assert!(span.end <= bytes);
}
