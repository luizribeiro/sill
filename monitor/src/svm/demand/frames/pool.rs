use crate::memory::{GUEST_SIZE, GuestRam, GuestRole};

use super::PAGE_SIZE;

const APP_BASE: usize = GuestRam::for_role(GuestRole::Application).base;
const ADDRESS_MASK: u64 = 0x000f_ffff_ffff_f000;
const ACCESSED_DIRTY: u64 = (1 << 5) | (1 << 6);

pub(super) const PAGE_COUNT: usize = GUEST_SIZE / PAGE_SIZE;
const SCRUB_BATCH: usize = 32;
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

pub(super) struct Pool {
    used: usize,
    retired: bool,
    scrubbed: usize,
}

impl Pool {
    pub(super) const fn new() -> Self {
        Self {
            used: 0,
            retired: false,
            scrubbed: 0,
        }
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
        if !self.retired || !confirmed || self.scrubbed == self.used {
            return None;
        }
        let end = (self.scrubbed + SCRUB_BATCH).min(self.used);
        while self.scrubbed < end {
            zero(frame_address(self.scrubbed).expect("invalid retired frame"));
            self.scrubbed += 1;
        }
        (self.scrubbed == self.used).then_some(self.scrubbed)
    }

    pub(super) fn map(&mut self, previous: u64, flags: u64) -> Option<Mapping> {
        if self.retired || !matches!(flags, RAM | FIRMWARE) {
            return None;
        }
        if previous == 0 {
            let frame = frame_address(self.used)?;
            self.used += 1;
            return Some(Mapping {
                frame,
                entry: frame as u64 | flags,
                newly_mapped: true,
            });
        }
        let frame = (previous & ADDRESS_MASK) as usize;
        let index = frame.checked_sub(APP_BASE)? / PAGE_SIZE;
        if index >= self.used || previous & !ACCESSED_DIRTY != (frame as u64 | flags) {
            return None;
        }
        Some(Mapping {
            frame,
            entry: previous,
            newly_mapped: false,
        })
    }
}

fn frame_address(index: usize) -> Option<usize> {
    (index < PAGE_COUNT).then(|| APP_BASE + index * PAGE_SIZE)
}
