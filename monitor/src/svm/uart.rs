pub const UART_PORT: u16 = 0x3f8;

#[cfg(test)]
#[path = "uart_tests.rs"]
mod tests;

pub struct Uart {
    registers: [u8; 8],
    divisor: [u8; 2],
    fifo: bool,
    tx_irq: bool,
    receive: [u8; 16],
    received: usize,
}

impl Uart {
    pub const fn new() -> Self {
        Self {
            registers: [0; 8],
            divisor: [0; 2],
            fifo: false,
            tx_irq: false,
            receive: [0; 16],
            received: 0,
        }
    }

    pub fn interrupts_pending(&self) -> bool {
        (self.received != 0 && self.registers[1] & 1 != 0)
            || (self.tx_irq && self.registers[1] & 2 != 0)
    }

    pub fn can_receive_external(&self) -> bool {
        !self.loopback() && self.can_receive()
    }

    pub fn receive_external(&mut self, byte: u8) {
        if !self.loopback() {
            self.receive(byte);
        }
    }

    pub fn read(&mut self, index: usize) -> u8 {
        if index < 2 && self.registers[3] & 0x80 != 0 {
            return self.divisor[index];
        }
        match index {
            0 if self.received != 0 => {
                let value = self.receive[0];
                self.receive.copy_within(1..self.received, 0);
                self.received -= 1;
                value
            }
            0 => 0,
            2 => {
                let reason = if self.received != 0 && self.registers[1] & 1 != 0 {
                    0x04
                } else if self.tx_irq && self.registers[1] & 2 != 0 {
                    self.tx_irq = false;
                    0x02
                } else {
                    0x01
                };
                reason | if self.fifo { 0xc0 } else { 0 }
            }
            5 => 0x60 | u8::from(self.received != 0),
            6 => self.modem_status(),
            _ => self.registers[index],
        }
    }

    pub fn write(&mut self, index: usize, value: u8) -> Option<u8> {
        if index < 2 && self.registers[3] & 0x80 != 0 {
            self.divisor[index] = value;
            return None;
        }
        if index == 0 {
            self.tx_irq = true;
            if !self.loopback() {
                return Some(value);
            }
            self.receive(value);
        } else if index == 2 {
            self.fifo = value & 1 != 0;
            if value & 2 != 0 {
                self.received = 0;
            }
        } else {
            if index == 1 && value & !self.registers[1] & 2 != 0 {
                self.tx_irq = true;
            }
            self.registers[index] = value;
        }
        None
    }

    fn loopback(&self) -> bool {
        self.registers[4] & 0x10 != 0
    }

    fn can_receive(&self) -> bool {
        let capacity = if self.fifo { self.receive.len() } else { 1 };
        self.received < capacity
    }

    fn receive(&mut self, byte: u8) {
        if self.can_receive() {
            self.receive[self.received] = byte;
            self.received += 1;
        }
    }

    fn modem_status(&self) -> u8 {
        let control = self.registers[4];
        if !self.loopback() {
            0xb0
        } else {
            (control & 1) << 5 | (control & 2) << 3 | (control & 0x0c) << 4
        }
    }
}
