use super::{
    Registers, Vmcb, mmio,
    mmio_decode::Access,
    smp::{self, AppCpu, Effect, GuestLapic, LAPIC_BASE},
};

struct Device<'a> {
    lapic: &'a mut GuestLapic,
    cpu: AppCpu,
    effect: Effect,
}

impl mmio::Device for Device<'_> {
    const BASE: u64 = LAPIC_BASE;

    fn valid_access(&self, offset: u64, access: &Access) -> bool {
        smp::register(LAPIC_BASE + offset, access.width).is_some()
            && (!access.write || offset != 0x20)
    }

    fn read(&self, offset: u64) -> u32 {
        self.lapic.read(self.cpu, LAPIC_BASE + offset, 4).unwrap()
    }

    fn write(&mut self, offset: u64, value: u32) {
        self.effect = self
            .lapic
            .write(self.cpu, LAPIC_BASE + offset, 4, value)
            .unwrap();
    }
}

pub(super) fn handle(
    lapic: &mut GuestLapic,
    cpu: AppCpu,
    vmcb: &mut Vmcb,
    registers: &mut Registers,
    ram: &[u8],
) -> Option<Effect> {
    const DATA_ACCESS: u64 = (1 << 1) | (1 << 2);
    if vmcb.exit_code() != 0x400 || vmcb.exit_info1() & !DATA_ACCESS != 1 << 32 {
        return None;
    }
    let mut device = Device {
        lapic,
        cpu,
        effect: Effect::Ignored,
    };
    mmio::handle(vmcb, registers, ram, &mut device)?;
    Some(device.effect)
}
