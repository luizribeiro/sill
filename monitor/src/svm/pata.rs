use core::arch::asm;

use super::platform;

const PIC_COMMAND: u16 = 0x20;
const PIC_MASK: u16 = 0x21;
const SLAVE_MASK: u16 = 0xa1;
const MASK_ALL: u8 = u8::MAX;
const INTERRUPT_FLAG: u64 = 1 << 9;
const OUTER_IRQ: u8 = 5;
pub(super) const DRIVER_IRQ: u8 = 14;
pub(super) const PORTS: [(u16, u16); 2] = [(0x1f0, 0x1f7), (0x3f6, 0x3f6)];

pub(super) struct Pata {
    preemptive: bool,
}

impl Pata {
    pub(super) fn initialize(preemptive: bool) -> Self {
        assert!(platform::is_qemu_tcg(), "Driver PATA requires QEMU TCG");
        if preemptive {
            assert_eq!(input(PIC_MASK), MASK_ALL);
            assert_eq!(input(SLAVE_MASK), MASK_ALL);
        } else {
            output(PIC_MASK, !(1 << OUTER_IRQ));
        }
        Self { preemptive }
    }

    pub(super) fn take_interrupt(&self) -> bool {
        if !self.preemptive {
            return take_irq();
        }
        // The LAPIC quantum owns physical interrupt exits while the vCPU runs.
        // Poll the PIC with host IF clear, then mask it again before VMRUN.
        assert!(!interrupts_enabled());
        output(PIC_MASK, !(1 << OUTER_IRQ));
        let received = take_irq();
        output(PIC_MASK, MASK_ALL);
        received
    }
}

fn take_irq() -> bool {
    output(PIC_COMMAND, 0x0c);
    let irq = input(PIC_COMMAND);
    if irq != 0x80 | OUTER_IRQ {
        return false;
    }
    output(PIC_COMMAND, 0x60 | OUTER_IRQ);
    true
}

fn interrupts_enabled() -> bool {
    let flags: u64;
    // SAFETY: The current stack has room for one temporary word.
    unsafe { asm!("pushfq", "pop {}", out(reg) flags, options(preserves_flags)) };
    flags & INTERRUPT_FLAG != 0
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
