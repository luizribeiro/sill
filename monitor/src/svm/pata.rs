use core::arch::{
    asm,
    x86_64::{__cpuid_count, CpuidResult},
};

const PIC_COMMAND: u16 = 0x20;
const PIC_MASK: u16 = 0x21;
const OUTER_IRQ: u8 = 5;
pub(super) const DRIVER_IRQ: u8 = 14;
pub(super) const PORTS: [(u16, u16); 2] = [(0x1f0, 0x1f7), (0x3f6, 0x3f6)];

pub(super) struct Pata(());

impl Pata {
    pub(super) fn initialize() -> Self {
        let features = __cpuid_count(1, 0);
        let vendor = __cpuid_count(0x4000_0000, 0);
        assert!(
            tcg_cpuid(features.ecx, vendor),
            "sill.block.disk requires QEMU TCG"
        );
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

fn tcg_cpuid(features: u32, vendor: CpuidResult) -> bool {
    features & (1 << 31) != 0
        && vendor.eax >= 0x4000_0000
        && vendor.ebx.to_le_bytes() == *b"TCGT"
        && vendor.ecx.to_le_bytes() == *b"CGTC"
        && vendor.edx.to_le_bytes() == *b"GTCG"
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

#[cfg(test)]
#[test]
fn requires_tcg_identity_and_hypervisor_bit() {
    let mut vendor = CpuidResult {
        eax: 0x4000_0001,
        ebx: u32::from_le_bytes(*b"TCGT"),
        ecx: u32::from_le_bytes(*b"CGTC"),
        edx: u32::from_le_bytes(*b"GTCG"),
    };
    assert!(tcg_cpuid(1 << 31, vendor));
    assert!(!tcg_cpuid(0, vendor));
    vendor.edx = 0;
    assert!(!tcg_cpuid(1 << 31, vendor));
}
