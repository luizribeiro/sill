use super::fixtures::{MAC, QueueFixture, negotiate};
use crate::virtio::{MMIO_PAGE_SIZE, NET_MMIO_BASE, Net};

#[test]
fn probes_negotiates_and_resets_as_modern_mmio() {
    let mut net = Net::new(MAC);
    assert_eq!(NET_MMIO_BASE % MMIO_PAGE_SIZE, 0);
    assert_eq!(net.read(0x000), 0x7472_6976);
    assert_eq!(net.read(0x004), 2);
    assert_eq!(net.read(0x008), 1);
    assert_eq!(net.read(0x010), 1 << 5);
    net.write(0x014, 1);
    assert_eq!(net.read(0x010), 1);
    for (index, byte) in MAC.into_iter().enumerate() {
        assert_eq!(net.read(0x100 + index as u64) as u8, byte);
    }
    negotiate(&mut net, 1 << 5);
    assert_eq!(net.read(0x070), 11);
    QueueFixture::init(&mut net, 1, 0x100);
    assert_eq!(net.read(0x044), 1);
    net.write(0x070, 15);
    assert_eq!(net.read(0x070), 15);
    net.write(0x070, 0);
    assert_eq!(net.read(0x070), 0);
    assert_eq!(net.read(0x044), 0);
    assert!(!net.interrupt_pending());
    assert_eq!(net.read(0x100) as u8, MAC[0]);
}

#[test]
fn rejects_unknown_features_and_invalid_queues() {
    let mut net = Net::new(MAC);
    negotiate(&mut net, 1 << 3);
    net.write(0x070, 15);
    assert_eq!(net.read(0x070), 3);
    net.write(0x030, 3);
    assert_eq!(net.read(0x034), 0);
    net.write(0x030, 0);
    assert_eq!(net.read(0x034), 64);
    net.write(0x038, 63);
    net.write(0x044, 1);
    assert_eq!(net.read(0x044), 0);
}
