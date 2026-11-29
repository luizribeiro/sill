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
    file.set_len(2048).unwrap();
    // Test-only alias for seeding and inspecting the same backing inode.
    let backing = Volume::new(file.try_clone().unwrap(), 512, 1024).unwrap();
    let volume = Volume::new(file, 512, 1024).unwrap();
    // SAFETY: The caller supplies the mailbox mapping and coordinates its ownership.
    let driver = unsafe { Mailbox::from_mapping(base, mapping_len) }.unwrap();
    (driver, volume, backing)
}

/// The mapping must remain live for the driver endpoint.
pub(crate) unsafe fn connect(base: NonNull<u8>, mapping_len: usize) -> (Mailbox, Volume) {
    // SAFETY: The caller provides the same mapping ownership as connect_with_backing.
    let (driver, volume, _) = unsafe { connect_with_backing(base, mapping_len) };
    (driver, volume)
}
