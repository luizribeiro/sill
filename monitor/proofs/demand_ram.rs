#![allow(dead_code)]
#[path = "../src/svm/demand/classifier.rs"]
mod classifier;
#[path = "../src/memory.rs"]
mod memory;
#[path = "../src/svm/demand/ranges.rs"]
mod ranges;

use classifier::{Stage, classify};
use memory::GuestRole;

#[kani::proof]
fn classification_matches_the_cpu_only_profile() {
    let role = match kani::any::<u8>() {
        0 => GuestRole::Application,
        1 => GuestRole::Driver,
        _ => GuestRole::Single,
    };
    let exit: u64 = kani::any();
    let info: u64 = kani::any();
    let gpa: u64 = kani::any();
    let expected_stage = match (info >> 32, info as u32) {
        (1, 0 | 2 | 4 | 6 | 16 | 20) => Some(Stage::FinalAddress),
        (2, 2 | 6) => Some(Stage::GuestPageTable),
        _ => None,
    };
    let in_ram = gpa < 0x9f000 || (0x100000..0x10000000).contains(&gpa);
    let actual = classify(role, exit, info, gpa);
    let eligible =
        role == GuestRole::Application && exit == 0x400 && in_ram && expected_stage.is_some();
    assert_eq!(actual.is_some(), eligible);
    if let Some(page) = actual {
        assert_eq!(Some(page.stage), expected_stage);
        assert_eq!(page.page_index as u64, gpa / 4096);
    }
}

#[kani::proof]
fn admits_exactly_whole_ram_spans_and_yields_valid_first_chunk() {
    let start: u64 = kani::any();
    let len: u64 = kani::any();
    let end = u128::from(start) + u128::from(len);
    let allowed = end <= 0x9f000 || (start >= 0x100000 && end <= 0x10000000);
    let chunks = ranges::Chunks::new(&GuestRole::Application.boot_ram_layout(false), start, len);
    assert_eq!(chunks.is_some(), allowed);

    if let Some(mut chunks) = chunks {
        if len == 0 {
            assert!(chunks.next().is_none());
        } else {
            let chunk = chunks.next().unwrap();
            assert_eq!(chunk.page_index as u64, start / 4096);
            assert_eq!(chunk.page_offset as u64, start % 4096);
            assert_eq!(chunk.len as u64, len.min(4096 - start % 4096));
            assert_eq!(chunks.next().is_some(), (chunk.len as u64) < len);
        }
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn covers_admitted_unaligned_writes_up_to_three_pages_of_bytes() {
    let start: u64 = kani::any();
    let len: u64 = kani::any();
    kani::assume(len <= 3 * 4096);
    if let Some(chunks) =
        ranges::Chunks::new(&GuestRole::Application.boot_ram_layout(false), start, len)
    {
        let mut cursor = start;
        for chunk in chunks {
            assert_eq!(
                chunk.page_index as u64 * 4096 + chunk.page_offset as u64,
                cursor
            );
            assert!(chunk.len > 0);
            assert!(chunk.page_offset + chunk.len <= 4096);
            cursor += chunk.len as u64;
            assert!(cursor <= start + len);
        }
        assert_eq!(cursor, start + len);
    }
}
