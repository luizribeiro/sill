#[path = "storage/backend.rs"]
mod backend;
#[path = "storage/guest.rs"]
mod guest;
#[path = "storage/readiness.rs"]
mod readiness;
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
fn driver_acknowledges_the_monitor_offer_and_rejects_a_replacement() {
    for (capacity, read_only) in [(512, false), (1024, true)] {
        let memory = MailboxMemory::new();
        memory.offer_attachment(5, 7, capacity, read_only);
        let (mut driver, volume) = connect(&memory);
        assert!(driver.claim_attachment(Some(7), &volume).is_err());
        assert_eq!(memory.acknowledged_epoch(), 0);
    }

    let memory = MailboxMemory::new();
    memory.offer_attachment(5, 7, 1024, false);
    let (mut driver, mut volume) = connect(&memory);
    assert!(driver.claim_attachment(Some(8), &volume).is_err());
    assert_eq!(memory.acknowledged_epoch(), 0);
    driver.claim_attachment(Some(7), &volume).unwrap();
    assert_eq!(memory.acknowledged_epoch(), 5);
    drop(driver);

    let (mut replacement, _) = connect(&memory);
    assert!(replacement.claim_attachment(Some(7), &volume).is_err());
    let mut guest = Guest::new(&memory);
    guest.request(0, 0, SECTOR);
    guest.block.poll(&mut guest.ram, 0).unwrap();
    assert!(!replacement.poll(&mut volume));
    assert_eq!(guest.used(), 0);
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
        let tick = index as u64 * 2;
        guest.block.poll(&mut guest.ram, tick).unwrap();
        assert_eq!(guest.used(), index as u16);
        assert_eq!(guest.ram[STATUS], 0xff);
        assert!(driver.poll(&mut volume));
        guest.block.poll(&mut guest.ram, tick + 1).unwrap();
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
    guest.block.poll(&mut guest.ram, 0).unwrap();
    guest.block.write(0x070, 0);
    guest.initialize();
    guest.request(0, 1, SECTOR);
    guest.ram[DATA..DATA + SECTOR].fill(0xa5);
    guest.block.poll(&mut guest.ram, 1).unwrap();

    assert!(driver.poll(&mut volume));
    guest.block.poll(&mut guest.ram, 2).unwrap();
    assert_eq!(guest.used(), 0);
    assert_eq!(guest.ram[STATUS], 0xff);
    assert_eq!(guest.ram[DATA..DATA + SECTOR], [0xa5; SECTOR]);
    assert!(!guest.block.interrupt_pending());

    assert!(driver.poll(&mut volume));
    assert_eq!(
        guest.block.poll(&mut vec![0; 0x4000], 3),
        Err(Error::Memory)
    );
    guest.block.poll(&mut guest.ram, 3).unwrap();
    assert_eq!(guest.used(), 1);
    assert_eq!(guest.ram[STATUS], 0);
    assert_eq!(guest.ram[DATA..DATA + SECTOR], [0; SECTOR]);
}

#[test]
fn timeout_fails_only_the_old_request_and_drains_a_late_driver_response() {
    const TIMEOUT_TICKS: u64 = 8;
    for (op, len) in [(0, SECTOR), (1, SECTOR), (4, 0)] {
        let memory = MailboxMemory::new();
        let (mut driver, mut volume) = connect(&memory);
        volume.write(SECTOR as u64, &[0xa5; SECTOR]).unwrap();
        let mut guest = Guest::new(&memory);
        guest.block.set_timeout_ticks(TIMEOUT_TICKS);
        guest.ram[DATA..DATA + SECTOR].fill(0x5a);
        guest.request(op, 0, len);
        let now = u64::MAX - TIMEOUT_TICKS / 2;
        let deadline = now.wrapping_add(TIMEOUT_TICKS);
        guest.block.poll(&mut guest.ram, now).unwrap();
        guest.block.poll(&mut guest.ram, deadline - 1).unwrap();
        assert_eq!(guest.used(), 0);
        guest.block.poll(&mut guest.ram, deadline).unwrap();
        assert_eq!((guest.used(), guest.ram[STATUS]), (1, 1));
        assert!(guest.block.interrupt_pending());
        guest.block.write(0x064, 1);

        guest.ram[DATA..DATA + SECTOR].fill(0xcc);
        guest.request(0, 1, SECTOR);
        assert!(driver.poll(&mut volume));
        assert!(!driver.poll(&mut volume));
        guest.block.poll(&mut guest.ram, deadline + 2).unwrap();
        assert_eq!((guest.used(), guest.ram[STATUS]), (1, 0xff));
        assert_eq!(guest.ram[DATA..DATA + SECTOR], [0xcc; SECTOR]);
        assert!(!guest.block.interrupt_pending());
        assert!(driver.poll(&mut volume));
        guest.block.poll(&mut guest.ram, deadline + 3).unwrap();
        assert_eq!((guest.used(), guest.ram[STATUS]), (2, 0));
        assert_eq!(guest.ram[DATA..DATA + SECTOR], [0xa5; SECTOR]);
        assert!(!driver.poll(&mut volume));
    }
}

#[test]
fn quarantined_driver_cannot_hold_new_requests_open() {
    for reset in [false, true] {
        let memory = MailboxMemory::new();
        let (mut driver, mut volume) = connect(&memory);
        let mut guest = Guest::new(&memory);
        guest.block.set_timeout_ticks(8);
        guest.request(0, 0, SECTOR);
        guest.block.poll(&mut guest.ram, 0).unwrap();
        if reset {
            guest.block.write(0x070, 0);
            guest.initialize();
        }
        guest.block.poll(&mut guest.ram, 8).unwrap();
        let used = u16::from(!reset);
        assert_eq!(guest.used(), used);

        guest.ram[DATA..DATA + SECTOR].fill(0x5a);
        guest.request(1, 1, SECTOR);
        guest.block.poll(&mut guest.ram, u64::MAX).unwrap();
        assert_eq!((guest.used(), guest.ram[STATUS]), (used + 1, 1));
        guest.request(4, 0, 0);
        guest.block.poll(&mut guest.ram, 0).unwrap();
        assert_eq!((guest.used(), guest.ram[STATUS]), (used + 2, 1));
        guest.request(0, 1, SECTOR);
        guest.block.poll(&mut guest.ram, 1).unwrap();
        assert_eq!((guest.used(), guest.ram[STATUS]), (used + 3, 1));
        assert_eq!(guest.ram[DATA..DATA + SECTOR], [0; SECTOR]);

        assert!(driver.poll(&mut volume));
        guest.block.poll(&mut guest.ram, 2).unwrap();
        assert!(!driver.poll(&mut volume));
        let mut sector = [0xff; SECTOR];
        volume.read(SECTOR as u64, &mut sector).unwrap();
        assert_eq!(sector, [0; SECTOR]);
    }
}
