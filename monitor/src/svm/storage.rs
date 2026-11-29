mod startup;

use core::{cell::Cell, fmt::Write};

use crate::{
    boot_options::block_geometry::DiskGeometry,
    memory::{GuestRam, GuestRole, STORAGE_MAILBOX_SIZE, storage_layout::MailboxLayout},
    serial::Serial,
    virtio::{BlockMailbox, MAILBOX_SIZE, MailboxMemory},
};

use super::{Registers, Vmcb, clock::timestamp, guest_ram, legacy::Legacy, mmio};

pub(crate) const MMIO_BASE: u64 = 0xf000_1000;
pub(crate) const IRQ: u8 = 11;
const REQUEST_TIMEOUT_MS: u64 = 30_000;
const STARTUP_TIMEOUT_MS: u64 = 45_000;
const FIXTURE_IMAGE_ID: u64 = 1;

pub(super) use startup::State as StartupState;

const _: () = assert!(STORAGE_MAILBOX_SIZE == MAILBOX_SIZE);

impl mmio::Device for BlockMailbox<'_> {
    const BASE: u64 = MMIO_BASE;

    fn read(&self, offset: u64) -> u32 {
        self.read(offset)
    }

    fn write(&mut self, offset: u64, value: u32) {
        self.write(offset, value);
    }
}

pub(super) struct Ports([Option<BlockMailbox<'static>>; 2]);

impl Ports {
    pub(super) fn new(
        tsc_khz: u64,
        layout: MailboxLayout,
        read_only: [bool; 2],
        geometry: [DiskGeometry; 2],
        firmware_application: bool,
    ) -> Self {
        let applications = [GuestRole::Application, GuestRole::ApplicationPeer];
        Self(core::array::from_fn(|index| {
            let mailbox = memory(layout, applications[index])?;
            let mut block = if firmware_application && index == 0 {
                assert!(read_only[index]);
                BlockMailbox::for_firmware_read_only(geometry[index].sectors(), mailbox)
            } else if read_only[index] {
                BlockMailbox::with_read_only(geometry[index].sectors(), mailbox, true)
            } else {
                BlockMailbox::new(geometry[index].sectors(), mailbox)
            };
            block.set_timeout_ticks(tsc_khz * REQUEST_TIMEOUT_MS);
            Some(block)
        }))
    }

    pub(super) fn by_role(&mut self, role: GuestRole) -> Option<&mut BlockMailbox<'static>> {
        if !role.is_application() {
            return None;
        }
        self.0[role.slot() - GuestRole::Application.slot()].as_mut()
    }
}

fn memory(layout: MailboxLayout, role: GuestRole) -> Option<&'static MailboxMemory> {
    let range = layout.range(role)?;
    let address = GuestRam::for_role(GuestRole::Driver).base + range.start;
    // SAFETY: Linux loading zeroes this aligned reserved range before either
    // guest runs. The monitor and Driver observe the mailbox protocol.
    Some(unsafe { &*(address as *const MailboxMemory) })
}

pub(super) struct Startup {
    started: u64,
    limit: u64,
    read_only: bool,
    geometry: DiskGeometry,
    offered: Cell<bool>,
    mailbox: &'static MailboxMemory,
}

impl Startup {
    pub(super) fn new(
        tsc_khz: u64,
        layout: MailboxLayout,
        role: GuestRole,
        read_only: bool,
        geometry: DiskGeometry,
        select: bool,
    ) -> Option<Self> {
        let startup = Self {
            started: timestamp(),
            limit: tsc_khz * STARTUP_TIMEOUT_MS,
            read_only,
            geometry,
            offered: Cell::new(false),
            mailbox: memory(layout, role)?,
        };
        if !select {
            let id = if role == GuestRole::ApplicationPeer {
                2
            } else {
                FIXTURE_IMAGE_ID
            };
            startup.offer(id);
        }
        Some(startup)
    }

    fn offer(&self, image: u64) {
        self.mailbox
            .offer_attachment(startup::EPOCH, image, self.geometry.bytes(), self.read_only);
        self.offered.set(true);
    }

    pub(super) fn state(&self) -> StartupState {
        let now = timestamp();
        let mailbox = self.mailbox;
        let (acknowledged, selected) = if self.offered.get() {
            (mailbox.acknowledged_epoch(), 0)
        } else {
            (0, mailbox.selected_image())
        };
        let (state, offer) = startup::decide(self.started, now, self.limit, acknowledged, selected);
        if let Some(image) = offer {
            self.offer(image);
        }
        if state == StartupState::Ready {
            mailbox.accept_attachment(startup::EPOCH);
        }
        state
    }
}

pub(super) fn poll(ports: &mut Ports, role: GuestRole, legacy: &mut Legacy) {
    let Some(device) = ports.by_role(role) else {
        return;
    };
    // SAFETY: This loop owns the application's stopped guest RAM.
    let ram = unsafe { guest_ram(role, None) };
    if let Err(error) = device.poll(ram, timestamp()) {
        let _ = writeln!(Serial, "SILL_STORAGE_ERROR {error:?}");
    }
    legacy.pic.set_level(IRQ, device.interrupt_pending());
}

pub(super) fn handle(
    ports: &mut Ports,
    role: GuestRole,
    vmcb: &mut Vmcb,
    registers: &mut Registers,
) -> bool {
    if vmcb.exit_code() != 0x400 {
        return false;
    }
    let Some(device) = ports.by_role(role) else {
        return false;
    };
    // SAFETY: MMIO decoding uses the stopped application's RAM.
    let ram = unsafe { guest_ram(role, None) };
    mmio::handle(vmcb, registers, ram, device).is_some()
}
