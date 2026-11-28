use core::arch::asm;

use super::platform;

const PIC_COMMAND: u16 = 0x20;
const PIC_MASK: u16 = 0x21;
const OUTER_IRQ: u8 = 5;
pub(super) const DRIVER_IRQ: u8 = 14;
pub(super) const PORTS: [(u16, u16); 2] = [(0x1f0, 0x1f7), (0x3f6, 0x3f6)];

pub(super) struct Pata(());

impl Pata {
    pub(super) fn initialize() -> Self {
        assert!(platform::is_qemu_tcg(), "sill.block.disk requires QEMU TCG");
        output(PIC_MASK, !(1 << OUTER_IRQ));
        Self(())
    }

    pub(super) fn take_interrupt(&self) -> bool {
        output(PIC_COMMAND, 0x0c);
        let irq = input(PIC_COMMAND);
        if irq != 0x80 | OUTER_IRQ {
            return false;
        }
        output(PIC_COMMAND, 0x60 | OUTER_IRQ);
        true
    }
}

fn input(port: u16) -> u8 {
    let value: u8;
    // SAFETY: Callers use the dedicated QEMU PIC after checking TCG identity.
    unsafe { asm!("in al, dx", out("al") value, in("dx") port, options(nomem, nostack)) };
    value
}

fn output(port: u16, value: u8) {
    // SAFETY: Callers use the dedicated QEMU PIC after checking TCG identity.
    unsafe { asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack)) };
}
