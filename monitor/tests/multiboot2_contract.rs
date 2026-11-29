#[path = "../src/boot_verification/acpi_reclaim.rs"]
mod acpi_reclaim;
#[path = "../src/multiboot2.rs"]
mod multiboot2;
#[path = "../src/multiboot_mmap.rs"]
mod multiboot_mmap;

use multiboot_mmap::{Region, regions};
use multiboot2::{BootInfo, Error};

fn tag(kind: u32, payload: &[u8]) -> Vec<u8> {
    let mut bytes = kind.to_le_bytes().to_vec();
    bytes.extend_from_slice(&((8 + payload.len()) as u32).to_le_bytes());
    bytes.extend_from_slice(payload);
    bytes.resize(bytes.len().next_multiple_of(8), 0);
    bytes
}

fn boot(tags: &[Vec<u8>], end: bool) -> Vec<u8> {
    let mut bytes = vec![0; 8];
    for tag in tags {
        bytes.extend_from_slice(tag);
    }
    if end {
        bytes.extend(tag(0, &[]));
    }
    let length = bytes.len() as u32;
    bytes[..4].copy_from_slice(&length.to_le_bytes());
    bytes
}

#[test]
fn selects_new_rsdp_and_converts_the_map_for_existing_checks() {
    let mut map = vec![0; 8 + 32];
    map[..4].copy_from_slice(&32u32.to_le_bytes());
    map[8..16].copy_from_slice(&0x1000u64.to_le_bytes());
    map[16..24].copy_from_slice(&0x2000u64.to_le_bytes());
    map[24..28].copy_from_slice(&3u32.to_le_bytes());
    let bytes = boot(
        &[
            tag(14, b"old"),
            tag(1, b"sill.boot.ivrs\0"),
            tag(6, &map),
            tag(15, b"new"),
        ],
        true,
    );
    let info = BootInfo::parse(&bytes).unwrap();
    assert_eq!(multiboot2::MAGIC, 0x36d76289);
    assert_eq!(info.span(0x1000), 0x1000..0x1000 + bytes.len() as u64);
    assert_eq!(info.command(), b"sill.boot.ivrs");
    assert_eq!(info.rsdp, Some(b"new".as_slice()));
    let mut staging = [0; 24];
    assert_eq!(
        regions(info.memory_map(&mut staging).unwrap()).next(),
        Some(Ok(Region {
            start: 0x1000,
            end: 0x3000,
            kind: 3,
        }))
    );
    assert_eq!(info.memory_map(&mut staging[..23]), Err(Error::MemoryMap));
}

#[test]
fn rejects_missing_or_ambiguous_tags_and_any_modules() {
    let command = tag(1, b"\0");
    let map = tag(6, &[]);
    assert_eq!(
        BootInfo::parse(&boot(&[command.clone()], true)).err(),
        Some(Error::MissingTag)
    );
    assert_eq!(
        BootInfo::parse(&boot(&[command.clone(), map.clone()], false)).err(),
        Some(Error::Tag)
    );
    for kind in [1, 6, 14, 15] {
        let bytes = boot(
            &[command.clone(), map.clone(), tag(kind, &[]), tag(kind, &[])],
            true,
        );
        assert_eq!(BootInfo::parse(&bytes).err(), Some(Error::DuplicateTag));
    }
    for (kind, error) in [(3, Error::Module), (18, Error::BootServices)] {
        let bytes = boot(&[command.clone(), map.clone(), tag(kind, &[])], true);
        assert_eq!(BootInfo::parse(&bytes).err(), Some(error));
    }
}

#[test]
fn rejects_invalid_info_and_tag_extents_leftovers_and_commands() {
    let bytes = boot(&[tag(1, b"command\0"), tag(6, &[])], true);
    for length in 0..bytes.len() {
        assert_eq!(BootInfo::parse(&bytes[..length]).err(), Some(Error::Info));
    }
    for size in [0u32, 1, 7, u32::MAX] {
        let mut broken = bytes.clone();
        broken[12..16].copy_from_slice(&size.to_le_bytes());
        assert_eq!(BootInfo::parse(&broken).err(), Some(Error::Tag));
    }
    let bytes = boot(&[tag(0, &[]), tag(1, b"\0"), tag(6, &[])], true);
    assert_eq!(BootInfo::parse(&bytes).err(), Some(Error::Tag));
    for text in [b"broken".as_slice(), b"a\0b\0", b""] {
        let bytes = boot(&[tag(1, text), tag(6, &[])], true);
        assert_eq!(BootInfo::parse(&bytes).err(), Some(Error::Command));
    }
}

fn map(entries: &[(u64, u64, u32)]) -> Vec<u8> {
    let mut map = Vec::new();
    for (start, length, kind) in entries {
        map.extend(20u32.to_le_bytes());
        map.extend(start.to_le_bytes());
        map.extend(length.to_le_bytes());
        map.extend(kind.to_le_bytes());
    }
    map
}

#[test]
fn only_admits_bounded_disjoint_acpi_reclaim_memory() {
    use acpi_reclaim::{Error::*, MAX_RANGES, admitted};

    let mut ranges = core::array::from_fn(|_| 0..0);
    let valid = [
        (0x3000, 0x1000, 3),
        (0x1000, 0x2000, 3),
        (0x4000, 0x2000, 4),
    ];
    assert_eq!(
        admitted(&map(&valid), &mut ranges),
        Ok(&[0x1000..0x3000, 0x3000..0x4000][..])
    );
    for (entries, error) in [
        (vec![(0x1000, 0x1000, 2)], Missing),
        (vec![(0x1000, 0x1000, 4)], Missing),
        (vec![(1, 0, 3)], Span),
        (vec![(0, 1, 3)], Span),
        (vec![(1 << 30, 1, 3)], Span),
        (vec![(u64::MAX, 2, 3)], Map),
        (vec![(1, 257 * 1024, 3)], Size),
        (vec![(0x1000, 0x2000, 3), (0x2000, 0x2000, 3)], Overlap),
        (vec![(0x1000, 0x2000, 3), (0x2000, 0x2000, 1)], Overlap),
        (vec![(0x1000, 0x2000, 3), (0x2000, 0x2000, 4)], Overlap),
        (
            (1..=MAX_RANGES as u64 + 1)
                .map(|address| (address, 1, 3))
                .collect(),
            Count,
        ),
    ] {
        assert_eq!(admitted(&map(&entries), &mut ranges), Err(error));
    }
}
