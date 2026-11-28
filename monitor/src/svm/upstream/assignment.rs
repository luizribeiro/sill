use core::arch::asm;

use super::{BAR_SIZE, CONFIG_ADDRESS, CONFIG_DATA, CONFIG_ENABLE, IO_ENABLE, NIC_BDF, NIC_ID};

const BUS_MASTER_ENABLE: u32 = 4;

#[derive(Clone, Copy)]
pub(super) struct Assignment {
    pub io_base: u16,
    pub irq: u8,
}

impl Assignment {
    pub(super) fn discover() -> Option<Self> {
        if read_config(0) != NIC_ID {
            return None;
        }
        let assignment = Self::from_config(read_config(0x10), read_config(0x3c))?;
        write_command(IO_ENABLE as u16);
        (read_config(4) & (IO_ENABLE | BUS_MASTER_ENABLE) == IO_ENABLE).then_some(assignment)
    }

    fn from_config(bar: u32, interrupt: u32) -> Option<Self> {
        let io_base = u16::try_from(bar & !1).ok()?;
        let irq = interrupt as u8;
        if bar & (BAR_SIZE - 1) != 1
            || io_base < 0x1000
            || !(3..=15).contains(&irq)
            || ((interrupt >> 8) & 0xff) != 1
        {
            return None;
        }
        Some(Self { io_base, irq })
    }
}

fn read_config(offset: u8) -> u32 {
    let value;
    let address = CONFIG_ENABLE | NIC_BDF | u32::from(offset);
    unsafe {
        asm!("out dx, eax", in("dx") CONFIG_ADDRESS, in("eax") address, options(nomem, nostack));
        asm!("in eax, dx", in("dx") CONFIG_DATA, out("eax") value, options(nomem, nostack));
    }
    value
}

fn write_command(command: u16) {
    let address = CONFIG_ENABLE | NIC_BDF | 4;
    unsafe {
        asm!("out dx, eax", in("dx") CONFIG_ADDRESS, in("eax") address, options(nomem, nostack));
        asm!("out dx, ax", in("dx") CONFIG_DATA, in("ax") command, options(nomem, nostack));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_pio_bar_and_routed_intx() {
        for bar in [0xc000, 0xc003, 0xc021, 1, 0x1_c001] {
            assert!(Assignment::from_config(bar, 0x10a).is_none());
        }
        for interrupt in [0x100, 0x1ff, 0x20a, 0x00a] {
            assert!(Assignment::from_config(0xc001, interrupt).is_none());
        }
        let assignment = Assignment::from_config(0xc001, 0x10a).unwrap();
        assert_eq!(assignment.io_base, 0xc000);
        assert_eq!(assignment.irq, 10);
    }
}
