use crate::memory::{GUEST_SIZE, GuestRam, GuestRole, scrub_prefix};

use super::PAGE_SIZE;

const APP_BASE: usize = GuestRam::for_role(GuestRole::Application).base;
const ADDRESS_MASK: u64 = 0x000f_ffff_ffff_f000;
const ACCESSED_DIRTY: u64 = (1 << 5) | (1 << 6);

pub(super) const PAGE_COUNT: usize = GUEST_SIZE / PAGE_SIZE;
#[cfg(any(test, kani))]
use crate::memory::FRAME_SCRUB_BATCH as SCRUB_BATCH;
pub const RAM: u64 = 0b111;
pub const FIRMWARE: u64 = 0b101;

const _: () = {
    assert!(APP_BASE.is_multiple_of(PAGE_SIZE) && GUEST_SIZE.is_multiple_of(PAGE_SIZE));
};

#[derive(Debug, Eq, PartialEq)]
pub(super) struct Mapping {
    pub(super) frame: usize,
    pub(super) entry: u64,
    pub(super) newly_mapped: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MapError {
    Invalid,
    Limit,
}

pub(super) struct Pool {
    used: usize,
    retired: bool,
    scrubbed: usize,
    limit: usize,
}

impl Pool {
    pub(super) const fn new() -> Self {
        Self {
            used: 0,
            retired: false,
            scrubbed: 0,
            limit: PAGE_COUNT,
        }
    }

    pub(super) fn set_limit(&mut self, limit: usize) {
        assert!(!self.retired && self.used == 0 && (1..=PAGE_COUNT).contains(&limit));
        self.limit = limit;
    }

    pub(super) fn resident(&self) -> usize {
        if self.retired { 0 } else { self.used }
    }

    pub(super) fn retire(&mut self) -> Option<usize> {
        if self.retired {
            return None;
        }
        self.retired = true;
        Some(self.used)
    }

    pub(super) fn scrub(&mut self, confirmed: bool, mut zero: impl FnMut(usize)) -> Option<usize> {
        if !self.retired || !confirmed {
            return None;
        }
        scrub_prefix(&mut self.scrubbed, self.used, |index| {
            zero(frame_address(index).expect("invalid retired frame"));
        })
    }

    pub(super) fn map(&mut self, previous: u64, flags: u64) -> Result<Mapping, MapError> {
        if self.retired || !matches!(flags, RAM | FIRMWARE) {
            return Err(MapError::Invalid);
        }
        if previous == 0 {
            if self.used >= self.limit {
                return Err(MapError::Limit);
            }
            let frame = frame_address(self.used).ok_or(MapError::Invalid)?;
            self.used += 1;
            return Ok(Mapping {
                frame,
                entry: frame as u64 | flags,
                newly_mapped: true,
            });
        }
        let frame = mapped_frame(previous, flags).ok_or(MapError::Invalid)?;
        let index = frame.checked_sub(APP_BASE).ok_or(MapError::Invalid)? / PAGE_SIZE;
        if index >= self.used {
            return Err(MapError::Invalid);
        }
        Ok(Mapping {
            frame,
            entry: previous,
            newly_mapped: false,
        })
    }
}

fn frame_address(index: usize) -> Option<usize> {
    (index < PAGE_COUNT).then(|| APP_BASE + index * PAGE_SIZE)
}

pub(crate) fn mapped_frame(entry: u64, flags: u64) -> Option<usize> {
    let frame = entry & ADDRESS_MASK;
    (entry & !ACCESSED_DIRTY == frame | flags).then_some(frame as usize)
}
