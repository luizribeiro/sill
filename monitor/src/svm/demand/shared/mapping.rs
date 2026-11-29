use core::ptr::{addr_of, addr_of_mut, copy_nonoverlapping, read_volatile, write_bytes};

use crate::memory::{GUEST_SIZE, GuestRam, GuestRole};

use super::super::{
    frames::{FIRMWARE, MapError, RAM, mapped_frame, publish_zeroed_leaf},
    ranges::Chunks,
    revocation::Revocation,
};
use super::{
    Aligned, PAGE_SIZE,
    pool::{AllocationError, Owner, Pool},
};

const APP: GuestRole = GuestRole::Application;
const BASE: usize = GuestRam::for_role(APP).base;
const PAGES: usize = GUEST_SIZE / PAGE_SIZE;

static mut LEAVES: [Aligned<[u64; PAGES]>; 2] = [const { Aligned([0; PAGES]) }; 2];
static mut POOL: Pool<PAGES> = Pool::new();

pub(super) fn prepare(limit: usize) {
    // SAFETY: Only the verified single-CPU boot path initializes the allocator.
    unsafe { (*addr_of_mut!(POOL)).set_limit(limit) };
    let layout = APP.boot_ram_layout(false);
    for owner in Owner::ALL {
        for page in layout.low.end / PAGE_SIZE..layout.high.start / PAGE_SIZE {
            map(owner, page, FIRMWARE).expect("shared backing limit cannot hold firmware probes");
        }
    }
}

pub(super) fn leaf_tables(owner: Owner) -> usize {
    // SAFETY: Each fixed Application slot owns a distinct aligned leaf array.
    unsafe { addr_of_mut!(LEAVES[owner.slot()]) as usize }
}

pub(super) fn map(owner: Owner, page: usize, flags: u64) -> Result<(*mut u8, bool), MapError> {
    if page >= PAGES || !matches!(flags, RAM | FIRMWARE) {
        return Err(MapError::Invalid);
    }

    // SAFETY: This CPU has exclusive allocator and leaf access; no guest is executing.
    unsafe {
        let leaf = (leaf_tables(owner) as *mut u64).add(page);
        let pool = &mut *addr_of_mut!(POOL);
        let previous = read_volatile(leaf);
        if previous != 0 {
            let frame = mapped_frame(previous, flags).ok_or(MapError::Invalid)?;
            let index = frame.checked_sub(BASE).ok_or(MapError::Invalid)? / PAGE_SIZE;
            return pool
                .owns_live(owner, index)
                .then_some((frame as *mut u8, false))
                .ok_or(MapError::Invalid);
        }

        let index = pool.allocate(owner).map_err(|error| match error {
            AllocationError::Retired => MapError::Invalid,
            AllocationError::Limit => MapError::Limit,
        })?;
        let frame = frame_address(index);
        publish_zeroed_leaf(leaf, frame as *mut u8, frame as u64 | flags);
        Ok((frame as *mut u8, true))
    }
}

fn frame_address(index: usize) -> usize {
    BASE + index * PAGE_SIZE
}
