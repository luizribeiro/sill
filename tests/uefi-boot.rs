#![no_main]
#![no_std]

use core::ffi::c_void;

#[repr(C)]
struct TextOutput {
    _reset: *const c_void,
    output_string: unsafe extern "efiapi" fn(*mut Self, *const u16) -> usize,
}

#[repr(C)]
struct SystemTable {
    _header: [u8; 24],
    _firmware_vendor: *const u16,
    _firmware_revision: u32,
    _console_in_handle: *mut c_void,
    _console_in: *mut c_void,
    _console_out_handle: *mut c_void,
    console_out: *mut TextOutput,
}

const BOOT_LINE: &[u8] = b"\r\nSILL_UEFI_DISK_BOOTED\r\n\0";
static MESSAGE: [u16; BOOT_LINE.len()] = {
    let mut utf16 = [0; BOOT_LINE.len()];
    let mut index = 0;
    while index < BOOT_LINE.len() {
        utf16[index] = BOOT_LINE[index] as u16;
        index += 1;
    }
    utf16
};

#[unsafe(no_mangle)]
unsafe extern "efiapi" fn efi_main(_image: *mut c_void, system: *const SystemTable) -> usize {
    let console = unsafe { (*system).console_out };
    unsafe { ((*console).output_string)(console, MESSAGE.as_ptr()) }
}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
