use core::ops::Range;

use crate::multiboot_mmap::regions;

const ACPI_RECLAIM: u32 = 3;
const INITIAL_MAPPING_END: u64 = 1 << 30;
const MAX_FIRMWARE_BYTES: u64 = 256 * 1024;
pub(super) const MAX_RANGES: usize = 8;

#[derive(Debug, Eq, PartialEq)]
pub(super) enum Error {
    Map,
    Span,
    Size,
    Overlap,
    Count,
    Missing,
}

pub(super) fn admitted<'a>(
    map: &[u8],
    ranges: &'a mut [Range<u64>; MAX_RANGES],
) -> Result<&'a [Range<u64>], Error> {
    let mut count = 0;
    let mut size = 0;
    for entry in regions(map) {
        let entry = entry.map_err(|_| Error::Map)?;
        if entry.kind != ACPI_RECLAIM {
            continue;
        }
        let span = entry.start..entry.end;
        if span.start == 0 || span.is_empty() || span.end > INITIAL_MAPPING_END {
            return Err(Error::Span);
        }
        size += span.end - span.start;
        if size > MAX_FIRMWARE_BYTES {
            return Err(Error::Size);
        }
        for other in regions(map) {
            let other = other.map_err(|_| Error::Map)?;
            if other.kind != ACPI_RECLAIM && span.start.max(other.start) < span.end.min(other.end) {
                return Err(Error::Overlap);
            }
        }
        *ranges.get_mut(count).ok_or(Error::Count)? = span;
        count += 1;
    }
    if count == 0 {
        return Err(Error::Missing);
    }
    let ranges = &mut ranges[..count];
    ranges.sort_unstable_by_key(|span| span.start);
    if ranges.windows(2).any(|pair| pair[0].end > pair[1].start) {
        return Err(Error::Overlap);
    }
    Ok(ranges)
}
