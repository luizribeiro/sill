#[path = "firmware_apic/base.rs"]
mod base;

use crate::memory::GuestRole;

use super::{
    FirmwareRom, Registers, Vmcb,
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
    rom: FirmwareRom,
}

impl FirmwareApic {
    pub(super) fn new(rom: FirmwareRom) -> Self {
        let mut lapic = GuestLapic::linux();
        lapic.stop();
        Self {
            base: base::ApicBase::reset(),
            lapic,
            rom,
        }
    }

    pub(super) fn handle(
        &mut self,
        vmcb: &mut Vmcb,
        regs: &mut Registers,
    ) -> Result<bool, GuestExit> {
        match vmcb.exit_code() {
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
                // SAFETY: This profile has only one stopped firmware vCPU and no device access.
                let ram = unsafe { guest_ram(GuestRole::Single, None) };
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
