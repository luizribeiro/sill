use super::{FirmwareMemory, Region};

#[kani::proof]
#[kani::unwind(6)]
fn checked_reads_stay_in_one_borrowed_region() {
    let left: [u8; 8] = kani::any();
    let right: [u8; 8] = kani::any();
    let gap: u8 = kani::any_where(|gap: &u8| *gap <= 8);
    let starts = [8, 16 + u64::from(gap)];
    let regions = [
        Region {
            address: starts[0],
            bytes: &left,
        },
        Region {
            address: starts[1],
            bytes: &right,
        },
    ];
    let memory = FirmwareMemory::new(&regions).unwrap();
    let start = u64::from(kani::any::<u8>());
    let length = usize::from(kani::any::<u8>());
    let contains =
        |index: usize| start >= starts[index] && start + length as u64 <= starts[index] + 8;
    let result = memory.read(start, length);
    assert_eq!(result.is_ok(), length != 0 && (contains(0) || contains(1)));
    if let Ok(bytes) = result {
        let index = usize::from(!contains(0));
        let source = regions[index].bytes;
        let offset = (start - starts[index]) as usize;
        assert!(core::ptr::eq(bytes, &source[offset..offset + length]));
    }
}

#[kani::proof]
fn checked_regions_reject_an_unrepresentable_exclusive_end() {
    let bytes: [u8; 8] = kani::any();
    let address: u64 = kani::any();
    let regions = [Region {
        address,
        bytes: &bytes,
    }];
    assert_eq!(
        FirmwareMemory::new(&regions).is_ok(),
        address != 0 && address <= u64::MAX - 8
    );
}
