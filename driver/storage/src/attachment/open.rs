use std::{
    fs::File,
    io::{self, ErrorKind},
    num::NonZeroU64,
};

use crate::{
    Volume,
    image::{pin_no_follow, reopen_regular},
    import::owned_directory,
};

use super::{AttachmentManifest, MANIFEST_NAME};

/// Opens a published bundle by ID from a pinned, Driver-owned directory.
/// The caller reserves the bundle against concurrent mutation while in use.
pub fn open_attachment(directory: &File, id: NonZeroU64, capacity: u64) -> io::Result<Volume> {
    open_with_capacity(directory, id, Some(capacity))
}

/// Opens a numbered raw block image using its recorded, sector-aligned length.
/// The mailbox claim subsequently checks this length against the monitor's offer.
pub fn open_declared_attachment(directory: &File, id: NonZeroU64) -> io::Result<Volume> {
    open_with_capacity(directory, id, None)
}

fn open_with_capacity(
    directory: &File,
    id: NonZeroU64,
    capacity: Option<u64>,
) -> io::Result<Volume> {
    let parent = owned_directory(directory)?;
    let bundle = pin_no_follow(parent.join(format!("attachment-{id}")).as_os_str())?;
    let path = owned_directory(&bundle)?;
    let record = pin_no_follow(path.join(MANIFEST_NAME).as_os_str())?;
    let (record, _) = reopen_regular(&record, true)?;
    let manifest = AttachmentManifest::read(&record, id)?;
    if capacity.is_some_and(|capacity| manifest.length != capacity) {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "attachment length differs from profile capacity",
        ));
    }
    let length = manifest.length;
    if capacity.is_none() {
        super::validate_block_length(length)?;
    }

    let image = pin_no_follow(path.join(manifest.basename).as_os_str())?;
    let (file, _) = reopen_regular(&image, manifest.read_only)?;
    if file.metadata()?.len() != length {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "attachment image length differs from manifest",
        ));
    }
    if manifest.read_only {
        Volume::new_read_only(file, 0, length)
    } else {
        Volume::new(file, 0, length)
    }
}
