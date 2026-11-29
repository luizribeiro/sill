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

pub(super) fn write(owner: Owner, gpa: usize, mut data: &[u8]) -> Result<(), &'static str> {
    let chunks = Chunks::new(&APP.boot_ram_layout(false), gpa as u64, data.len() as u64)
        .ok_or("Linux boot write outside shared sparse Application RAM")?;
    for chunk in chunks {
        let (frame, _) = map(owner, chunk.page_index, RAM).map_err(|error| match error {
            MapError::Invalid => "invalid shared Application RAM leaf",
            MapError::Limit => "shared Application backing limit cannot hold Linux boot data",
        })?;
        let (piece, rest) = data.split_at(chunk.len);
        // SAFETY: The allocated frame belongs to this owner, and the chunk fits the frame.
        unsafe { copy_nonoverlapping(piece.as_ptr(), frame.add(chunk.page_offset), piece.len()) };
        data = rest;
    }
    Ok(())
}

pub(super) fn retire(owner: Owner) -> Option<usize> {
    // SAFETY: The monitor has stopped and detached the only vCPU for this owner.
    unsafe { (*addr_of_mut!(POOL)).retire(owner) }
}

pub(super) fn reclaim(owner: Owner, revocation: &Revocation) -> (usize, usize) {
    // SAFETY: The monitor observed the flush after detachment, with no DMA or device access.
    unsafe {
        (*addr_of_mut!(POOL)).reclaim(owner, *revocation == Revocation::Observed, |index| {
            write_bytes(frame_address(index) as *mut u8, 0, PAGE_SIZE);
        })
    }
}

pub(super) fn resident(owner: Owner) -> usize {
    // SAFETY: The monitor uses the allocator only on its one CPU.
    unsafe { (*addr_of!(POOL)).resident(owner) }
}

fn frame_address(index: usize) -> usize {
    BASE + index * PAGE_SIZE
}
