mod completion;
mod dispatch;
#[path = "block/pci.rs"]
mod pci;
mod request_chain;
#[cfg(test)]
mod tests;

use super::{
    Error,
    block_request::Request,
    split::{Chain, MAX_QUEUE_SIZE},
    transport::Transport,
};

const BLOCK_DEVICE_ID: u32 = 2;
const READ_ONLY_FEATURE: u64 = 1 << 5;
const FLUSH_FEATURE: u64 = 1 << 9;
const LIMIT_FEATURES: u64 = (1 << 1) | (1 << 2);
const SEGMENT_SIZE: usize = 4096;
const QUEUE: usize = 0;
const SUCCESS: u8 = 0;
const IO_ERROR: u8 = 1;
const UNSUPPORTED: u8 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct RequestId(u64);

pub(super) struct Dispatch<'a> {
    pub(super) id: RequestId,
    pub(super) request: Request,
    pub(super) write_data: Option<&'a [u8]>,
}

pub(super) enum Completion<'a> {
    Read(&'a [u8]),
    BufferedRead(usize),
    Ack,
    IoError,
}

struct Pending {
    id: RequestId,
    request: Request,
    chain: Chain,
    ram: (usize, usize),
}

pub(super) struct Block<const BOUNCE: usize> {
    transport: Transport<1>,
    capacity: u64,
    read_only: bool,
    transfer_limit: usize,
    bounce: [u8; BOUNCE],
    pending: Option<Pending>,
    next_id: u64,
}

impl<const BOUNCE: usize> Block<BOUNCE> {
    pub(super) fn new(capacity_sectors: u64, read_only: bool) -> Self {
        const {
            assert!(BOUNCE >= SEGMENT_SIZE && BOUNCE.is_multiple_of(SEGMENT_SIZE));
            assert!(BOUNCE / SEGMENT_SIZE <= MAX_QUEUE_SIZE as usize - 2);
        }
        let features =
            FLUSH_FEATURE | LIMIT_FEATURES | if read_only { READ_ONLY_FEATURE } else { 0 };
        Self {
            transport: Transport::new(BLOCK_DEVICE_ID, features),
            capacity: capacity_sectors,
            read_only,
            transfer_limit: BOUNCE,
            bounce: [0; BOUNCE],
            pending: None,
            next_id: 0,
        }
    }

    pub(super) fn with_large_read_limit(capacity_sectors: u64, limit: usize) -> Self {
        assert!(limit > BOUNCE && limit.is_multiple_of(SEGMENT_SIZE));
        Self {
            transfer_limit: limit,
            ..Self::new(capacity_sectors, true)
        }
    }

    pub(super) fn needs_external_buffer(&self) -> bool {
        self.transfer_limit > BOUNCE
    }

    pub(super) fn read(&self, offset: u64) -> u32 {
        match offset {
            0x100..=0x107 => (self.capacity >> ((offset - 0x100) * 8)) as u32,
            0x108..=0x10f => {
                let (size, segments) = if self.needs_external_buffer() {
                    (self.transfer_limit, 1)
                } else {
                    (SEGMENT_SIZE, BOUNCE / SEGMENT_SIZE)
                };
                let limits = (size as u64) | (segments as u64) << 32;
                (limits >> ((offset - 0x108) * 8)) as u32
            }
            _ => self.transport.read(offset),
        }
    }

    pub(super) fn write(&mut self, offset: u64, value: u32) {
        self.transport.write(offset, value);
        if !self.transport.active() || !self.transport.queue(QUEUE).ready {
            self.pending = None;
        }
    }

    pub(super) fn interrupt_pending(&self) -> bool {
        self.transport.interrupt_pending()
    }

    pub(super) fn pending_id(&self) -> Option<RequestId> {
        self.pending.as_ref().map(|pending| pending.id)
    }

    pub(super) fn check_pending_ram(&self, ram: &[u8]) -> Result<(), Error> {
        match self.pending.as_ref() {
            Some(pending) if pending.ram != ram_identity(ram) => Err(Error::Memory),
            _ => Ok(()),
        }
    }

    pub(super) fn read_buffer(&mut self) -> &mut [u8] {
        &mut self.bounce
    }
}

fn ram_identity(ram: &[u8]) -> (usize, usize) {
    (ram.as_ptr() as usize, ram.len())
}
