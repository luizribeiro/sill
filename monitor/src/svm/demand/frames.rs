mod pool;

use core::{
    ptr::{addr_of, addr_of_mut, read_volatile, write_bytes, write_volatile},
    sync::atomic::{AtomicBool, Ordering, compiler_fence},
};

use super::super::{Aligned, PAGE_SIZE};
use super::revocation::Revocation;
pub(super) use pool::{FIRMWARE, MapError, RAM, mapped_frame};
use pool::{PAGE_COUNT, Pool};

static mut LEAVES: Aligned<[u64; PAGE_COUNT]> = Aligned([0; PAGE_COUNT]);
static mut POOL: Pool = Pool::new();
static PREPARED: AtomicBool = AtomicBool::new(false);

pub(super) fn prepare(limit: usize) {
    assert!(!PREPARED.swap(true, Ordering::Relaxed));
    // SAFETY: Only the monitor's boot path initializes the pool.
    unsafe { (*addr_of_mut!(POOL)).set_limit(limit) };
}

pub(super) fn leaf_tables() -> usize {
    assert!(PREPARED.load(Ordering::Relaxed));
    addr_of_mut!(LEAVES) as usize
}

pub(super) fn resident() -> usize {
    // SAFETY: Only the monitor's single CPU accesses the pool.
    unsafe { (*addr_of!(POOL)).resident() }
}

pub(super) fn retire() -> Option<usize> {
    // SAFETY: The monitor owns the pool and has permanently stopped its vCPU.
    unsafe { (*addr_of_mut!(POOL)).retire() }
}

pub(super) fn scrub(revocation: &Revocation) -> Option<usize> {
    // SAFETY: The retired prefix is exclusive to this CPU and has no active vCPU or device owner.
    unsafe {
        (*addr_of_mut!(POOL)).scrub(*revocation == Revocation::Observed, |frame| {
            write_bytes(frame as *mut u8, 0, PAGE_SIZE);
        })
    }
}

pub(super) fn map(index: usize, flags: u64) -> Result<(*mut u8, bool), MapError> {
    assert!(PREPARED.load(Ordering::Relaxed));
    if index >= PAGE_COUNT {
        return Err(MapError::Invalid);
    }
    // SAFETY: Only this CPU accesses the pool, and the vCPU is stopped.
    unsafe {
        let entry = addr_of_mut!(LEAVES.0).cast::<u64>().add(index);
        let mapping = (*addr_of_mut!(POOL)).map(read_volatile(entry), flags)?;
        let frame = mapping.frame as *mut u8;
        if mapping.newly_mapped {
            publish_zeroed_leaf(entry, frame, mapping.entry);
        }
        Ok((frame, mapping.newly_mapped))
    }
}

/// # Safety
/// The monitor exclusively owns the aligned leaf and the selected full frame.
/// The guest cannot run until the leaf is published.
pub(super) unsafe fn publish_zeroed_leaf(entry: *mut u64, frame: *mut u8, value: u64) {
    unsafe { write_bytes(frame, 0, PAGE_SIZE) };
    compiler_fence(Ordering::Release);
    unsafe { write_volatile(entry, value) };
}
