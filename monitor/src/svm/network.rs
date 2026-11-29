use core::fmt::Write;

use crate::{
    memory::{GuestRole, storage_layout::MailboxLayout},
    serial::Serial,
    virtio::{NET_MMIO_BASE, Net},
};

use super::{
    Registers, Vmcb, guest_ram, legacy::Legacy, mmio, net_link::NetLink, tables, upstream,
};

pub(super) struct Network {
    link: NetLink,
    upstream: upstream::Upstream,
    storage_mailbox: Option<MailboxLayout>,
    concurrent_applications: bool,
}

impl mmio::Device for Net {
    const BASE: u64 = NET_MMIO_BASE;

    fn read(&self, offset: u64) -> u32 {
        self.read(offset)
    }

    fn write(&mut self, offset: u64, value: u32) {
        self.write(offset, value);
    }
}

impl Network {
    pub fn discover(
        storage_mailbox: Option<MailboxLayout>,
        concurrent_applications: bool,
    ) -> Option<Self> {
        let upstream = upstream::Upstream::discover(virtual_irq(GuestRole::Driver))?;
        Some(Self {
            link: NetLink::new(),
            upstream,
            storage_mailbox,
            concurrent_applications,
        })
    }

    pub fn upstream_ports(&self) -> (u16, u16) {
        let base = self.upstream.io_base();
        (base, base + upstream::IO_SIZE - 1)
    }

    pub fn poll(
        &mut self,
        role: GuestRole,
        legacy: &mut Legacy,
        runnable: impl Fn(GuestRole) -> bool,
    ) {
        let ram = [
            GuestRole::Driver,
            GuestRole::Application,
            GuestRole::ApplicationPeer,
        ]
        .map(|role| {
            let present = role != GuestRole::ApplicationPeer || self.concurrent_applications;
            (present && runnable(role)).then(|| {
                // SAFETY: The eager guests have distinct reserved RAM and none is executing.
                unsafe { guest_ram(role, self.storage_mailbox) }
            })
        });
        for result in self.link.service(ram, self.concurrent_applications) {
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
                let ram = unsafe { guest_ram(role, self.storage_mailbox) };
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
