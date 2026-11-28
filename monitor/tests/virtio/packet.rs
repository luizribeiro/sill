use super::fixtures::{FRAME, MAC, QueueFixture, negotiate};
use crate::virtio::{Error, MAX_PACKET_SIZE, Net};

#[test]
fn exchanges_an_ethernet_frame_over_scatter_gather_queues() {
    let mut net = Net::new(MAC);
    let mut ram = [0; 0x4000];
    let mut tx_packet = [0; MAX_PACKET_SIZE];
    negotiate(&mut net, 1 << 5);
    let tx = QueueFixture::init(&mut net, 1, 0x1000);
    let rx = QueueFixture::init(&mut net, 0, 0x1800);
    net.write(0x070, 15);
    assert_eq!(net.take_tx(&mut ram, &mut tx_packet), Ok(None));
    assert_eq!(net.put_rx(&mut ram, FRAME), Ok(false));

    tx.descriptor(&mut ram, 2, 0x2100, 6, 1, 3);
    tx.descriptor(&mut ram, 3, 0x2200, 6 + FRAME.len() as u32, 0, 0);
    ram[0x2206..0x2206 + FRAME.len()].copy_from_slice(FRAME);
    tx.publish(&mut ram, 2);
    assert_eq!(
        net.take_tx(&mut ram, &mut tx_packet[..10]),
        Err(Error::PacketSize)
    );
    assert_eq!(tx.used_index(&ram), 0);
    assert_eq!(net.take_tx(&mut ram, &mut tx_packet), Ok(Some(FRAME.len())));
    assert_eq!(&tx_packet[..FRAME.len()], FRAME);
    assert_eq!(tx.used_index(&ram), 1);
    assert_eq!(&ram[tx.used + 4..tx.used + 8], &2u32.to_le_bytes());
    assert_eq!(net.take_tx(&mut ram, &mut tx_packet), Ok(None));
    assert!(net.interrupt_pending());
    net.write(0x064, 1);
    assert!(!net.interrupt_pending());

    rx.descriptor(&mut ram, 0, 0x2300, 6, 3, 1);
    rx.descriptor(&mut ram, 1, 0x2400, 1600, 2, 0);
    rx.publish(&mut ram, 0);
    ram[rx.avail..rx.avail + 2].copy_from_slice(&1u16.to_le_bytes());
    assert_eq!(net.put_rx(&mut ram, FRAME), Ok(true));
    assert_eq!(rx.used_index(&ram), 1);
    assert_eq!(
        &ram[rx.used + 8..rx.used + 12],
        &(12 + FRAME.len() as u32).to_le_bytes()
    );
    assert_eq!(&ram[0x2406..0x2406 + FRAME.len()], FRAME);
    assert!(!net.interrupt_pending());
}

#[test]
fn consumes_transmit_buffers_across_index_wrap() {
    let mut net = Net::new(MAC);
    let mut ram = [0; 0x4000];
    let mut packet = [0; MAX_PACKET_SIZE];
    negotiate(&mut net, 0);
    let tx = QueueFixture::init(&mut net, 1, 0x1000);
    net.write(0x070, 15);
    tx.descriptor(&mut ram, 0, 0x2100, 12 + FRAME.len() as u32, 0, 0);
    ram[0x210c..0x210c + FRAME.len()].copy_from_slice(FRAME);

    for index in 0..=u16::MAX {
        let next = index.wrapping_add(1);
        ram[tx.avail + 2..tx.avail + 4].copy_from_slice(&next.to_le_bytes());
        assert_eq!(net.take_tx(&mut ram, &mut packet), Ok(Some(FRAME.len())));
        assert_eq!(tx.used_index(&ram), next);
    }

    assert_eq!(&packet[..FRAME.len()], FRAME);
    assert_eq!(net.take_tx(&mut ram, &mut packet), Ok(None));
}
