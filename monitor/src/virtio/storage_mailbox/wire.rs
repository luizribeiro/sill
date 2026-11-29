use core::{
    mem::{offset_of, size_of},
    sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering},
};

pub const CONTROL_SIZE: usize = 0x1000;
pub const PAYLOAD_SIZE: usize = 65536;
pub const MAILBOX_SIZE: usize = CONTROL_SIZE + PAYLOAD_SIZE;

pub(super) const IDLE: u32 = 0;
pub(super) const REQUEST: u32 = 1;
pub(super) const RESPONSE: u32 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Header {
    pub op: u32,
    pub ticket: u64,
    pub offset: u64,
    pub len: u32,
}

#[repr(C, align(4096))]
pub struct MailboxMemory {
    pub(super) state: AtomicU32,
    op: AtomicU32,
    ticket: AtomicU64,
    offset: AtomicU64,
    len: AtomicU32,
    pub(super) status: AtomicU32,
    offer_epoch: AtomicU64,
    attachment_image: AtomicU64,
    attachment_capacity: AtomicU64,
    attachment_flags: AtomicU32,
    attachment_version: AtomicU32,
    acknowledged_epoch: AtomicU64,
    selected_image: AtomicU64,
    accepted_epoch: AtomicU64,
    reserved: [u8; CONTROL_SIZE - 0x58],
    payload: [AtomicU8; PAYLOAD_SIZE],
}

const _: () = {
    assert!(offset_of!(MailboxMemory, state) == 0);
    assert!(offset_of!(MailboxMemory, op) == 4);
    assert!(offset_of!(MailboxMemory, ticket) == 8);
    assert!(offset_of!(MailboxMemory, offset) == 16);
    assert!(offset_of!(MailboxMemory, len) == 24);
    assert!(offset_of!(MailboxMemory, status) == 28);
    assert!(offset_of!(MailboxMemory, offer_epoch) == 0x20);
    assert!(offset_of!(MailboxMemory, attachment_image) == 0x28);
    assert!(offset_of!(MailboxMemory, attachment_capacity) == 0x30);
    assert!(offset_of!(MailboxMemory, attachment_flags) == 0x38);
    assert!(offset_of!(MailboxMemory, attachment_version) == 0x3c);
    assert!(offset_of!(MailboxMemory, acknowledged_epoch) == 0x40);
    assert!(offset_of!(MailboxMemory, selected_image) == 0x48);
    assert!(offset_of!(MailboxMemory, accepted_epoch) == 0x50);
    assert!(offset_of!(MailboxMemory, payload) == CONTROL_SIZE);
    assert!(size_of::<MailboxMemory>() == MAILBOX_SIZE);
};

impl MailboxMemory {
    #[cfg(test)]
    pub const fn new() -> Self {
        Self {
            state: AtomicU32::new(IDLE.to_le()),
            op: AtomicU32::new(0),
            ticket: AtomicU64::new(0),
            offset: AtomicU64::new(0),
            len: AtomicU32::new(0),
            status: AtomicU32::new(0),
            offer_epoch: AtomicU64::new(0),
            attachment_image: AtomicU64::new(0),
            attachment_capacity: AtomicU64::new(0),
            attachment_flags: AtomicU32::new(0),
            attachment_version: AtomicU32::new(0),
            acknowledged_epoch: AtomicU64::new(0),
            selected_image: AtomicU64::new(0),
            accepted_epoch: AtomicU64::new(0),
            reserved: [0; CONTROL_SIZE - 0x58],
            payload: [const { AtomicU8::new(0) }; PAYLOAD_SIZE],
        }
    }

    /// Publishes one monitor-owned offer before starting the Application.
    pub fn offer_attachment(&self, epoch: u64, image: u64, capacity: u64, read_only: bool) {
        assert!(epoch != 0 && self.offer_epoch.load(Ordering::Relaxed) == 0);
        self.attachment_image
            .store(image.to_le(), Ordering::Relaxed);
        self.attachment_capacity
            .store(capacity.to_le(), Ordering::Relaxed);
        self.attachment_flags
            .store(u32::from(read_only).to_le(), Ordering::Relaxed);
        self.attachment_version
            .store(1u32.to_le(), Ordering::Relaxed);
        self.offer_epoch.store(epoch.to_le(), Ordering::Release);
    }

    /// Reads the Driver-owned selection field. Zero leaves the image unselected.
    pub fn selected_image(&self) -> u64 {
        u64::from_le(self.selected_image.load(Ordering::Acquire))
    }

    /// Publishes the monitor's acceptance of the Driver's claim before App runs.
    pub fn accept_attachment(&self, epoch: u64) {
        self.accepted_epoch.store(epoch.to_le(), Ordering::Release);
    }

    pub fn acknowledged_epoch(&self) -> u64 {
        u64::from_le(self.acknowledged_epoch.load(Ordering::Acquire))
    }

    pub(super) fn header(&self) -> Header {
        Header {
            op: u32::from_le(self.op.load(Ordering::Relaxed)),
            ticket: u64::from_le(self.ticket.load(Ordering::Relaxed)),
            offset: u64::from_le(self.offset.load(Ordering::Relaxed)),
            len: u32::from_le(self.len.load(Ordering::Relaxed)),
        }
    }

    pub(super) fn write_header(&self, header: Header) {
        self.op.store(header.op.to_le(), Ordering::Relaxed);
        self.ticket.store(header.ticket.to_le(), Ordering::Relaxed);
        self.offset.store(header.offset.to_le(), Ordering::Relaxed);
        self.len.store(header.len.to_le(), Ordering::Relaxed);
        self.status.store(0, Ordering::Relaxed);
    }

    pub(super) fn write_payload(&self, input: &[u8]) {
        for (target, &byte) in self.payload.iter().zip(input) {
            target.store(byte, Ordering::Relaxed);
        }
    }

    pub(super) fn read_payload(&self, output: &mut [u8]) {
        for (target, byte) in output.iter_mut().zip(&self.payload) {
            *target = byte.load(Ordering::Relaxed);
        }
    }
}
