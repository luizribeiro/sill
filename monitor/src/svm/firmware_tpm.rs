use super::{FirmwareRole, FirmwareRom, Registers, Vmcb, guest_ram, mmio, mmio_decode::Access};

const TPM_ACCESS: u64 = 0xfed4_0000;

struct Absent;

impl mmio::Device for Absent {
    const BASE: u64 = TPM_ACCESS;

    fn valid_access(&self, offset: u64, access: &Access) -> bool {
        offset == 0 && access.width == 1 && !access.write
    }

    fn read(&self, _offset: u64) -> u32 {
        0xff
    }

    fn write(&mut self, _offset: u64, _value: u32) {}
}

pub(super) fn handle(
    vmcb: &mut Vmcb,
    regs: &mut Registers,
    owner: FirmwareRole,
    rom: FirmwareRom,
) -> bool {
    const GUEST_DATA_READ: u64 = 1 << 32;
    const USER: u64 = 1 << 2;
    if vmcb.exit_code() != 0x400
        || vmcb.exit_info1() & !USER != GUEST_DATA_READ
        || vmcb.exit_info2() != TPM_ACCESS
        || !vmcb.is_long64()
        || vmcb.cpl() != 0
    {
        return false;
    }
    // SAFETY: Only the stopped firmware vCPU can access this private RAM window.
    let ram = unsafe { guest_ram(owner.owner(), None) };
    mmio::handle_in(vmcb, regs, ram, Some(rom), &mut Absent).is_some()
}
