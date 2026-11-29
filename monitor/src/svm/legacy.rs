mod rtc;

use core::num::NonZeroU64;

use crate::serial::{ConsolePort, Serial};

use super::{
    Registers,
    clock::{emulate_tsc, timestamp},
    console_output::ConsoleOutput,
    pic::Pic,
    uart::{UART_PORT, Uart},
    vmcb::Vmcb,
};

pub struct Legacy {
    pub pic: Pic,
    next_tick: u64,
    tick_cycles: u64,
    uart: Uart,
    rtc: rtc::Rtc,
    console: Option<(ConsolePort, ConsoleOutput)>,
    serial_line: [u8; 1024],
    serial_len: usize,
}

impl Legacy {
    pub const fn new(tick_cycles: u64) -> Self {
        Self {
            pic: Pic::new(),
            next_tick: 0,
            tick_cycles,
            uart: Uart::new(),
            rtc: rtc::Rtc::unavailable(),
            console: None,
            serial_line: [0; 1024],
            serial_len: 0,
        }
    }

    pub(super) fn configure_firmware_rtc(&mut self, bytes: usize, rate: NonZeroU64) {
        self.rtc = rtc::Rtc::firmware(bytes as u64, rate, timestamp());
    }

    pub fn attach_console(&mut self, port: ConsolePort) {
        port.initialize();
        self.console = Some((port, ConsoleOutput::new()));
    }

    pub fn poll(&mut self, vmcb: &mut Vmcb) {
        if let Some((port, output)) = &mut self.console {
            output.poll(|byte| port.write(byte));
            while self.uart.can_receive_external() {
                let Some(byte) = port.read() else {
                    break;
                };
                self.uart.receive_external(byte);
            }
        }
        let now = timestamp();
        if now >= self.next_tick {
            self.pic.raise(0);
            self.next_tick = now + self.tick_cycles;
        }
        if self.uart.interrupts_pending() {
            self.pic.raise(4);
        }
        if vmcb.can_inject_irq()
            && let Some(vector) = self.pic.accept_vector()
        {
            vmcb.inject_irq(vector);
        }
    }

    pub(super) fn handle(&mut self, vmcb: &mut Vmcb, registers: &mut Registers) -> bool {
        match vmcb.exit_code() {
            0x6e | 0x87 => emulate_tsc(vmcb, registers),
            0x77 => vmcb.advance(2),
            0x78 => vmcb.resume_hlt(),
            0x7b => return self.handle_io(vmcb),
            _ => return false,
        }
        true
    }

    fn handle_io(&mut self, vmcb: &mut Vmcb) -> bool {
        let Some(io) = super::io::IoExit::decode(vmcb.exit_info1()).filter(|io| io.width == 1)
        else {
            return false;
        };
        let mut value = 0;
        if (UART_PORT..UART_PORT + 8).contains(&io.port) {
            let index = usize::from(io.port - UART_PORT);
            if io.input {
                value = self.uart.read(index);
            } else if let Some(byte) = self.uart.write(index, vmcb.rax() as u8) {
                self.send_serial_byte(byte);
            }
        } else if io.input {
            let Some(byte) = self
                .pic
                .read(io.port)
                .or_else(|| self.rtc.read(io.port, timestamp))
            else {
                return false;
            };
            value = byte;
        } else {
            let byte = vmcb.rax() as u8;
            if self.pic.write(io.port, byte).is_none() && !self.rtc.write(io.port, byte, timestamp)
            {
                return false;
            }
        }
        vmcb.finish_io(io, u32::from(value));
        true
    }

    fn send_serial_byte(&mut self, byte: u8) {
        if let Some((_, output)) = &mut self.console {
            output.push(byte);
            return;
        }
        self.serial_line[self.serial_len] = byte;
        self.serial_len += 1;
        if byte == b'\n' || self.serial_len == self.serial_line.len() {
            Serial::write_raw(&self.serial_line[..self.serial_len]);
            self.serial_len = 0;
        }
    }
}
