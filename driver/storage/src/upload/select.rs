use std::{fs::File, num::NonZeroU64};

use crate::{
    Volume,
    device::{Device, Session},
    open_attachment,
};

use super::Status;

pub(super) struct Selection {
    pub(super) device: Device,
    pub(super) read_only: bool,
}

impl Selection {
    pub(super) fn attach(
        &self,
        directory: &File,
        image: NonZeroU64,
        capacity_bytes: u64,
    ) -> Result<Session<'_>, Status> {
        let volume = load(directory, image, self.read_only, capacity_bytes)?;
        self.device.select(image).map_err(|_| Status::Unavailable)?;
        self.device
            .bind(Some(image.get()), volume)
            .map_err(|_| Status::Unavailable)
    }
}

pub(super) fn load(
    directory: &File,
    id: NonZeroU64,
    read_only: bool,
    capacity_bytes: u64,
) -> Result<Volume, Status> {
    let volume = open_attachment(directory, id, capacity_bytes).map_err(|_| Status::Unavailable)?;
    if read_only == volume.writable {
        return Err(Status::Invalid);
    }
    Ok(volume)
}
