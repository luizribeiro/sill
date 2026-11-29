use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Write},
    os::unix::fs::OpenOptionsExt,
};

use super::{AttachmentManifest, MANIFEST_NAME, stage::Stage};
use crate::{
    import::{owned_directory, valid_name},
    import_raw,
};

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
    let mut staged = StagedAttachment::new(directory)?;
    import_raw(
        &staged.bundle,
        &manifest.basename,
        source,
        manifest.length,
        limit,
    )?;
    staged.publish(manifest)
}

pub(crate) struct StagedAttachment {
    stage: Stage,
    bundle: File,
    parent: File,
}

impl StagedAttachment {
    pub(crate) fn new(directory: &File) -> io::Result<Self> {
        let parent = File::open(owned_directory(directory)?)?;
        // The stage's temporary path refers to the descriptor retained in `parent`.
        let stage = Stage::create(&owned_directory(&parent)?)?;
        let bundle = File::open(&stage.path)?;
        Ok(Self {
            stage,
            bundle,
            parent,
        })
    }

    pub(crate) fn create_image(&self, basename: &OsStr) -> io::Result<File> {
        if !valid_name(basename) || basename == MANIFEST_NAME {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "invalid image name",
            ));
        }
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(self.stage.path.join(basename))
    }

    pub(crate) fn publish(
        &mut self,
        manifest: &AttachmentManifest,
    ) -> io::Result<AttachmentPublication> {
        manifest.validate()?;
        let record_path = self.stage.path.join(MANIFEST_NAME);
        let mut record = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&record_path)?;
        record.write_all(&manifest.encode())?;
        record.sync_all()?;
        self.bundle.sync_all()?;

        let target = format!("attachment-{}", manifest.id);
        if let Err(error) = self.stage.publish(&self.parent, target.as_ref()) {
            if error.kind() == ErrorKind::AlreadyExists {
                fs::remove_file(&record_path)?;
            }
            return Err(error);
        }
        Ok(match self.parent.sync_all() {
            Ok(()) => AttachmentPublication::Synced,
            Err(error) => AttachmentPublication::VisibleButParentSyncFailed(error),
        })
    }
}
