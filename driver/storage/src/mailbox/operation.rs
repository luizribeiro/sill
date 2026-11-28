use std::ptr::copy_nonoverlapping;

use crate::Volume;

pub(super) const MAX_PAYLOAD: usize = 65536;
const READ: u32 = 0;
const WRITE: u32 = 1;
const FLUSH: u32 = 4;

/// # Safety
///
/// The payload must permit exclusive access to at least `bounce.len()` bytes
/// and be disjoint from `bounce`.
pub(super) unsafe fn execute(
    volume: &mut Volume,
    operation: u32,
    offset: u64,
    len: usize,
    payload: *mut u8,
    bounce: &mut [u8],
) -> bool {
    if operation == FLUSH {
        return offset == 0 && len == 0 && volume.flush().is_ok();
    }
    let Some(data) = bounce.get_mut(..len) else {
        return false;
    };
    match operation {
        READ if volume.read(offset, data).is_ok() => {
            // SAFETY: The caller owns the payload, and the lengths are bounded above.
            unsafe { copy_nonoverlapping(data.as_ptr(), payload, len) };
            true
        }
        WRITE => {
            // SAFETY: The caller owns the payload, and the lengths are bounded above.
            unsafe { copy_nonoverlapping(payload, data.as_mut_ptr(), len) };
            volume.write(offset, data).is_ok()
        }
        _ => false,
    }
}
