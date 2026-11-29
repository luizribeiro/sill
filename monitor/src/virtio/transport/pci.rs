use super::{
    super::{pci_layout::NOTIFY_STRIDE, split::MAX_QUEUE_SIZE},
    FEATURES_OK, Transport,
};

impl<const N: usize> Transport<N> {
    pub(in crate::virtio) fn pci_common_read(&self, offset: u32, width: u8) -> Option<u32> {
        let queue = self.queues.get(self.queue_select as usize);
        Some(match (offset, width) {
            (0x00, 4) => self.device_select,
            (0x04, 4) => self.read(0x010),
            (0x08, 4) => self.driver_select,
            (0x0c, 4) if self.driver_select <= 1 => {
                (self.driver_features >> (self.driver_select * 32)) as u32
            }
            (0x0c, 4) => 0,
            (0x10 | 0x1a, 2) => 0xffff,
            (0x12, 2) => N as u32,
            (0x14, 1) => self.status,
            (0x15, 1) => 0,
            (0x16, 2) => self.queue_select,
            (0x18, 2) => queue.map_or(0, |q| if q.size == 0 { MAX_QUEUE_SIZE } else { q.size }),
            (0x1c, 2) => u32::from(queue.is_some_and(|q| q.ready)),
            (0x1e, 2) => queue.map_or(0, |_| self.queue_select),
            (0x20 | 0x24, 4) => queue.map_or(0, |q| word(q.descriptor, offset == 0x24)),
            (0x28 | 0x2c, 4) => queue.map_or(0, |q| word(q.available, offset == 0x2c)),
            (0x30 | 0x34, 4) => queue.map_or(0, |q| word(q.used, offset == 0x34)),
            _ => return None,
        })
    }

    pub(in crate::virtio) fn pci_common_write(
        &mut self,
        offset: u32,
        width: u8,
        value: u32,
    ) -> Option<()> {
        match (offset, width) {
            (0x00, 4) => self.write(0x014, value),
            (0x08, 4) => self.write(0x024, value),
            (0x0c, 4) => self.write(0x020, value),
            (0x10 | 0x1a, 2) if value == 0xffff => {}
            (0x14, 1) if value <= u32::from(u8::MAX) => self.write_status(value),
            (0x16, 2) if value <= u32::from(u16::MAX) => self.queue_select = value,
            _ => self.pci_setup_queue(offset, width, value)?,
        }
        Some(())
    }

    fn pci_setup_queue(&mut self, offset: u32, width: u8, value: u32) -> Option<()> {
        if self.status & FEATURES_OK == 0 {
            return None;
        }
        let queue = self.queues.get_mut(self.queue_select as usize)?;
        if queue.ready {
            return None;
        }
        let mapped = match (offset, width) {
            (0x18, 2) if value.is_power_of_two() && value <= MAX_QUEUE_SIZE => 0x038,
            (0x1c, 2) if value == 1 => {
                if queue.size == 0 {
                    queue.size = MAX_QUEUE_SIZE;
                }
                0x044
            }
            (0x20 | 0x24, 4) => 0x080 + u64::from(offset - 0x20),
            (0x28 | 0x2c, 4) => 0x090 + u64::from(offset - 0x28),
            (0x30 | 0x34, 4) => 0x0a0 + u64::from(offset - 0x30),
            _ => return None,
        };
        self.write(mapped, value);
        Some(())
    }

    pub(in crate::virtio) fn pci_notify(&self, offset: u32, queue: u32) -> bool {
        offset / NOTIFY_STRIDE == queue
            && offset.is_multiple_of(NOTIFY_STRIDE)
            && self.active()
            && self.queues.get(queue as usize).is_some_and(|q| q.ready)
    }

    pub(in crate::virtio) fn pci_read_isr(&mut self) -> u32 {
        core::mem::take(&mut self.interrupt)
    }
}

fn word(address: u64, upper: bool) -> u32 {
    (address >> (u32::from(upper) * 32)) as u32
}

#[cfg(test)]
#[test]
fn stock_ovmf_sequence_negotiates_before_enabling_a_default_sized_queue() {
    let mut transport = Transport::<1>::new(2, 1 << 5);
    assert_eq!(transport.pci_common_read(0x18, 2), Some(MAX_QUEUE_SIZE));
    assert_eq!(transport.pci_common_write(0x20, 4, 4096), None);
    assert_eq!(transport.pci_common_write(0x1c, 2, 1), None);
    assert!(!transport.pci_notify(0, 0));

    for (offset, width, value) in [
        (0x14, 1, 1),
        (0x14, 1, 3),
        (0x00, 4, 1),
        (0x08, 4, 1),
        (0x0c, 4, 1),
        (0x14, 1, 0xb),
        (0x16, 2, 0),
        (0x20, 4, 4096),
        (0x28, 4, 8192),
        (0x30, 4, 12288),
        (0x1c, 2, 1),
    ] {
        assert_eq!(transport.pci_common_write(offset, width, value), Some(()));
    }
    assert_eq!(transport.pci_common_read(0x04, 4), Some(1));
    assert_eq!(transport.pci_common_read(0x14, 1), Some(0xb));
    assert_eq!(transport.pci_common_read(0x1c, 2), Some(1));
    assert!(!transport.pci_notify(0, 0));

    assert_eq!(transport.pci_common_write(0x14, 1, 0xf), Some(()));
    assert!(transport.pci_notify(0, 0));
    assert!(!transport.pci_notify(1, 0));
    assert!(!transport.pci_notify(4, 1));
    assert_eq!(transport.pci_common_write(0x20, 4, 0), None);
    assert_eq!(transport.pci_common_read(0x20, 4), Some(4096));
    transport.interrupt = 3;
    assert_eq!(transport.pci_read_isr(), 3);
    assert_eq!(transport.pci_read_isr(), 0);
    assert_eq!(transport.pci_common_write(0x14, 1, 0), Some(()));
    assert!(!transport.pci_notify(0, 0));
    assert_eq!(transport.pci_common_read(0x20, 4), Some(0));
}
