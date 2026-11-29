use core::{
    arch::asm,
    ptr::{addr_of_mut, read_volatile, write_volatile},
};

use crate::{inspection::Aperture, svm::Aligned};

use super::Error;

const ALIAS: u64 = 1 << 30;
const ENTRY_COUNT: usize = 512;
const WRITE_PROTECT: u64 = 1 << 16;
const DIRECTORY: u64 = 3;

unsafe extern "C" {
    static mut boot_pdpt: [u64; ENTRY_COUNT];
}

static mut DIRECTORY_TABLE: Aligned<[u64; ENTRY_COUNT]> = Aligned([0; ENTRY_COUNT]);
static mut PAGE_TABLE: Aligned<[u64; ENTRY_COUNT]> = Aligned([0; ENTRY_COUNT]);

pub(super) struct Window {
    top: *mut u64,
    directory: *mut u64,
    leaf: *mut u64,
    cr0: u64,
}

impl Window {
    pub(super) fn leaf(&self) -> u64 {
        // SAFETY: The scoped mapping pins this aligned paging entry.
        unsafe { read_volatile(self.leaf) }
    }

    pub(super) unsafe fn read(&self, offset: u64) -> u64 {
        // SAFETY: The aperture contract bounds each aligned eight-byte read to this UC page.
        unsafe { read_volatile((ALIAS + offset) as *const u64) }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: The boot CPU exclusively owns the temporary paging tree.
        unsafe {
            write_volatile(self.top, 0);
            write_volatile(self.directory, 0);
            write_volatile(self.leaf, 0);
            invalidate();
            write_cr0(self.cr0);
        }
    }
}

fn read_cr0() -> u64 {
    let value: u64;
    unsafe { asm!("mov {}, cr0", out(reg) value, options(nostack)) };
    value
}

unsafe fn write_cr0(value: u64) {
    unsafe { asm!("mov cr0, {}", in(reg) value, options(nostack)) };
}

unsafe fn invalidate() {
    unsafe { asm!("invlpg [{}]", in(reg) ALIAS, options(nostack)) };
}
