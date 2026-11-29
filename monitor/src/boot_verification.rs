#[path = "boot_verification/v2.rs"]
pub(crate) mod v2;

use core::{ops::Range, ptr::addr_of, slice};

use crate::{boot_ram::check_fixed_layout, memory::GuestRole, read_boot_string};

const MBI_PREFIX: usize = 68;
pub(crate) const MAP_CAPACITY: usize = 0x500;
const MEMORY: u32 = 1 << 0;
const BOOT_DEVICE: u32 = 1 << 1;
const COMMAND: u32 = 1 << 2;
const MODULES: u32 = 1 << 3;
const MEMORY_MAP: u32 = 1 << 6;
const LOADER_NAME: u32 = 1 << 9;

unsafe extern "C" {
    static monitor_start: u8;
    static monitor_end: u8;
}

/// # Safety
/// The bootloader must supply initialized RAM for its Multiboot objects.
pub unsafe fn verify(boot_info: u32, command_length: usize, bound: usize, roles: &[GuestRole]) {
    let info_span = checked_span(boot_info, MBI_PREFIX, bound);
    let mut info = [0; MBI_PREFIX];
    // SAFETY: The QEMU bootloader supplies this initialized, checked prefix.
    info.copy_from_slice(unsafe { slice::from_raw_parts(boot_info as *const u8, MBI_PREFIX) });
    let word = |offset: usize| u32::from_le_bytes(info[offset..offset + 4].try_into().unwrap());
    let flags = word(0);
    let needed = MEMORY | COMMAND | MEMORY_MAP;
    assert_eq!(
        flags & needed,
        needed,
        "boot RAM verification requires a memory map"
    );
    assert_eq!(
        flags & !(needed | BOOT_DEVICE | MODULES | LOADER_NAME),
        0,
        "unsupported live Multiboot data"
    );
    assert!(
        flags & MODULES == 0 || word(20) == 0,
        "unsupported live Multiboot modules"
    );

    let length = word(44) as usize;
    let address = word(48);
    assert!(length <= MAP_CAPACITY, "Multiboot memory map is too large");
    let map_span = checked_span(address, length, bound);
    let mut map = [0; MAP_CAPACITY];
    // SAFETY: The trusted loader supplies these map bytes within the checked boot mapping.
    map[..length].copy_from_slice(unsafe { slice::from_raw_parts(address as *const u8, length) });

    let command_span = checked_span(word(16), command_length + 1, bound);
    let mut live = [info_span, map_span, command_span, 0..0];
    let count = if flags & LOADER_NAME != 0 {
        let address = word(64);
        // SAFETY: The flagged pointer comes from the trusted QEMU bootloader.
        let length =
            unsafe { read_boot_string(address as usize, bound, &mut [0; 1024], "bootloader name") };
        live[3] = checked_span(address, length + 1, bound);
        4
    } else {
        3
    };
    check_layout(&map[..length], &live[..count], roles);
}

pub(crate) fn check_layout(map: &[u8], live: &[Range<u64>], roles: &[GuestRole]) {
    let monitor = addr_of!(monitor_start) as u64..addr_of!(monitor_end) as u64;
    check_fixed_layout(map, monitor, live, roles)
        .unwrap_or_else(|error| panic!("boot RAM verification failed {error:?}"));
}

fn checked_span(address: u32, length: usize, bound: usize) -> Range<u64> {
    let start = address as usize;
    let end = start.checked_add(length).filter(|&end| end <= bound);
    assert!(start != 0 && length != 0, "empty Multiboot boot span");
    start as u64..end.expect("Multiboot boot span outside initial mapping") as u64
}
