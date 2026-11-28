mod startup;

use core::fmt::Write;

use crate::{
    memory::{GuestRam, GuestRole, STORAGE_MAILBOX_GPA, STORAGE_MAILBOX_SIZE},
    serial::Serial,
    virtio::{BlockMailbox, MAILBOX_SIZE, MailboxMemory},
};

use super::{Registers, Vmcb, clock::timestamp, guest_ram, legacy::Legacy, mmio};

pub(crate) const MMIO_BASE: u64 = 0xf000_1000;
pub(crate) const IRQ: u8 = 11;
const CAPACITY_SECTORS: u64 = 2048;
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

pub(super) fn initialize(tsc_khz: u64, read_only: bool) -> BlockMailbox<'static> {
    let mailbox = memory();
    let mut block = if read_only {
        BlockMailbox::with_read_only(CAPACITY_SECTORS, mailbox, true)
    } else {
        BlockMailbox::new(CAPACITY_SECTORS, mailbox)
    };
    block.set_timeout_ticks(tsc_khz * REQUEST_TIMEOUT_MS);
    block
}

fn memory() -> &'static MailboxMemory {
    let address = GuestRam::for_role(GuestRole::Driver).base + STORAGE_MAILBOX_GPA;
    // SAFETY: Linux loading zeroes this aligned reserved range before either
    // guest runs. The monitor and Driver observe the mailbox protocol.
    unsafe { &*(address as *const MailboxMemory) }
}

pub(super) struct Startup {
    started: u64,
    limit: u64,
}

impl Startup {
    pub(super) fn new(tsc_khz: u64, read_only: bool) -> Self {
        memory().offer_attachment(
            startup::EPOCH,
            FIXTURE_IMAGE_ID,
            CAPACITY_SECTORS * 512,
            read_only,
        );
        Self {
            started: timestamp(),
            limit: tsc_khz * STARTUP_TIMEOUT_MS,
        }
    }

    pub(super) fn state(&self) -> StartupState {
        startup::state(
            self.started,
            timestamp(),
            self.limit,
            memory().acknowledged_epoch(),
        )
    }
}

pub(super) fn poll(device: &mut BlockMailbox<'_>, legacy: &mut Legacy) {
    // SAFETY: This loop owns the application's stopped guest RAM.
    let ram = unsafe { guest_ram(GuestRole::Application, true) };
    if let Err(error) = device.poll(ram, timestamp()) {
        let _ = writeln!(Serial, "SILL_STORAGE_ERROR {error:?}");
    }
    legacy.pic.set_level(IRQ, device.interrupt_pending());
}

pub(super) fn handle(
    device: &mut BlockMailbox<'_>,
    role: GuestRole,
    vmcb: &mut Vmcb,
    registers: &mut Registers,
) -> bool {
    if role != GuestRole::Application || vmcb.exit_code() != 0x400 {
        return false;
    }
    // SAFETY: MMIO decoding uses the stopped application's RAM.
    let ram = unsafe { guest_ram(role, true) };
    mmio::handle(vmcb, registers, ram, device).is_some()
}
