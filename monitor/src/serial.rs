use core::{arch::asm, fmt};

const COM1: u16 = 0x3f8;

pub struct Serial;

impl Serial {
    pub fn initialize() {
        output(COM1 + 1, 0);
        output(COM1 + 3, 0x80);
        output(COM1, 1);
        output(COM1 + 1, 0);
        output(COM1 + 3, 3);
        output(COM1 + 2, 0xc7);
        output(COM1 + 4, 0x03);
    }

    pub fn write_raw(bytes: &[u8]) {
        for &byte in bytes {
            transmit(byte);
        }
    }
}

impl fmt::Write for Serial {
    fn write_str(&mut self, value: &str) -> fmt::Result {
        for byte in value.bytes() {
            if byte == b'\n' {
                transmit(b'\r');
            }
            transmit(byte);
        }
        Ok(())
    }
}

fn transmit(value: u8) {
    while input(COM1 + 5) & 0x20 == 0 {
        core::hint::spin_loop();
    }
    output(COM1, value);
}

fn output(port: u16, value: u8) {
    // SAFETY: The Multiboot monitor owns the configured PC serial port.
    unsafe { asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack)) }
}

fn input(port: u16) -> u8 {
    let value: u8;
    // SAFETY: Reading the configured PC serial port is safe in the monitor.
    unsafe { asm!("in al, dx", out("al") value, in("dx") port, options(nomem, nostack)) }
    value
}
