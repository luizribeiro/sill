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

    for read_only in [false, true] {
        let memory = MailboxMemory::new();
        assert_eq!(size_of_val(&memory), MAILBOX_SIZE);
        let mut block = if read_only {
            BlockMailbox::with_read_only(8, &memory, true)
        } else {
            BlockMailbox::new(8, &memory)
        };
        block.set_timeout_ticks(8);
        assert_eq!(block.read(0x008), 2);
        assert_eq!(block.read(0x010) & (1 << 5) != 0, read_only);
        assert_eq!(block.read(0x100), 8);
        block.write(0x070, 0);
        assert_eq!(block.poll(&mut [], 0), Ok(()));
        assert!(!block.interrupt_pending());
    }
}
