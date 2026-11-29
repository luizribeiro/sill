use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
};

use super::{AttachmentManifest, MANIFEST_NAME, stage::Stage};
use crate::{import::owned_directory, import_raw};

#[derive(Debug)]
#[must_use]
pub enum AttachmentPublication {
    Synced,
    VisibleButParentSyncFailed(io::Error),
}

/// Publishes the raw image and manifest together at `attachment-<id>`.
/// The filesystem must support hard links, directory fsync and renameat2.
/// Atomic visibility comes from the rename. Successful file and directory
/// syncs request durability from the filesystem and backing storage.
/// An interrupted process can leave a private staging directory.
pub fn import_attachment(
    directory: &File,
    source: &File,
    manifest: &AttachmentManifest,
    limit: u64,
) -> io::Result<AttachmentPublication> {
    manifest.validate()?;
    let parent_path = owned_directory(directory)?;
    let parent = File::open(&parent_path)?;
    let mut stage = Stage::create(&parent_path)?;
    let bundle = File::open(&stage.path)?;
    import_raw(&bundle, &manifest.basename, source, manifest.length, limit)?;
    let mut record = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(stage.path.join(MANIFEST_NAME))?;
    record.write_all(&manifest.encode())?;
    record.sync_all()?;
    bundle.sync_all()?;

    let target = format!("attachment-{}", manifest.id);
    stage.publish(&parent, target.as_ref())?;
    Ok(match parent.sync_all() {
        Ok(()) => AttachmentPublication::Synced,
        Err(error) => AttachmentPublication::VisibleButParentSyncFailed(error),
    })
}
