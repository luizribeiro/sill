use core::{ffi::c_void, slice};

use crate::memory::{GUEST_SIZE, GuestRam, GuestRole};

use super::{PAGE_SIZE, demand::shared::Shared};

pub(super) const PROBE: usize = 0x0200_0000;
const FRAME_MASK: u64 = 0x000f_ffff_ffff_f000;
const PROTECTION: i32 = 3;
const PRIVATE_ANONYMOUS_NO_REPLACE: i32 = 0x100022;

unsafe extern "C" {
    fn mmap(
        address: *mut c_void,
        length: usize,
        protection: i32,
        flags: i32,
        fd: i32,
        offset: i64,
    ) -> *mut c_void;
    fn munmap(address: *mut c_void, length: usize) -> i32;
}

pub(super) struct Arena(*mut c_void);

impl Arena {
    pub(super) fn map() -> Self {
        let base = GuestRam::for_role(GuestRole::Application).base as *mut c_void;
        // SAFETY: Anonymous mapping reserves the exact span without replacing any live mapping.
        let address = unsafe {
            mmap(
                base,
                GUEST_SIZE,
                PROTECTION,
                PRIVATE_ANONYMOUS_NO_REPLACE,
                -1,
                0,
            )
        };
        assert_eq!(
            address, base,
            "could not reserve the test's fixed RAM window"
        );
        Self(address)
    }

    pub(super) fn page(&self, address: usize) -> &[u8] {
        let offset = address.checked_sub(self.0 as usize).unwrap();
        assert!(offset.is_multiple_of(PAGE_SIZE) && offset <= GUEST_SIZE - PAGE_SIZE);
        // SAFETY: The selected frame is wholly in this live arena; this test has one software CPU.
        unsafe { slice::from_raw_parts(address as *const u8, PAGE_SIZE) }
    }
}

impl Drop for Arena {
    fn drop(&mut self) {
        // SAFETY: This guard uniquely owns the mmap extent.
        unsafe { munmap(self.0, GUEST_SIZE) };
    }
}

pub(super) fn leaf(shared: &Shared, role: GuestRole, gpa: usize) -> usize {
    let table = shared.leaf_tables(role).unwrap() as *const u64;
    // SAFETY: The index belongs to the production leaf array of the selected role.
    assert!(gpa < GUEST_SIZE);
    (unsafe { table.add(gpa / PAGE_SIZE).read_volatile() } & FRAME_MASK) as usize
}
