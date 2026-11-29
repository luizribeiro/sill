use super::Transport;

impl<const N: usize> Transport<N> {
    pub(in crate::virtio) fn pci_common_read(&self, offset: u32, width: u8) -> Option<u32> {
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
            _ => return None,
        }
        Some(())
    }
}

#[cfg(test)]
#[test]
fn negotiates_modern_features_in_natural_widths() {
    let mut transport = Transport::<1>::new(2, 1 << 5);
    assert_eq!(transport.pci_common_write(0x14, 4, 1), None);
    assert_eq!(transport.pci_common_write(0x14, 1, 3), Some(()));
    assert_eq!(transport.pci_common_write(0x00, 4, 1), Some(()));
    assert_eq!(transport.pci_common_read(0x04, 4), Some(1));
    assert_eq!(transport.pci_common_write(0x08, 4, 1), Some(()));
    assert_eq!(transport.pci_common_write(0x0c, 4, 1), Some(()));
    assert_eq!(transport.pci_common_write(0x14, 1, 0xb), Some(()));
    assert_eq!(transport.pci_common_read(0x14, 1), Some(0xb));
}
