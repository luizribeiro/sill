#[path = "../src/virtio/dma.rs"]
#[allow(dead_code)]
mod dma;
#[path = "../src/virtio/mod.rs"]
#[allow(dead_code, unused_imports)]
mod virtio;

use dma::{Span, read_u16};
use virtio::Error;

#[kani::proof]
fn span_matches_mathematical_bounds() {
    let address: u64 = kani::any();
    let size: usize = kani::any();
    let ram_size: usize = kani::any();
    let start = u128::from(address);
    let end = start + size as u128;

    let result = Span::checked(address, size, ram_size);
    if end <= ram_size as u128 {
        let span = result.expect("an in-bounds span must be accepted");
        assert_eq!(span.start as u128, start);
        assert_eq!(span.end as u128, end);
    } else {
        assert!(matches!(result, Err(Error::Memory)));
    }
}

#[kani::proof]
fn read_u16_matches_little_endian_bytes() {
    let backing: [u8; 8] = kani::any();
    let ram_len: usize = kani::any();
    let address: usize = kani::any();
    kani::assume(ram_len <= backing.len());
    let ram = &backing[..ram_len];

    let result = read_u16(ram, address);
    if address as u128 + 2 <= ram_len as u128 {
        let expected = u16::from(ram[address]) | (u16::from(ram[address + 1]) << 8);
        assert_eq!(result, Ok(expected));
    } else {
        assert_eq!(result, Err(Error::Memory));
    }
}

#[kani::proof]
fn checked_spans_overlap_exactly_when_their_intersection_is_nonempty() {
    let ram_size: usize = kani::any();
    let first_address: u64 = kani::any();
    let first_size: usize = kani::any();
    let second_address: u64 = kani::any();
    let second_size: usize = kani::any();
    let (Ok(first), Ok(second)) = (
        Span::checked(first_address, first_size, ram_size),
        Span::checked(second_address, second_size, ram_size),
    ) else {
        return;
    };
    let first_start = u128::from(first_address);
    let second_start = u128::from(second_address);
    let overlap_start = first_start.max(second_start);
    let overlap_end = (first_start + first_size as u128).min(second_start + second_size as u128);
    assert_eq!(first.overlaps(second), overlap_start < overlap_end);
}
