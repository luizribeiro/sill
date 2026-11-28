#[path = "../src/svm/demand/classifier.rs"]
mod classifier;
#[allow(dead_code)]
#[path = "../src/memory.rs"]
mod memory;
#[path = "../src/svm/demand/ranges.rs"]
mod ranges;

use classifier::{FaultPage, NESTED_PAGE_FAULT, Stage, classify};
use memory::{GUEST_SIZE, GuestRole};

fn fault(info: u64, gpa: u64) -> Option<FaultPage> {
    classify(GuestRole::Application, NESTED_PAGE_FAULT, info, gpa)
}

#[test]
fn accepts_normal_final_accesses_and_guest_page_table_walks() {
    for access in [0, 2, 4, 6, 16, 20] {
        assert_eq!(
            fault(0x1_0000_0000 | access, 0x101ffe),
            Some(FaultPage {
                page_index: 0x101,
                stage: Stage::FinalAddress
            })
        );
    }
    for walk in [0x2_0000_0002, 0x2_0000_0006] {
        assert_eq!(
            fault(walk, 0x1234),
            Some(FaultPage {
                page_index: 1,
                stage: Stage::GuestPageTable
            })
        );
    }
}

#[test]
fn excludes_the_firmware_hole_and_everything_past_ram() {
    let high_end = GUEST_SIZE as u64;
    for gpa in [0, 0x9efff, 0x100000, high_end - 1] {
        assert!(fault(1 << 32, gpa).is_some());
    }
    for gpa in [0x9f000, 0xfffff, high_end, 0xf0001000, 0xfee00000, u64::MAX] {
        assert_eq!(fault(1 << 32, gpa), None);
    }
}

#[test]
fn rejects_protection_unrecognized_bits_and_inconsistent_stages() {
    for info in [
        0,
        3 << 32,
        (1 << 32) | 18,
        1 << 33,
        (1 << 33) | 16,
        (1 << 33) | 18,
        (1 << 32) | 1,
        (1 << 32) | 8,
        (1 << 32) | 64,
        (1 << 32) | (1 << 37),
        (1 << 32) | (1 << 63),
    ] {
        assert_eq!(fault(info, 0x100000), None);
    }
    assert_eq!(classify(GuestRole::Driver, 0x400, 1 << 32, 0), None);
    assert_eq!(classify(GuestRole::Single, 0x400, 1 << 32, 0), None);
    assert_eq!(classify(GuestRole::Application, 0x7b, 1 << 32, 0), None);
}

#[test]
fn splits_unaligned_writes_at_each_page_boundary() {
    let layout = GuestRole::Application.boot_ram_layout(false);
    let chunks: Vec<_> = ranges::Chunks::new(&layout, 0x101fff, 4099)
        .unwrap()
        .map(|chunk| (chunk.page_index, chunk.page_offset, chunk.len))
        .collect();
    assert_eq!(chunks, [(0x101, 4095, 1), (0x102, 0, 4096), (0x103, 0, 2)]);
}

#[test]
fn validates_whole_span_before_any_chunk_is_available() {
    let layout = GuestRole::Application.boot_ram_layout(false);
    let chunks = |start, len| ranges::Chunks::new(&layout, start, len);
    let high_end = GUEST_SIZE as u64;
    for (start, len) in [
        (0x9efff, 2),
        (0x9f000, 0x61000),
        (0x9efff, 0x62000),
        (high_end - 1, 2),
        (u64::MAX, 1),
        (4096, u64::MAX),
    ] {
        assert!(chunks(start, len).is_none());
    }
    assert_eq!(chunks(high_end - 1, 1).unwrap().count(), 1);
    assert!(chunks(high_end, 0).unwrap().next().is_none());
}
