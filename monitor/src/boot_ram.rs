use core::ops::Range;

use crate::multiboot_mmap::{MapError, regions};

#[derive(Debug, Eq, PartialEq)]
pub enum RamError {
    InvalidRange,
    MalformedMap(MapError),
    FirmwareReserved(u64),
    MissingRam(u64),
}

pub fn check_usable_ram(map: &[u8], required: Range<u64>) -> Result<(), RamError> {
    if required.is_empty() {
        return Err(RamError::InvalidRange);
    }
    let mut covered = required.start;
    while covered < required.end {
        let mut next = covered;
        for entry in regions(map) {
            let entry = entry.map_err(RamError::MalformedMap)?;
            if entry.kind == 1 {
                if entry.start <= covered {
                    next = next.max(entry.end);
                }
            } else if overlaps(&required, &(entry.start..entry.end)) {
                return Err(RamError::FirmwareReserved(required.start.max(entry.start)));
            }
        }
        // A forward step reaches a distinct map endpoint even when entries are unsorted.
        if next == covered {
            return Err(RamError::MissingRam(covered));
        }
        covered = next;
    }
    Ok(())
}

fn overlaps(left: &Range<u64>, right: &Range<u64>) -> bool {
    left.start.max(right.start) < left.end.min(right.end)
}
