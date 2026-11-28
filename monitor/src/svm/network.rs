use core::{fmt::Write, slice};

use crate::{
    memory::{GUEST_SIZE, GuestRam, GuestRole},
    serial::Serial,
};

use super::{Registers, Vmcb, legacy::Legacy, mmio, net_link::NetLink, tables, upstream};

pub(super) struct Network {
    link: NetLink,
    upstream: upstream::Upstream,
}

impl Network {
    pub fn discover() -> Option<Self> {
        let upstream = upstream::Upstream::discover()?;
        if upstream.irq() == virtual_irq(GuestRole::Driver) {
            return None;
        }
        Some(Self {
            link: NetLink::new(),
            upstream,
        })
    }

    pub fn upstream_ports(&self) -> (u16, u16) {
        let base = self.upstream.io_base();
        (base, base + upstream::IO_SIZE - 1)
    }

    pub fn poll(&mut self, role: GuestRole, legacy: &mut Legacy) {
        // SAFETY: Both distinct RAM ranges are reserved and guests are stopped on this CPU.
        let ram = unsafe {
            [
                guest_ram(GuestRole::Driver),
                guest_ram(GuestRole::Application),
            ]
        };
        for result in self.link.service(ram) {
            if let Err(error) = result {
                let _ = writeln!(Serial, "SILL_NET_ERROR {error:?}");
            }
        }
        legacy.pic.set_level(
            virtual_irq(role),
            self.link.interface(role.slot()).interrupt_pending(),
        );
        if role == GuestRole::Driver {
            legacy
                .pic
                .set_level(self.upstream.irq(), self.upstream.interrupt_pending());
        }
    }

    pub fn handle(&mut self, role: GuestRole, vmcb: &mut Vmcb, registers: &mut Registers) -> bool {
        match vmcb.exit_code() {
            0x400 => {
                // SAFETY: Only this vCPU's stopped, monitor-owned RAM is used for decoding.
                let ram = unsafe { guest_ram(role) };
                mmio::handle(vmcb, registers, ram, self.link.interface(role.slot())).is_some()
            }
            0x7b if role == GuestRole::Driver => self.handle_pci(vmcb).is_some(),
            _ => false,
        }
    }

    fn handle_pci(&mut self, vmcb: &mut Vmcb) -> Option<()> {
        let io = super::io::IoExit::decode(vmcb.exit_info1())?;
        let value = if io.input {
            self.upstream.config_read(io.port, io.width)?
        } else {
            let prior = self.upstream.io_enabled();
            self.upstream
                .config_write(io.port, io.width, vmcb.rax() as u32)?;
            let enabled = self.upstream.io_enabled();
            if enabled != prior {
                tables::set_driver_ports(self.upstream_ports(), enabled);
            }
            0
        };
        vmcb.finish_io(io, value);
        Some(())
    }
}

pub(crate) fn virtual_irq(role: GuestRole) -> u8 {
    match role {
        GuestRole::Driver => 5,
        _ => 10,
    }
}

unsafe fn guest_ram(role: GuestRole) -> &'static mut [u8] {
    let base = GuestRam::for_role(role).base;
    // SAFETY: The caller guarantees that the selected guest is suspended and RAM is exclusively borrowed.
    unsafe { slice::from_raw_parts_mut(base as *mut u8, GUEST_SIZE) }
}
