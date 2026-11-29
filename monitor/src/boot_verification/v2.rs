use core::{fmt::Write, slice};

use crate::{
    boot_verification::{MAP_CAPACITY, check_layout},
    memory::GuestRole,
    multiboot2::{BootInfo, MAX_INFO_BYTES},
    serial::Serial,
};

#[path = "acpi.rs"]
mod discovery;

const INITIAL_MAPPING_END: usize = 1 << 30;

pub(crate) enum Discovery {
    Firmware,
    Pci,
}

/// The MB2 loader must supply an initialized information object.
pub(crate) unsafe fn read(address: u32) -> BootInfo<'static> {
    let start = address as usize;
    assert!(
        start != 0 && start.is_multiple_of(8) && start <= INITIAL_MAPPING_END - 8,
        "invalid Multiboot2 information address"
    );
    // SAFETY: The loader provides the fixed prefix at this checked address.
    let length = unsafe { (start as *const u32).read_unaligned() } as usize;
    assert!(
        (16..=MAX_INFO_BYTES).contains(&length) && length <= INITIAL_MAPPING_END - start,
        "invalid Multiboot2 information extent"
    );
    // SAFETY: The loader owns this initialized object within the boot mapping.
    let bytes = unsafe { slice::from_raw_parts(start as *const u8, length) };
    BootInfo::parse(bytes).expect("invalid Multiboot2 handoff")
}

/// The admitted ACPI reclaim ranges must be initialized firmware memory.
pub(crate) unsafe fn verify(
    boot: &BootInfo<'_>,
    address: u32,
    roles: &[GuestRole],
    discovery: Option<Discovery>,
) {
    let mut output = [0; MAP_CAPACITY];
    let map = boot
        .memory_map(&mut output)
        .expect("invalid Multiboot2 memory map");
    check_layout(map, &[boot.span(address)], roles);
    let _ = writeln!(Serial, "SILL_BOOT_MULTIBOOT2_RAM_VERIFIED");

    if let Some(mode) = discovery {
        let rsdp = boot.rsdp.expect("Multiboot2 ACPI RSDP tag is required");
        // SAFETY: Called before any guest is started or acquires memory.
        unsafe { discovery::report(rsdp, map, matches!(mode, Discovery::Pci)) };
    }
}
