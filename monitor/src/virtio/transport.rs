mod mmio;

use super::{Error, split::Queue};

const USED_INTERRUPT: u32 = 1;
const CONFIG_INTERRUPT: u32 = 2;
const READY_STATUS: u32 = 0x0f;
const DRIVER_OK: u32 = 4;
const FEATURES_OK: u32 = 8;
const DEVICE_NEEDS_RESET: u32 = 64;
const DRIVER_FAILED: u32 = 128;
const VERSION_1_FEATURE: u64 = 1 << 32;

pub(super) struct Transport<const N: usize> {
    device_id: u32,
    device_features: u64,
    queues: [Queue; N],
    queue_select: u32,
    device_select: u32,
    driver_select: u32,
    driver_features: u64,
    invalid_features: bool,
    interrupt: u32,
    status: u32,
}

impl<const N: usize> Transport<N> {
    pub(super) fn new(device_id: u32, features: u64) -> Self {
        Self {
            device_id,
            device_features: features | VERSION_1_FEATURE,
            queues: [Queue::default(); N],
            queue_select: 0,
            device_select: 0,
            driver_select: 0,
            driver_features: 0,
            invalid_features: false,
            interrupt: 0,
            status: 0,
        }
    }

    pub(super) fn interrupt_pending(&self) -> bool {
        self.interrupt != 0
    }

    pub(super) fn queue(&self, index: usize) -> &Queue {
        &self.queues[index]
    }

    pub(super) fn active(&self) -> bool {
        self.status & (READY_STATUS | DEVICE_NEEDS_RESET | DRIVER_FAILED) == READY_STATUS
    }
}
