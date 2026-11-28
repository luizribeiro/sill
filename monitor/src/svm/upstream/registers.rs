use super::assignment::Assignment;
use super::{BAR_SIZE, CONFIG_ENABLE, IO_ENABLE, NIC_BDF, NIC_ID};

pub(super) struct Registers {
    io_enabled: bool,
    bar_probe: bool,
}

impl Registers {
    pub(super) fn io_enabled(&self) -> bool {
        self.io_enabled
    }

    pub(super) fn new() -> Self {
        Self {
            io_enabled: true,
            bar_probe: false,
        }
    }

    pub(super) fn read(&self, address: u32, assignment: Assignment) -> u32 {
        match (address & 0xffff_ff00, address as u8) {
            (CONFIG_ENABLE, 0) => 0x1237_8086,
            (CONFIG_ENABLE, 8) => 0x0600_0000,
            (CONFIG_ENABLE, _) => 0,
            (bdf, offset) if bdf == CONFIG_ENABLE | NIC_BDF => match offset {
                0 => NIC_ID,
                4 => u32::from(self.io_enabled),
                8 => 0x0200_0000,
                0x10 if self.bar_probe => !(BAR_SIZE - 1) | 1,
                0x10 => u32::from(assignment.io_base) | 1,
                0x3c => 0x100 | u32::from(assignment.irq),
                _ => 0,
            },
            _ => u32::MAX,
        }
    }

    pub(super) fn write(&mut self, address: u32, width: u8, bits: u32) {
        if address & 0xffff_ff00 != CONFIG_ENABLE | NIC_BDF {
            return;
        }
        match address as u8 {
            4 => self.io_enabled = bits & IO_ENABLE != 0,
            0x10 if width == 4 => self.bar_probe = bits == u32::MAX,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASSIGNMENT: Assignment = Assignment {
        io_base: 0xc000,
        irq: 10,
    };
    const NIC: u32 = CONFIG_ENABLE | NIC_BDF;

    #[test]
    fn exposes_only_selected_nic_and_read_only_host_bridge() {
        let mut registers = Registers::new();
        assert_eq!(
            registers.read(CONFIG_ENABLE | (6 << 11), ASSIGNMENT),
            u32::MAX
        );
        registers.write(CONFIG_ENABLE, 4, 0);
        assert_eq!(registers.read(CONFIG_ENABLE, ASSIGNMENT), 0x1237_8086);
        assert_eq!(registers.read(NIC, ASSIGNMENT), NIC_ID);
        assert_eq!(registers.read(NIC | 0x3c, ASSIGNMENT), 0x10a);
    }

    #[test]
    fn supports_sizing_without_relocation_and_rejects_bus_mastering() {
        let mut registers = Registers::new();
        registers.write(NIC | 0x10, 4, u32::MAX);
        assert_eq!(registers.read(NIC | 0x10, ASSIGNMENT), 0xffff_ff01);
        registers.write(NIC | 0x10, 4, 0xe001);
        assert_eq!(registers.read(NIC | 0x10, ASSIGNMENT), 0xc001);
        registers.write(NIC | 4, 2, 0x107);
        assert_eq!(registers.read(NIC | 4, ASSIGNMENT), 1);
        registers.write(NIC | 4, 1, 0);
        assert_eq!(registers.read(NIC | 4, ASSIGNMENT), 0);
    }
}
