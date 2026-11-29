use core::{arch::asm, fmt};

const COM1: u16 = 0x3f8;
const COM2: u16 = 0x2f8;
const COM3: u16 = 0x3e8;
const COM4: u16 = 0x2e8;
const TX_POLL_LIMIT: usize = 4096;

pub struct Serial;

impl Serial {
    pub fn initialize() {
        initialize_port(COM1);
    }

    pub fn write_raw(bytes: &[u8]) {
        let _ = write_bytes(bytes.iter().copied());
    }
}

impl fmt::Write for Serial {
    fn write_str(&mut self, value: &str) -> fmt::Result {
        write_bytes(formatted_bytes(value))
    }
}

pub(crate) struct ConsolePort(u16);

impl ConsolePort {
    pub(crate) const DRIVER: Self = Self(COM2);
    pub(crate) const FIRMWARE: Self = Self(COM2);
    pub(crate) const APPLICATION: Self = Self(COM3);
    // The mutually exclusive reuse and concurrent profiles share the fourth UART.
    pub(crate) const REPLACEMENT: Self = Self(COM4);
    pub(crate) const APPLICATION_PEER: Self = Self(COM4);

    pub(crate) fn initialize(&self) {
        assert_ne!(input(self.0 + 5), 0xff, "guest serial port absent");
        initialize_port(self.0);
    }

    pub(crate) fn read(&self) -> Option<u8> {
        (input(self.0 + 5) & 1 != 0).then(|| input(self.0))
    }

    pub(crate) fn write(&self, byte: u8) -> bool {
        if input(self.0 + 5) & 0x20 == 0 {
            return false;
        }
        output(self.0, byte);
        true
    }
}

fn initialize_port(port: u16) {
    output(port + 1, 0);
    output(port + 3, 0x80);
    output(port, 1);
    output(port + 1, 0);
    output(port + 3, 3);
    output(port + 2, 0xc7);
    output(port + 4, 0x03);
}

fn formatted_bytes(value: &str) -> impl Iterator<Item = u8> + '_ {
    value.bytes().flat_map(|byte| {
        (byte == b'\n')
            .then_some(b'\r')
            .into_iter()
            .chain(core::iter::once(byte))
    })
}

fn write_bytes(bytes: impl Iterator<Item = u8>) -> fmt::Result {
    transmit(
        bytes,
        || input(COM1 + 5) & 0x20 != 0,
        |byte| output(COM1, byte),
    )
}

fn transmit(
    bytes: impl Iterator<Item = u8>,
    mut ready: impl FnMut() -> bool,
    mut write: impl FnMut(u8),
) -> fmt::Result {
    for byte in bytes {
        let can_write = (0..TX_POLL_LIMIT).any(|_| {
            if ready() {
                return true;
            }
            core::hint::spin_loop();
            false
        });
        if !can_write {
            return Err(fmt::Error);
        }
        write(byte);
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_formatted_bytes_when_uart_ready_after_polling() {
        let mut polls: usize = 0;
        let mut wire = Vec::new();
        let result = transmit(
            formatted_bytes("a\nb"),
            || {
                polls += 1;
                polls.is_multiple_of(3)
            },
            |byte| wire.push(byte),
        );

        assert_eq!(result, Ok(()));
        assert_eq!(wire, b"a\r\nb");
        assert_eq!(polls, wire.len() * 3);
    }

    #[test]
    fn drops_remaining_raw_bytes_after_uart_stalls() {
        let mut polls = 0;
        let mut wire = Vec::new();
        let result = transmit(
            b"\nab".iter().copied(),
            || {
                polls += 1;
                polls == 1
            },
            |byte| wire.push(byte),
        );

        assert_eq!(result, Err(fmt::Error));
        assert_eq!(wire, b"\n");
        assert_eq!(polls, TX_POLL_LIMIT + 1);
    }
}
