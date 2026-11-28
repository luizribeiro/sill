#[path = "../src/boot_ram.rs"]
mod boot_ram;
#[path = "../src/multiboot_mmap.rs"]
mod multiboot_mmap;

use boot_ram::{RamError, check_usable_ram};
use multiboot_mmap::{MapError, Region, regions};

fn entry(start: u64, length: u64, kind: u32, extension: &[u8]) -> Vec<u8> {
    let mut bytes = (20 + extension.len() as u32).to_le_bytes().to_vec();
    bytes.extend(start.to_le_bytes());
    bytes.extend(length.to_le_bytes());
    bytes.extend(kind.to_le_bytes());
    bytes.extend_from_slice(extension);
    bytes
}

#[test]
fn reads_standard_and_extended_entries_at_unaligned_offsets() {
    let mut bytes = vec![0xff];
    bytes.extend(entry(0x1_0000_0000, 0x40_0000, 1, &[0x42; 5]));
    bytes.extend(entry(0xf0000, 0x10000, 99, &[]));
    let regions: Vec<_> = regions(&bytes[1..])
        .map(|entry| entry.map(|Region { start, end, kind }| (start, end, kind)))
        .collect::<Result<_, _>>()
        .unwrap();
    let expected = [(0x1_0000_0000, 0x1_0040_0000, 1), (0xf0000, 0x100000, 99)];
    assert_eq!(regions, expected);
}

#[test]
fn rejects_invalid_sizes_and_stops_on_trailing_corruption() {
    assert_eq!(regions(&[]).next(), Some(Err(MapError::TruncatedSize)));
    let mut bytes = entry(0, 0x9fc00, 1, &[]);
    bytes.extend([0xff; 3]);
    let mut map = regions(&bytes);
    assert!(map.next().unwrap().is_ok());
    assert_eq!(map.collect::<Vec<_>>(), [Err(MapError::TruncatedSize)]);
    bytes[..4].copy_from_slice(&19u32.to_le_bytes());
    assert_eq!(regions(&bytes).next(), Some(Err(MapError::ShortEntry)));
    for size in [24, u32::MAX] {
        bytes[..4].copy_from_slice(&size.to_le_bytes());
        assert_eq!(regions(&bytes).next(), Some(Err(MapError::TruncatedEntry)));
    }
}

#[test]
fn checks_extent_end_without_changing_empty_or_reserved_regions() {
    let start = u64::MAX;
    let mut bytes = entry(start, 0, 5, &[]);
    let region = regions(&bytes).next().unwrap().unwrap();
    assert_eq!((region.start, region.end, region.kind), (start, start, 5));
    bytes[12] = 1;
    assert_eq!(regions(&bytes).next(), Some(Err(MapError::ExtentOverflow)));
}

#[test]
fn accepts_unsorted_adjacent_ram_and_finds_unreported_gaps() {
    let mut map = entry(0x200000, 0x200000, 1, &[]);
    map.extend(entry(0x100000, 0x100000, 1, &[]));
    map.extend(entry(0x400000, 0x100000, 2, &[]));
    assert_eq!(check_usable_ram(&map, 0x100000..0x400000), Ok(()));
    map[24 + 12..24 + 20].copy_from_slice(&0x80000u64.to_le_bytes());
    assert_eq!(
        check_usable_ram(&map, 0x100000..0x400000),
        Err(RamError::MissingRam(0x180000))
    );
}

#[test]
fn blocks_reserved_overlap_even_inside_reported_ram() {
    let mut map = entry(0x100000, 0x300000, 1, &[]);
    map.extend(entry(0x200000, 0, 99, &[]));
    assert_eq!(check_usable_ram(&map, 0x100000..0x400000), Ok(()));
    map.extend(entry(0x300000, 0x1000, 99, &[]));
    assert_eq!(
        check_usable_ram(&map, 0x100000..0x400000),
        Err(RamError::FirmwareReserved(0x300000))
    );
}

#[test]
fn checks_past_an_entry_that_already_covers_the_full_range() {
    let mut map = entry(0x100000, 0x300000, 1, &[]);
    map.extend([1, 0]);
    assert_eq!(
        check_usable_ram(&map, 0x100000..0x400000),
        Err(RamError::MalformedMap(MapError::TruncatedSize))
    );
    assert_eq!(
        check_usable_ram(&map, 0x100000..0x100000),
        Err(RamError::InvalidRange)
    );
}
