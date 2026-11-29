use crate::memory::GuestRole;

use super::{Registers, Vmcb, guest_ram, mmio, mmio_decode::Access};

const FCH_RESET_STATUS: u64 = 0xfed8_03c0;

struct Absent;

impl mmio::Device for Absent {
    const BASE: u64 = FCH_RESET_STATUS;

    fn valid_access(&self, offset: u64, access: &Access) -> bool {
        offset == 0 && access.width == 4 && !access.write
    }

    fn read(&self, _offset: u64) -> u32 {
        u32::MAX
    }

    fn write(&mut self, _offset: u64, _value: u32) {}
}

pub(super) fn handle(vmcb: &mut Vmcb, registers: &mut Registers) -> bool {
    const GUEST_DATA_READ: u64 = 1 << 32;
    const USER: u64 = 1 << 2;
    if vmcb.exit_code() != 0x400
        || vmcb.exit_info1() & !USER != GUEST_DATA_READ
        || vmcb.exit_info2() != FCH_RESET_STATUS
        || !vmcb.is_long64()
        || vmcb.cpl() != 0
    {
        return false;
    }
    // SAFETY: The stopped single Linux guest has an exclusive eager RAM window.
    let ram = unsafe { guest_ram(GuestRole::Single, None) };
    mmio::handle(vmcb, registers, ram, &mut Absent).is_some()
}
