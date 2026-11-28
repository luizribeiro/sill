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
