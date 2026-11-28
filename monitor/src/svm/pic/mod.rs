mod chip;

use chip::Chip;

const CASCADE: u8 = 2;

pub struct Pic {
    master: Chip,
    slave: Chip,
}

impl Pic {
    pub const fn new() -> Self {
        Self {
            master: Chip::new(0x08),
            slave: Chip::new(0x70),
        }
    }

    fn master_request(&self) -> u8 {
        self.master.request
            | (u8::from(self.slave.pending(self.slave.request).is_some()) << CASCADE)
    }

    pub fn raise(&mut self, irq: u8) {
        self.set_level(irq, true);
    }

    pub fn set_level(&mut self, irq: u8, active: bool) {
        let (request, bit) = match irq {
            0..=1 | 3..=7 => (&mut self.master.request, 1 << irq),
            8..=15 => (&mut self.slave.request, 1 << (irq - 8)),
            _ => return,
        };
        *request &= !bit;
        if active {
            *request |= bit;
        }
    }

    pub fn accept_vector(&mut self) -> Option<u8> {
        let irq = self.master.pending(self.master_request())?;
        if irq == CASCADE {
            let slave_irq = self.slave.pending(self.slave.request)?;
            self.master.accept(CASCADE);
            self.slave.accept(slave_irq);
            Some(self.slave.vector + slave_irq)
        } else {
            self.master.accept(irq);
            Some(self.master.vector + irq)
        }
    }

    pub fn read(&self, port: u16) -> Option<u8> {
        match port {
            0x20 => Some(self.master.read_command(self.master_request())),
            0x21 => Some(self.master.mask),
            0xa0 => Some(self.slave.read_command(self.slave.request)),
            0xa1 => Some(self.slave.mask),
            _ => None,
        }
    }

    pub fn write(&mut self, port: u16, value: u8) -> Option<()> {
        match port {
            0x20 => self.master.write_command(value),
            0x21 => self.master.write_data(value),
            0xa0 => self.slave.write_command(value),
            0xa1 => self.slave.write_data(value),
            _ => return None,
        }
        Some(())
    }
}

#[cfg(test)]
mod tests;
