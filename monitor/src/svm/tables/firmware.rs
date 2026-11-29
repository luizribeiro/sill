use crate::memory::GuestRam;

#[cfg(any(test, feature = "firmware-vars"))]
use super::VariableWindow;

use super::{
    FirmwareRom, NestedTables, PAGE_SIZE,
    firmware_rom::{ROM_MAX, ROM_TOP},
};

#[cfg(test)]
#[path = "firmware_tests.rs"]
mod tests;

const PAGES_PER_TABLE: usize = 512;
const TABLE_BYTES: usize = PAGES_PER_TABLE * PAGE_SIZE;
const READ_WRITE_EXECUTE: u64 = 7;

#[repr(C)]
pub(super) struct FirmwareTables {
    low: [u64; PAGES_PER_TABLE],
    high_directory: [u64; PAGES_PER_TABLE],
    high: [[u64; PAGES_PER_TABLE]; 2],
}

impl FirmwareTables {
    pub(super) const fn zero() -> Self {
        Self {
            low: [0; PAGES_PER_TABLE],
            high_directory: [0; PAGES_PER_TABLE],
            high: [[0; PAGES_PER_TABLE]; 2],
        }
    }

    pub(super) fn install(&mut self, nested: &mut NestedTables, ram: GuestRam, rom: FirmwareRom) {
        for (index, page) in self.low.iter_mut().enumerate() {
            let guest = index * PAGE_SIZE;
            *page = rom
                .page(guest)
                .unwrap_or((ram.base + guest) as u64 | READ_WRITE_EXECUTE);
        }
        for (index, pages) in self.high.iter_mut().enumerate() {
            let start = ROM_TOP - ROM_MAX + index * TABLE_BYTES;
            for (page_index, page) in pages.iter_mut().enumerate() {
                *page = rom.page(start + page_index * PAGE_SIZE).unwrap_or(0);
            }
            self.high_directory[PAGES_PER_TABLE - 2 + index] = if pages[PAGES_PER_TABLE - 1] != 0 {
                pages.as_ptr() as u64 | READ_WRITE_EXECUTE
            } else {
                0
            };
        }
        nested.pd[0] = self.low.as_ptr() as u64 | READ_WRITE_EXECUTE;
        nested.pdpt[3] = self.high_directory.as_ptr() as u64 | READ_WRITE_EXECUTE;
    }

    #[cfg(any(test, feature = "firmware-vars"))]
    pub(super) fn set_variable_pages(&mut self, window: VariableWindow, visible: bool) {
        const READ_NO_EXECUTE: u64 = (1 << 63) | 5;
        let first = (window.guest() - (ROM_TOP - ROM_MAX)) / PAGE_SIZE;
        let after = first + window.bytes() / PAGE_SIZE;
        for (index, page) in self.high.as_flattened_mut()[first..after]
            .iter_mut()
            .enumerate()
        {
            let entry = if visible {
                (window.host() + index * PAGE_SIZE) as u64 | READ_NO_EXECUTE
            } else {
                0
            };
            // SAFETY: The firmware vCPU is stopped, and these entries lie in its private window.
            unsafe { core::ptr::write_volatile(page, entry) };
        }
        for index in 0..self.high.len() {
            let pages = &self.high[index];
            let entry = if pages.iter().any(|&page| page != 0) {
                pages.as_ptr() as u64 | READ_WRITE_EXECUTE
            } else {
                0
            };
            // SAFETY: The scheduler applies the updates before the next requested TLB flush.
            unsafe {
                core::ptr::write_volatile(
                    &mut self.high_directory[PAGES_PER_TABLE - 2 + index],
                    entry,
                );
            }
        }
    }
}
