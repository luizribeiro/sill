#[path = "virtio/fixtures.rs"]
mod fixtures;
#[path = "virtio/link.rs"]
mod link;
#[path = "virtio/mmio.rs"]
mod mmio;
#[path = "../src/svm/net_link.rs"]
mod net_link;
#[path = "virtio/packet.rs"]
mod packet;
#[path = "virtio/validation.rs"]
mod validation;
#[path = "../src/virtio/mod.rs"]
mod virtio;

#[test]
fn inactive_block_frontend_leaves_the_mailbox_idle() {
    use virtio::{BlockMailbox, MAILBOX_SIZE, MailboxMemory};

    let memory = MailboxMemory::new();
    assert_eq!(size_of_val(&memory), MAILBOX_SIZE);
    let mut block = BlockMailbox::new(8, &memory);
    assert_eq!(block.read(0x008), 2);
    assert_eq!(block.read(0x100), 8);
    block.write(0x070, 0);
    assert_eq!(block.poll(&mut [], 0), Ok(()));
    assert!(!block.interrupt_pending());
}
