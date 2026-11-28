use super::fixtures::{FRAME, MAC, QueueFixture, negotiate};
use crate::virtio::{MAX_PACKET_SIZE, Net};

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
