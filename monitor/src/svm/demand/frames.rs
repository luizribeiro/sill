use core::{
    ptr::{addr_of_mut, read_volatile, write_bytes, write_volatile},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering, compiler_fence},
};

use crate::memory::{GUEST_SIZE, GuestRam, GuestRole};

use super::super::{Aligned, PAGE_SIZE};

const PAGE_COUNT: usize = GUEST_SIZE / PAGE_SIZE;
const ACCESSED_DIRTY: u64 = (1 << 5) | (1 << 6);
pub(super) const RAM: u64 = 0b111;
pub(super) const FIRMWARE: u64 = 0b101;

static mut LEAVES: Aligned<[u64; PAGE_COUNT]> = Aligned([0; PAGE_COUNT]);
static PREPARED: AtomicBool = AtomicBool::new(false);
static RESIDENT: AtomicUsize = AtomicUsize::new(0);

pub(super) fn prepare() {
    assert!(!PREPARED.swap(true, Ordering::Relaxed));
}

pub(super) fn leaf_tables() -> usize {
    assert!(PREPARED.load(Ordering::Relaxed));
    addr_of_mut!(LEAVES) as usize
}

pub(super) fn resident() -> usize {
    RESIDENT.load(Ordering::Relaxed)
}

pub(super) fn map(index: usize, flags: u64) -> Option<(*mut u8, bool)> {
    assert!(PREPARED.load(Ordering::Relaxed));
    if index >= PAGE_COUNT {
        return None;
    }
    let frame = (GuestRam::for_role(GuestRole::Application).base + index * PAGE_SIZE) as *mut u8;
    let expected = frame as u64 | flags;
    // SAFETY: The loader or exit handler owns this page, and the vCPU is stopped.
    unsafe {
        let entry = addr_of_mut!(LEAVES.0).cast::<u64>().add(index);
        let previous = read_volatile(entry);
        if previous != 0 {
            return (previous & !ACCESSED_DIRTY == expected).then_some((frame, false));
        }
        write_bytes(frame, 0, PAGE_SIZE);
        compiler_fence(Ordering::Release);
        write_volatile(entry, expected);
    }
    RESIDENT.fetch_add(1, Ordering::Relaxed);
    Some((frame, true))
}
