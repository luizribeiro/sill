use super::split::{MAX_QUEUE_SIZE, Queue};
use super::{FEATURES, FEATURES_OK, Net};

impl Net {
    pub fn read(&self, offset: u64) -> u32 {
        match offset {
            0x000 => 0x7472_6976,
            0x004 => 2,
            0x008 => 1,
            0x00c => u32::from_le_bytes(*b"Sill"),
            0x010 => feature_word(FEATURES, self.device_select),
            0x034 => self.queue().map_or(0, |_| MAX_QUEUE_SIZE),
            0x044 => u32::from(self.queue().is_some_and(|queue| queue.ready)),
            0x060 => self.interrupt,
            0x070 => self.status,
            0x100..=0x105 => {
                let start = (offset - 0x100) as usize;
                let bytes = &self.mac[start..];
                let mut value = [0; 4];
                let len = bytes.len().min(value.len());
                value[..len].copy_from_slice(&bytes[..len]);
                u32::from_le_bytes(value)
            }
            _ => 0,
        }
    }

    pub fn write(&mut self, offset: u64, value: u32) {
        match offset {
            0x014 => self.device_select = value,
            0x020 if self.status & FEATURES_OK == 0 => {
                if self.driver_select <= 1 {
                    set_word(&mut self.driver_features, self.driver_select == 1, value);
                } else {
                    self.invalid_features |= value != 0;
                }
            }
            0x024 => self.driver_select = value,
            0x030 => self.queue_select = value,
            0x064 => self.interrupt &= !value,
            0x070 => self.write_status(value),
            // The VM loop services the queues after MMIO exits.
            0x050 => {}
            _ => {
                if let Some(queue) = self.queues.get_mut(self.queue_select as usize) {
                    write_queue(queue, offset, value);
                }
            }
        }
    }

    fn queue(&self) -> Option<&Queue> {
        self.queues.get(self.queue_select as usize)
    }
}

fn feature_word(features: u64, select: u32) -> u32 {
    match select {
        0 => features as u32,
        1 => (features >> 32) as u32,
        _ => 0,
    }
}

fn set_word(address: &mut u64, high: bool, value: u32) {
    let shift = u32::from(high) * 32;
    *address = (*address & !(u64::from(u32::MAX) << shift)) | (u64::from(value) << shift);
}

fn write_queue(queue: &mut Queue, offset: u64, value: u32) {
    if offset == 0x044 {
        queue.ready = value == 1 && queue.size.is_power_of_two() && queue.size <= MAX_QUEUE_SIZE;
        if !queue.ready {
            queue.reset_cursor();
        }
        return;
    }
    if queue.ready {
        return;
    }
    match offset {
        0x038 => queue.size = value,
        0x080 | 0x084 => set_word(&mut queue.descriptor, offset == 0x084, value),
        0x090 | 0x094 => set_word(&mut queue.available, offset == 0x094, value),
        0x0a0 | 0x0a4 => set_word(&mut queue.used, offset == 0x0a4, value),
        _ => {}
    }
}
