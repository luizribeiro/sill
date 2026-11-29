use std::{fs::File, num::NonZeroU64};

use crate::{IMAGE_SIZE, Volume, open_attachment};

use super::Status;

pub(super) fn load(directory: &File, id: NonZeroU64, read_only: bool) -> Result<Volume, Status> {
    let volume = open_attachment(directory, id, IMAGE_SIZE).map_err(|_| Status::Unavailable)?;
    if read_only == volume.writable {
        return Err(Status::Invalid);
    }
    Ok(volume)
}
