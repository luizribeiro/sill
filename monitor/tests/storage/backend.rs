use std::{
    fs::{self, OpenOptions},
    ptr::NonNull,
    sync::atomic::{AtomicUsize, Ordering},
};

use sill_storage::{Mailbox, Volume};

/// The mapping must remain live for the driver endpoint, with one polling owner per state.
pub(crate) unsafe fn connect_with_backing(
    base: NonNull<u8>,
    mapping_len: usize,
) -> (Mailbox, Volume, Volume) {
    // SAFETY: The caller supplies the live mapping and its independent polling owners.
    unsafe { connect_with_capacity(base, mapping_len, 1024) }
}

/// The mapping must remain live for the driver endpoint, with one polling owner per state.
pub(crate) unsafe fn connect_with_capacity(
    base: NonNull<u8>,
    mapping_len: usize,
    capacity: u64,
) -> (Mailbox, Volume, Volume) {
    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("sill-contract-{}-{id}", std::process::id()));
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    fs::remove_file(path).unwrap();
    file.set_len(2048.max(512 + capacity)).unwrap();
    // Test-only alias for seeding and inspecting the same backing inode.
    let backing = Volume::new(file.try_clone().unwrap(), 512, capacity).unwrap();
    let volume = Volume::new(file, 512, capacity).unwrap();
    // SAFETY: The caller supplies the mailbox mapping and coordinates its ownership.
    let driver = unsafe { Mailbox::from_mapping(base, mapping_len) }.unwrap();
    (driver, volume, backing)
}
