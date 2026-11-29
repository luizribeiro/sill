use super::{
    super::pci_layout::{COMMON, COMMON_BYTES, DEVICE, DEVICE_BYTES, ISR, NOTIFY},
    Block, QUEUE,
};

impl<const BOUNCE: usize> Block<BOUNCE> {
    pub(in crate::virtio) fn pci_access(
        &mut self,
        offset: u32,
        width: u8,
        write: Option<u32>,
    ) -> Option<u32> {
        if (COMMON..COMMON + COMMON_BYTES).contains(&offset) {
            if let Some(value) = write {
                self.transport.pci_common_write(offset, width, value)?;
                if !self.transport.active() || !self.transport.queue(QUEUE).ready {
                    self.pending = None;
                }
                return Some(0);
            }
            return self.transport.pci_common_read(offset, width);
        }
        match (offset, width, write) {
            (NOTIFY, 2, Some(queue)) if self.transport.pci_notify(0, queue) => Some(0),
            (ISR, 1, None) => Some(self.transport.pci_read_isr()),
            (offset, 1 | 2 | 4, None) if (DEVICE..DEVICE + DEVICE_BYTES).contains(&offset) => {
                let width = u32::from(width);
                if !offset.is_multiple_of(width) || offset + width > DEVICE + DEVICE_BYTES {
                    return None;
                }
                let offset = offset - DEVICE + 0x100;
                let word = self.read(u64::from(offset & !3));
                let low = word >> ((offset & 3) * 8);
                Some(low & (u32::MAX >> (32 - 8 * width)))
            }
            _ => None,
        }
    }
}
