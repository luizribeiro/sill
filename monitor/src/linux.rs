use core::slice;

use crate::memory::{GUEST_BASE, GUEST_SIZE};

#[path = "linux_image.rs"]
mod image;

pub const GDT: usize = 0x5000;
pub const BOOT_PARAMS: usize = 0x7000;
pub const STACK: usize = 0x9000;

const CMDLINE: usize = 0x20000;
const COMMAND: &[u8] = b"console=ttyS0,115200 rdinit=/init nokaslr acpi=off noapic nolapic nosmp clocksource=tsc tsc=reliable earlycon=uart8250,io,0x3f8,115200 quiet\0";
const E820_COUNT: usize = 0x1e8;
const E820_TABLE: usize = 0x2d0;

pub fn load(kernel: &[u8], initrd: &[u8]) -> Result<u64, &'static str> {
    let image = image::LinuxImage::parse(kernel, initrd.len(), GUEST_SIZE, COMMAND.len())?;
    // SAFETY: This range is reserved for the guest in the monitor's linker layout.
    let ram = unsafe { slice::from_raw_parts_mut(GUEST_BASE as *mut u8, GUEST_SIZE) };
    ram.fill(0);
    copy_to(ram, image.entry, image.payload);
    copy_to(ram, image.initrd, initrd);
    copy_to(ram, CMDLINE, COMMAND);

    let params = &mut ram[BOOT_PARAMS..BOOT_PARAMS + 4096];
    copy_to(params, image::BOOT_HEADER, image.header);
    params[0x210] = 0xff;
    write_u32(params, 0x214, image.entry as u32);
    write_u32(params, 0x218, image.initrd as u32);
    write_u32(params, 0x21c, initrd.len() as u32);
    write_u32(params, 0x228, CMDLINE as u32);
    params[E820_COUNT] = 3;
    e820_entry(params, 0, 0, 0x9f000, 1);
    e820_entry(params, 1, 0x9f000, 0x61000, 2);
    e820_entry(params, 2, 0x100000, GUEST_SIZE as u64 - 0x100000, 1);

    copy_to(ram, GDT + 16, &0x00cf9b000000ffffu64.to_le_bytes());
    copy_to(ram, GDT + 24, &0x00cf93000000ffffu64.to_le_bytes());
    Ok(image.entry as u64)
}

fn copy_to(target: &mut [u8], offset: usize, data: &[u8]) {
    target[offset..offset + data.len()].copy_from_slice(data);
}

fn write_u32(target: &mut [u8], offset: usize, value: u32) {
    copy_to(target, offset, &value.to_le_bytes());
}

fn e820_entry(params: &mut [u8], index: usize, start: u64, size: u64, kind: u32) {
    let offset = E820_TABLE + index * 20;
    copy_to(params, offset, &start.to_le_bytes());
    copy_to(params, offset + 8, &size.to_le_bytes());
    write_u32(params, offset + 16, kind);
}
