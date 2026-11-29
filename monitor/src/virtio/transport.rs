mod mmio;
mod pci;
#[cfg(test)]
mod tests;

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

    pub(super) fn negotiated(&self, feature: u64) -> bool {
        self.driver_features & feature == feature
    }

    pub(super) fn complete(
        &mut self,
        index: usize,
        ram: &mut [u8],
        head: u16,
        len: u32,
    ) -> Result<(), Error> {
        let completion = self.queues[index].complete(ram, head, len);
        if self.accept(completion)? {
            self.interrupt |= USED_INTERRUPT;
        }
        Ok(())
    }

    pub(super) fn accept<T>(&mut self, result: Result<T, Error>) -> Result<T, Error> {
        if result.is_err() {
            self.status |= DEVICE_NEEDS_RESET;
            self.interrupt |= CONFIG_INTERRUPT;
        }
        result
    }

    fn write_status(&mut self, value: u32) {
        if value == 0 {
            *self = Self::new(self.device_id, self.device_features);
            return;
        }
        let mut status = self.status | (value & (READY_STATUS | DRIVER_FAILED));
        if self.invalid_features
            || self.driver_features & !self.device_features != 0
            || !self.negotiated(VERSION_1_FEATURE)
        {
            status &= !(FEATURES_OK | DRIVER_OK);
        }
        if status & (FEATURES_OK | DEVICE_NEEDS_RESET) != FEATURES_OK {
            status &= !DRIVER_OK;
        }
        self.status = status;
    }
}
