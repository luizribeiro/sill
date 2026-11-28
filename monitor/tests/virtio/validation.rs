use super::fixtures::{FRAME, MAC, QueueFixture, negotiate};
use crate::virtio::{Error, MAX_PACKET_SIZE, Net};

#[test]
fn rejects_out_of_bounds_cycles_and_dma_into_ring_metadata() {
    for (address, flags, expected) in [
        (u64::MAX - 5, 0, Error::Memory),
        (0x2000, 1, Error::Descriptor),
        (0x1000, 0, Error::Descriptor),
        (0x2000, 2, Error::Descriptor),
        (0x2000, 4, Error::Descriptor),
    ] {
        let mut net = Net::new(MAC);
        let mut ram = [0; 0x4000];
        let mut packet = [0xaa; MAX_PACKET_SIZE];
        negotiate(&mut net, 0);
        let queue = QueueFixture::init(&mut net, 1, 0x1000);
        net.write(0x070, 15);
        queue.descriptor(&mut ram, 0, address, 64, flags, 0);
        queue.publish(&mut ram, 0);
        let previous = ram;
        assert_eq!(net.take_tx(&mut ram, &mut packet), Err(expected));
        assert_eq!(ram, previous);
        assert_eq!(packet, [0xaa; MAX_PACKET_SIZE]);
        assert_eq!(net.read(0x070) & 64, 64);
        assert_eq!(net.read(0x060), 2);
        assert_eq!(net.take_tx(&mut ram, &mut packet), Ok(None));
        net.write(0x064, 2);
        assert!(!net.interrupt_pending());
    }
}

#[test]
fn rejects_ring_overrun_and_out_of_ram_addresses() {
    for (available, delta, expected) in [
        (0x1100, 9u16, Error::Queue),
        (0x4000, 0, Error::Memory),
        (0x1002, 0, Error::Queue),
    ] {
        let mut net = Net::new(MAC);
        let mut ram = [0; 0x4000];
        negotiate(&mut net, 0);
        let queue = QueueFixture::init(&mut net, 0, 0x1000);
        net.write(0x044, 0);
        net.write(0x090, available);
        net.write(0x044, 1);
        net.write(0x070, 15);
        ram[queue.avail + 2..queue.avail + 4].copy_from_slice(&delta.to_le_bytes());
        assert_eq!(net.put_rx(&mut ram, FRAME), Err(expected));
        assert_eq!(queue.used_index(&ram), 0);
    }
}

#[test]
fn rejects_short_receive_chain_without_a_partial_write() {
    let mut net = Net::new(MAC);
    let mut ram = [0; 0x4000];
    negotiate(&mut net, 0);
    let queue = QueueFixture::init(&mut net, 0, 0x1000);
    net.write(0x070, 15);
    queue.descriptor(&mut ram, 0, 0x2000, 8, 3, 1);
    queue.descriptor(&mut ram, 1, 0x2100, FRAME.len() as u32, 2, 0);
    queue.publish(&mut ram, 0);
    let previous = ram;

    assert_eq!(net.put_rx(&mut ram, FRAME), Err(Error::Descriptor));
    assert_eq!(ram, previous);
    assert_eq!(net.read(0x060), 2);
}
