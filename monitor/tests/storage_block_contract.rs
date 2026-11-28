#[path = "storage/backend.rs"]
mod backend;
#[path = "storage/guest.rs"]
mod guest;
#[path = "../src/virtio/mod.rs"]
#[allow(dead_code)]
mod virtio;

use std::ptr::NonNull;

use guest::{DATA, Guest, STATUS};
use sill_storage::{Mailbox, Volume};
use virtio::{BlockMailbox, Error, MAILBOX_SIZE, MailboxMemory};

const SECTOR: usize = 512;

fn connect(memory: &MailboxMemory) -> (Mailbox, Volume) {
    // SAFETY: The tests keep the mailbox live and poll each endpoint sequentially.
    unsafe { backend::connect(NonNull::from(memory).cast(), MAILBOX_SIZE) }
}

#[test]
fn dispatches_file_io_and_completes_the_guest_queue() {
    assert!(size_of::<BlockMailbox<'_>>() < 8192);
    let memory = MailboxMemory::new();
    let (mut driver, mut volume) = connect(&memory);
    let mut guest = Guest::new(&memory);
    guest.ram[DATA..DATA + SECTOR].fill(0x5a);

    for (index, (op, sector, len, status)) in [
        (1, 1, SECTOR, 0),
        (4, 0, 0, 0),
        (0, 1, SECTOR, 0),
        (0, 4, SECTOR, 1),
    ]
    .into_iter()
    .enumerate()
    {
        if op == 0 {
            guest.ram[DATA..DATA + SECTOR].fill(0xa5);
        }
        guest.request(op, sector, len);
        guest.block.poll(&mut guest.ram).unwrap();
        assert_eq!(guest.used(), index as u16);
        assert_eq!(guest.ram[STATUS], 0xff);
        assert!(driver.poll(&mut volume));
        guest.block.poll(&mut guest.ram).unwrap();
        assert_eq!(guest.used(), index as u16 + 1);
        assert_eq!(guest.ram[STATUS], status);
        assert!(guest.block.interrupt_pending());
        guest.block.write(0x064, 1);
        assert!(!guest.block.interrupt_pending());
        if op == 0 {
            let expected = if status == 0 { 0x5a } else { 0 };
            assert_eq!(guest.ram[DATA..DATA + SECTOR], [expected; SECTOR]);
        }
    }
}

#[test]
fn reset_drains_old_response_before_dispatching_new_guest_request() {
    let memory = MailboxMemory::new();
    let (mut driver, mut volume) = connect(&memory);
    let mut guest = Guest::new(&memory);
    guest.request(0, 0, SECTOR);
    guest.block.poll(&mut guest.ram).unwrap();
    guest.block.write(0x070, 0);
    guest.initialize();
    guest.request(0, 1, SECTOR);
    guest.ram[DATA..DATA + SECTOR].fill(0xa5);
    guest.block.poll(&mut guest.ram).unwrap();

    assert!(driver.poll(&mut volume));
    guest.block.poll(&mut guest.ram).unwrap();
    assert_eq!(guest.used(), 0);
    assert_eq!(guest.ram[STATUS], 0xff);
    assert_eq!(guest.ram[DATA..DATA + SECTOR], [0xa5; SECTOR]);
    assert!(!guest.block.interrupt_pending());

    assert!(driver.poll(&mut volume));
    assert_eq!(guest.block.poll(&mut vec![0; 0x4000]), Err(Error::Memory));
    guest.block.poll(&mut guest.ram).unwrap();
    assert_eq!(guest.used(), 1);
    assert_eq!(guest.ram[STATUS], 0);
    assert_eq!(guest.ram[DATA..DATA + SECTOR], [0; SECTOR]);
}
