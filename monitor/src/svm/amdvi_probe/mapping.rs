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
    /// The boot CPU must own the paging tables with NXE and PAT already admitted.
    pub(super) unsafe fn install(aperture: &Aperture) -> Result<Self, Error> {
        let entry = aperture.read_only_uc_leaf();
        // Index 1 lies between the identity map at 0 and the APIC tree at 3.
        let top = unsafe { addr_of_mut!(boot_pdpt).cast::<u64>().add(1) };
        // SAFETY: The single boot CPU owns the aligned probe table storage.
        let (directory, leaf) = unsafe {
            (
                addr_of_mut!(DIRECTORY_TABLE.0).cast::<u64>(),
                addr_of_mut!(PAGE_TABLE.0).cast::<u64>(),
            )
        };
        // SAFETY: These aligned bootstrap pages are initialized and CPU-owned.
        if unsafe {
            [
                read_volatile(top),
                read_volatile(directory),
                read_volatile(leaf),
            ]
        } != [0; 3]
        {
            return Err(Error::Mapping);
        }
        let cr0 = read_cr0();
        unsafe { write_cr0(cr0 | WRITE_PROTECT) };
        if read_cr0() & WRITE_PROTECT == 0 {
            unsafe { write_cr0(cr0) };
            return Err(Error::Mapping);
        }
        let window = Self {
            top,
            directory,
            leaf,
            cr0,
        };
        // SAFETY: Checked empty slots install exactly one supervisor-only page.
        unsafe {
            write_volatile(leaf, entry);
            write_volatile(directory, leaf as u64 | DIRECTORY);
            write_volatile(top, directory as u64 | DIRECTORY);
            invalidate();
        }
        if window.leaf() != entry {
            return Err(Error::Mapping);
        }
        Ok(window)
    }

    pub(super) fn leaf(&self) -> u64 {
        // SAFETY: The scoped mapping pins this aligned paging entry.
        unsafe { read_volatile(self.leaf) }
    }

    pub(super) unsafe fn read(&self, offset: u64) -> u64 {
        // SAFETY: The aperture contract bounds each aligned eight-byte read to this UC page.
        unsafe { read_volatile((ALIAS + offset) as *const u64) }
    }

    pub(super) fn finish(self) -> Result<(), Error> {
        let entries = [self.top, self.directory, self.leaf];
        let cr0 = self.cr0;
        drop(self);
        // SAFETY: The cleared entries remain pinned in the monitor's boot tables.
        let cleared = entries
            .into_iter()
            .all(|entry| unsafe { read_volatile(entry) } == 0);
        if !cleared || read_cr0() != cr0 {
            return Err(Error::Mapping);
        }
        Ok(())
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
