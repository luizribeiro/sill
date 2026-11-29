use std::{
    ffi::OsString,
    io::{self, ErrorKind},
    num::NonZeroU64,
};

use sill_storage::{
    AttachmentManifest, AttachmentPublication, Volume, image, import_attachment, open_attachment,
};

use super::import_command::IMAGE_SIZE;

pub(super) fn attachment_id(value: Option<OsString>) -> io::Result<NonZeroU64> {
    value
        .and_then(|value| value.to_str()?.parse().ok())
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "invalid attachment image ID"))
}

pub(super) fn import(mut args: impl Iterator<Item = OsString>) -> io::Result<()> {
    let (id, Some(source), Some(directory), Some(basename)) =
        (args.next(), args.next(), args.next(), args.next())
    else {
        return Err(import_usage());
    };
    let id = attachment_id(id)?;
    let read_only = match args.next() {
        None => false,
        Some(option) if option == "--read-only" && args.next().is_none() => true,
        _ => return Err(import_usage()),
    };
    let (source, _) = image::open_regular(&source, true)?;
    let directory = image::pin(&directory)?;
    let manifest = AttachmentManifest {
        id,
        basename,
        length: IMAGE_SIZE,
        read_only,
    };
    match import_attachment(&directory, &source, &manifest, IMAGE_SIZE)? {
        AttachmentPublication::Synced => Ok(()),
        AttachmentPublication::VisibleButParentSyncFailed(error) => Err(io::Error::new(
            error.kind(),
            format!("attachment {id} is visible but parent directory sync failed: {error}"),
        )),
    }
}

pub(super) fn open(mut args: impl Iterator<Item = OsString>) -> io::Result<(Volume, Option<u64>)> {
    let (id, Some(directory), None) = (args.next(), args.next(), args.next()) else {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "usage: sill-storage --attach-manifest ID DIRECTORY",
        ));
    };
    let id = attachment_id(id)?;
    let directory = image::pin(&directory)?;
    Ok((open_attachment(&directory, id, IMAGE_SIZE)?, Some(id.get())))
}

fn import_usage() -> io::Error {
    io::Error::new(
        ErrorKind::InvalidInput,
        "usage: sill-storage --import-attachment ID SOURCE DIRECTORY BASENAME [--read-only]",
    )
}
