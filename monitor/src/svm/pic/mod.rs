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
}
