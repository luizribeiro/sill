#[path = "storage/backend.rs"]
mod backend;
#[path = "storage/guest.rs"]
#[allow(dead_code)]
mod guest;
#[path = "../src/virtio/mod.rs"]
#[allow(dead_code)]
mod virtio;

use std::ptr::NonNull;

use guest::Guest;
use sill_storage::{Mailbox, Volume};
use virtio::{BlockMailbox, MAILBOX_SIZE, MailboxMemory};

fn connect(memory: &MailboxMemory) -> (Mailbox, Volume) {
    // SAFETY: The tests keep the mailbox live and poll each endpoint sequentially.
    unsafe { backend::connect(NonNull::from(memory).cast(), MAILBOX_SIZE) }
}

#[test]
fn connects_the_file_backend_to_an_idle_guest_frontend() {
    assert!(size_of::<BlockMailbox<'_>>() < 8192);
    let memory = MailboxMemory::new();
    let (mut driver, mut volume) = connect(&memory);
    let mut guest = Guest::new(&memory);
    guest.block.poll(&mut guest.ram).unwrap();
    assert!(!driver.poll(&mut volume));
}
