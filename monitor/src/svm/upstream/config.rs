use super::assignment::Assignment;
use super::registers::Registers;
use super::{CONFIG_ADDRESS, CONFIG_DATA, CONFIG_ENABLE};

const ADDRESS_MASK: u32 = CONFIG_ENABLE | 0x00ff_fffc;

pub(super) struct Config {
    address: u32,
    registers: Registers,
}

impl Config {
    pub(super) fn io_enabled(&self) -> bool {
        self.registers.io_enabled()
    }

    pub(super) fn new() -> Self {
        Self {
            address: 0,
            registers: Registers::new(),
        }
    }

    pub(super) fn read(&self, port: u16, width: u8, assignment: Assignment) -> Option<u32> {
        let (register, shift, mask) = config_access(port, width)?;
        let value = if register == CONFIG_ADDRESS {
            self.address
        } else {
            self.registers.read(self.address, assignment)
        };
        Some((value >> shift) & mask)
    }

    pub(super) fn write(&mut self, port: u16, width: u8, value: u32) -> Option<()> {
        let (register, shift, mask) = config_access(port, width)?;
        let bits = (value & mask) << shift;
        if register == CONFIG_ADDRESS {
            self.address = ((self.address & !(mask << shift)) | bits) & ADDRESS_MASK;
        } else if shift == 0 {
            self.registers.write(self.address, width, bits);
        }
        Some(())
    }
}

fn config_access(port: u16, width: u8) -> Option<(u16, u32, u32)> {
    let mask = match width {
        1 => 0xff,
        2 => 0xffff,
        4 => u32::MAX,
        _ => return None,
    };
    let register = port & !3;
    let byte_offset = port & 3;
    if !matches!(register, CONFIG_ADDRESS | CONFIG_DATA) || byte_offset + u16::from(width) > 4 {
        return None;
    }
    Some((register, u32::from(byte_offset) * 8, mask))
}

#[cfg(test)]
mod tests {
    use super::super::NIC_BDF;
    use super::*;

    #[test]
    fn honors_pci_port_widths_and_address_enable() {
        let mut config = Config::new();
        let assignment = Assignment {
            io_base: 0xc000,
            irq: 10,
        };
        assert_eq!(config.read(CONFIG_DATA, 4, assignment), Some(u32::MAX));
        config.write(CONFIG_ADDRESS, 4, CONFIG_ENABLE | NIC_BDF);
        assert_eq!(config.read(CONFIG_DATA, 2, assignment), Some(0x10ec));
        assert_eq!(config.read(CONFIG_DATA + 2, 2, assignment), Some(0x8029));
        assert_eq!(config.read(CONFIG_DATA + 3, 2, assignment), None);
        assert_eq!(config.read(0x80, 1, assignment), None);
        config.write(CONFIG_ADDRESS + 3, 1, 0);
        assert_eq!(config.read(CONFIG_DATA, 4, assignment), Some(u32::MAX));
    }
}
