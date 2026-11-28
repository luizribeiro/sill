#![allow(dead_code)]

#[path = "../src/boot_options.rs"]
mod boot_options;
#[path = "../src/boot_ram.rs"]
mod boot_ram;
#[path = "../src/memory.rs"]
mod memory;
#[path = "../src/multiboot_mmap.rs"]
mod multiboot_mmap;

use boot_ram::{RamError, check_usable_ram};

#[kani::proof]
#[kani::unwind(5)]
fn required_ram_matches_a_pointwise_oracle() {
    let starts: [u64; 3] = kani::any();
    let ends: [u64; 3] = kani::any();
    let kinds: [u32; 3] = kani::any();
    let start: u64 = kani::any();
    let end: u64 = kani::any();
    let required = start..end;
    let mut bytes = [0; 72];
    for index in 0..3 {
        kani::assume(starts[index] <= ends[index]);
        let off = index * 24;
        bytes[off..off + 4].copy_from_slice(&20u32.to_le_bytes());
        bytes[off + 4..off + 12].copy_from_slice(&starts[index].to_le_bytes());
        let length = ends[index] - starts[index];
        bytes[off + 12..off + 20].copy_from_slice(&length.to_le_bytes());
        bytes[off + 20..off + 24].copy_from_slice(&kinds[index].to_le_bytes());
    }
    let covered_at = |point| {
        let mut ram = false;
        let mut reserved = false;
        for index in 0..3 {
            if (starts[index]..ends[index]).contains(&point) {
                ram |= kinds[index] == 1;
                reserved |= kinds[index] != 1;
            }
        }
        (ram, reserved)
    };
    // Membership in a union of half-open ranges changes only at an endpoint.
    let allowed_at = |point| {
        let (ram, reserved) = covered_at(point);
        !required.contains(&point) || (ram && !reserved)
    };
    let mut allowed = start < end && allowed_at(start);
    for index in 0..3 {
        allowed &= allowed_at(starts[index]) && allowed_at(ends[index]);
    }
    let result = check_usable_ram(&bytes, required.clone());
    assert_eq!(result.is_ok(), allowed);
    match result {
        Ok(()) => {}
        Err(RamError::InvalidRange) => {
            assert!(required.is_empty());
        }
        Err(RamError::MalformedMap(_)) => {
            panic!("all three encoded entries are valid");
        }
        Err(RamError::FirmwareReserved(point)) => {
            assert!(required.contains(&point) && covered_at(point).1);
        }
        Err(RamError::MissingRam(point)) => {
            assert!(required.contains(&point) && !covered_at(point).0);
        }
    }
}
