#[cfg(test)]
mod block;
#[cfg(test)]
mod block_request;
mod dma;
mod packet;
mod split;
#[cfg(test)]
mod storage_block;
#[cfg(test)]
#[allow(dead_code)]
mod storage_mailbox;
mod transport;

#[cfg(test)]
pub use storage_block::BlockMailbox;
#[cfg(test)]
pub use storage_mailbox::{MAILBOX_SIZE, MailboxMemory};
use transport::Transport;

const RX: usize = 0;
const TX: usize = 1;
const HEADER_SIZE: usize = 12;
const MAC_FEATURE: u64 = 1 << 5;
const NET_DEVICE_ID: u32 = 1;

pub const NET_MMIO_BASE: u64 = 0xf000_0000;
pub const MMIO_PAGE_SIZE: u64 = 4096;
pub const MAX_PACKET_SIZE: usize = 1522;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Memory,
    Queue,
    Descriptor,
    PacketSize,
}

pub struct Net {
    mac: [u8; 6],
    transport: Transport<2>,
}

impl Net {
    pub fn new(mac: [u8; 6]) -> Self {
        Self {
            mac,
            transport: Transport::new(NET_DEVICE_ID, MAC_FEATURE),
        }
    }

    pub fn read(&self, offset: u64) -> u32 {
        match offset {
            0x100..=0x105 => {
                let start = (offset - 0x100) as usize;
                let bytes = &self.mac[start..];
                let mut value = [0; 4];
                let len = bytes.len().min(value.len());
                value[..len].copy_from_slice(&bytes[..len]);
                u32::from_le_bytes(value)
            }
            _ => self.transport.read(offset),
        }
    }

    pub fn write(&mut self, offset: u64, value: u32) {
        self.transport.write(offset, value);
    }

    pub fn interrupt_pending(&self) -> bool {
        self.transport.interrupt_pending()
    }
}
