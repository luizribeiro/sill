use crate::virtio::Net;

pub(super) const MAC: [u8; 6] = [0x02, 0x53, 0x49, 0x4c, 0x4c, 0x31];
pub(super) const FRAME: &[u8] = &[
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02, 0x53, 0x49, 0x4c, 0x4c, 0x31, 0x08, 0x06, 0x00, 0x01,
    0x08, 0x00, 0x06, 0x04, 0x00, 0x01, 0x02, 0x53, 0x49, 0x4c, 0x4c, 0x31, 0xc0, 0xa8, 0x00, 0x02,
    0, 0, 0, 0, 0, 0, 0xc0, 0xa8, 0x00, 0x01,
];

pub(super) struct QueueFixture {
    descriptor: usize,
    pub(super) avail: usize,
    pub(super) used: usize,
}

impl QueueFixture {
    pub(super) fn init(net: &mut Net, index: u32, base: usize) -> Self {
        let fixture = Self {
            descriptor: base,
            avail: base + 0x100,
            used: base + 0x200,
        };
        net.write(0x030, index);
        net.write(0x038, 8);
        net.write(0x080, fixture.descriptor as u32);
        net.write(0x090, fixture.avail as u32);
        net.write(0x0a0, fixture.used as u32);
        net.write(0x044, 1);
        fixture
    }

    pub(super) fn descriptor(
        &self,
        ram: &mut [u8],
        index: usize,
        address: u64,
        length: u32,
        flags: u16,
        next: u16,
    ) {
        let from = self.descriptor + 16 * index;
        ram[from..from + 8].copy_from_slice(&address.to_le_bytes());
        ram[from + 8..from + 12].copy_from_slice(&length.to_le_bytes());
        ram[from + 12..from + 14].copy_from_slice(&flags.to_le_bytes());
        ram[from + 14..from + 16].copy_from_slice(&next.to_le_bytes());
    }

    pub(super) fn publish(&self, ram: &mut [u8], head: u16) {
        ram[self.avail + 4..self.avail + 6].copy_from_slice(&head.to_le_bytes());
        ram[self.avail + 2..self.avail + 4].copy_from_slice(&1u16.to_le_bytes());
    }

    pub(super) fn used_index(&self, ram: &[u8]) -> u16 {
        u16::from_le_bytes(ram[self.used + 2..self.used + 4].try_into().unwrap())
    }
}

pub(super) fn negotiate(net: &mut Net, low_features: u32) {
    net.write(0x070, 1);
    net.write(0x070, 3);
    net.write(0x024, 1);
    net.write(0x020, 1);
    net.write(0x024, 0);
    net.write(0x020, low_features);
    net.write(0x070, 11);
}
