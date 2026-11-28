#![no_std]
#![no_main]

mod linux;
mod memory;
mod serial;
mod svm;

use core::{
    arch::{asm, global_asm},
    fmt::Write,
    panic::PanicInfo,
};
use serial::Serial;

global_asm!(include_str!("boot.S"));

const KERNEL: &[u8] = include_bytes!(env!("SILL_GUEST_KERNEL"));
const INITRD: &[u8] = include_bytes!(env!("SILL_GUEST_INITRD"));

#[unsafe(no_mangle)]
extern "C" fn monitor_main(boot_magic: u32, boot_info: u32) -> ! {
    Serial::initialize();
    require_guest_ram(boot_magic, boot_info);
    let _ = writeln!(Serial, "SILL_MONITOR_READY");
    let guest = linux::load(KERNEL, INITRD).unwrap_or_else(|message| panic!("{message}"));
    svm::run(guest)
}

fn require_guest_ram(boot_magic: u32, boot_info: u32) {
    assert_eq!(
        boot_magic, 0x2badb002,
        "expected Multiboot v1 boot information"
    );
    assert!(boot_info != 0 && boot_info.is_multiple_of(4) && boot_info < (1 << 30) - 12);
    // SAFETY: Multiboot provides the first three aligned fields at this identity-mapped address.
    let info = unsafe { &*(boot_info as *const [u32; 3]) };
    assert!(info[0] & 1 != 0, "Multiboot memory size is required");
    let physical_end = 0x100000 + u64::from(info[2]) * 1024;
    assert!(
        physical_end >= memory::GUEST_END as u64,
        "insufficient guest RAM"
    );
}

#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    let _ = writeln!(Serial, "SILL_MONITOR_ERROR {info}");
    loop {
        // SAFETY: This is the terminal monitor error path.
        unsafe { asm!("cli", "hlt", options(nomem, nostack)) }
    }
}
