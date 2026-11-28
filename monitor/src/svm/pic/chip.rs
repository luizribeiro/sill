pub struct Chip {
    pub mask: u8,
    pub request: u8,
    service: u8,
    pub vector: u8,
    initialization: u8,
    read_service: bool,
}

impl Chip {
    pub const fn new(vector: u8) -> Self {
        Self {
            mask: u8::MAX,
            request: 0,
            service: 0,
            vector,
            initialization: 0,
            read_service: false,
        }
    }

    pub fn pending(&self, request: u8) -> Option<u8> {
        let first = (request & !self.mask).trailing_zeros();
        (first < self.service.trailing_zeros()).then_some(first as u8)
    }

    pub fn accept(&mut self, irq: u8) {
        let bit = 1 << irq;
        self.request &= !bit;
        self.service |= bit;
    }

    pub fn read_command(&self, request: u8) -> u8 {
        if self.read_service {
            self.service
        } else {
            request
        }
    }

    pub fn write_command(&mut self, value: u8) {
        if value & 0x10 != 0 {
            *self = Self::new(self.vector);
            self.initialization = 1;
        } else if value & 0x08 != 0 {
            if value & 0x02 != 0 {
                self.read_service = value & 1 != 0;
            }
        } else if value & 0x20 != 0 {
            let irq = if value & 0x40 != 0 {
                u32::from(value & 7)
            } else {
                self.service.trailing_zeros()
            };
            self.service &= !(1u8.checked_shl(irq).unwrap_or(0));
        }
    }

    pub fn write_data(&mut self, value: u8) {
        match self.initialization {
            0 => self.mask = value,
            1 => {
                self.vector = value & 0xf8;
                self.initialization = 2;
            }
            2 => self.initialization = 3,
            _ => self.initialization = 0,
        }
    }
}
