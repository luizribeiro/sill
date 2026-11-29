#[path = "firmware_apic/base.rs"]
mod base;
#[path = "firmware_apic/cpuid.rs"]
mod cpuid;

use core::arch::x86_64::__cpuid_count;

use super::{
    FirmwareRole, FirmwareRom, Registers, Vmcb, clock,
    exits::GuestExit,
    guest_ram,
    smp::{AppCpu, GuestLapic, LAPIC_BASE},
    smp_mmio,
};

const _: () = assert!(base::ADDRESS == LAPIC_BASE);
const APIC_BASE_MSR: u32 = 0x1b;

pub(super) struct FirmwareApic {
    base: base::ApicBase,
    lapic: GuestLapic,
    owner: FirmwareRole,
    rom: FirmwareRom,
}

impl FirmwareApic {
    pub(super) fn new(owner: FirmwareRole, rom: FirmwareRom) -> Self {
        let mut lapic = GuestLapic::linux();
        lapic.stop();
        Self {
            base: base::ApicBase::reset(),
            lapic,
            owner,
            rom,
        }
    }

    pub(super) fn poll(&mut self, vmcb: &mut Vmcb) {
        if self.base.enabled() {
            self.lapic.update_timer(AppCpu::Bsp, clock::timestamp());
            if vmcb.can_inject_irq()
                && let Some(irq) = self.lapic.accept_irq(AppCpu::Bsp)
            {
                vmcb.inject_irq(irq);
            }
        }
    }

    pub(super) fn handle(
        &mut self,
        vmcb: &mut Vmcb,
        regs: &mut Registers,
    ) -> Result<bool, GuestExit> {
        match vmcb.exit_code() {
            0x72 => {
                let function = vmcb.rax() as u32;
                let subleaf = regs.rcx as u32;
                let value = cpuid::single_cpu(
                    function,
                    subleaf,
                    __cpuid_count(function, subleaf),
                    self.base.enabled(),
                );
                vmcb.set_rax(u64::from(value.eax));
                regs.rbx = u64::from(value.ebx);
                regs.rcx = u64::from(value.ecx);
                regs.rdx = u64::from(value.edx);
                vmcb.advance(2);
                Ok(true)
            }
            0x7c if regs.rcx as u32 == APIC_BASE_MSR => {
                if vmcb.exit_info1() == 0 {
                    let value = self.base.read();
                    vmcb.set_rax(u64::from(value as u32));
                    regs.rdx = value >> 32;
                } else {
                    let value = (regs.rdx << 32) | u64::from(vmcb.rax() as u32);
                    if !self.base.write(value) {
                        return Err(GuestExit::Unhandled);
                    }
                }
                vmcb.advance(2);
                Ok(true)
            }
            0x400 if self.base.enabled() && vmcb.is_long64() => {
                // SAFETY: The scheduler stopped the sole vCPU of this firmware RAM window.
                let ram = unsafe { guest_ram(self.owner.owner(), None) };
                let handled = smp_mmio::handle_in(
                    &mut self.lapic,
                    AppCpu::Bsp,
                    vmcb,
                    regs,
                    ram,
                    Some(self.rom),
                )
                .is_some();
                Ok(handled)
            }
            _ => Ok(false),
        }
    }
}
