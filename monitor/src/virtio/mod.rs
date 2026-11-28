mod dma;
mod mmio;
mod packet;
mod split;

use split::Queue;

const RX: usize = 0;
const TX: usize = 1;
const HEADER_SIZE: usize = 12;
const USED_INTERRUPT: u32 = 1;
const CONFIG_INTERRUPT: u32 = 2;
const READY_STATUS: u32 = 0x0f;
const DRIVER_OK: u32 = 4;
const FEATURES_OK: u32 = 8;
const DEVICE_NEEDS_RESET: u32 = 64;
const DRIVER_FAILED: u32 = 128;
const VERSION_1_FEATURE: u64 = 1 << 32;
const FEATURES: u64 = (1 << 5) | VERSION_1_FEATURE;

pub const NET_MMIO_BASE: u64 = 0xf000_0000;
pub const NET_MMIO_SIZE: u64 = 4096;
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
    queues: [Queue; 2],
    queue_select: u32,
    device_select: u32,
    driver_select: u32,
    driver_features: u64,
    invalid_features: bool,
    interrupt: u32,
    status: u32,
}

impl Net {
    pub fn new(mac: [u8; 6]) -> Self {
        Self {
            mac,
            queues: [Queue::default(); 2],
            queue_select: 0,
            device_select: 0,
            driver_select: 0,
            driver_features: 0,
            invalid_features: false,
            interrupt: 0,
            status: 0,
        }
    }

    pub fn interrupt_pending(&self) -> bool {
        self.interrupt != 0
    }

    fn active(&self) -> bool {
        self.status & (READY_STATUS | DEVICE_NEEDS_RESET | DRIVER_FAILED) == READY_STATUS
    }

    fn write_status(&mut self, value: u32) {
        if value == 0 {
            *self = Self::new(self.mac);
            return;
        }
        let mut status = self.status | (value & (READY_STATUS | DRIVER_FAILED));
        if self.invalid_features
            || self.driver_features & !FEATURES != 0
            || self.driver_features & VERSION_1_FEATURE == 0
        {
            status &= !(FEATURES_OK | DRIVER_OK);
        }
        if status & (FEATURES_OK | DEVICE_NEEDS_RESET) != FEATURES_OK {
            status &= !DRIVER_OK;
        }
        self.status = status;
    }

    fn accept<T>(&mut self, result: Result<T, Error>) -> Result<T, Error> {
        if result.is_err() {
            self.status |= DEVICE_NEEDS_RESET;
            self.interrupt |= CONFIG_INTERRUPT;
        }
        result
    }
}
