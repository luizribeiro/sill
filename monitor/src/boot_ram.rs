use core::ops::Range;

use crate::{
    boot_options::guest_ram_end,
    memory::{GUEST_BASE, GuestRole},
    multiboot_mmap::{MapError, regions},
};

const BOOT_IDENTITY_END: u64 = 1 << 30;

#[derive(Debug, Eq, PartialEq)]
pub enum BootLayoutError {
    InvalidMonitorRange,
    InvalidBootData(usize),
    BootDataOverlap(usize),
    MonitorRam(RamError),
    GuestRam(RamError),
}

/// `monitor` comes from the linker and `boot_data` covers the live bootloader objects.
pub fn check_fixed_layout(
    map: &[u8],
    monitor: Range<u64>,
    boot_data: &[Range<u64>],
    roles: &[GuestRole],
) -> Result<(), BootLayoutError> {
    let guest = GUEST_BASE as u64..guest_ram_end(roles) as u64;
    if monitor.is_empty() || monitor.start == 0 || monitor.end > guest.start {
        return Err(BootLayoutError::InvalidMonitorRange);
    }
    for (index, span) in boot_data.iter().enumerate() {
        if span.is_empty() || span.start == 0 || span.end > BOOT_IDENTITY_END {
            return Err(BootLayoutError::InvalidBootData(index));
        }
        if overlaps(span, &monitor) || overlaps(span, &guest) {
            return Err(BootLayoutError::BootDataOverlap(index));
        }
    }
    check_usable_ram(map, monitor).map_err(BootLayoutError::MonitorRam)?;
    check_usable_ram(map, guest).map_err(BootLayoutError::GuestRam)
}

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
