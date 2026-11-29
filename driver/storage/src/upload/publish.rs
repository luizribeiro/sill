use std::{
    ffi::OsStr,
    fs::File,
    io::{ErrorKind, Read},
    num::NonZeroU64,
};

use crate::{AttachmentManifest, AttachmentPublication, attachment::StagedAttachment};

use super::{protocol::Status, receive};

pub(super) fn attachment(
    input: &mut impl Read,
    directory: &File,
    read_only: bool,
    bytes: u64,
    entropy: &mut impl Read,
) -> (Status, u64) {
    const BASENAME: &str = "disk.raw";
    let Ok(mut staged) = StagedAttachment::new(directory) else {
        return (Status::Unavailable, 0);
    };
    let Ok(mut image) = staged.create_image(OsStr::new(BASENAME)) else {
        return (Status::Unavailable, 0);
    };
    if let Err(status) = receive::image(input, &mut image, bytes) {
        return (status, 0);
    }
    if image.sync_all().is_err() {
        return (Status::Unavailable, 0);
    }
    drop(image);
    for _ in 0..4 {
        let mut id_bytes = [0; 8];
        if entropy.read_exact(&mut id_bytes).is_err() {
            break;
        }
        let Some(id) = NonZeroU64::new(u64::from_be_bytes(id_bytes)) else {
            continue;
        };
        let manifest = AttachmentManifest {
            id,
            basename: BASENAME.into(),
            length: bytes,
            read_only,
        };
        match staged.publish(&manifest) {
            Ok(AttachmentPublication::Synced) => return (Status::Success, id.get()),
            Ok(AttachmentPublication::VisibleButParentSyncFailed(_)) => {
                return (Status::VisibleButSyncFailed, id.get());
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => break,
        }
    }
    (Status::Unavailable, 0)
}
