use std::{ffi::OsString, io};

use sill_storage::{image, import_raw};

pub(super) const IMAGE_SIZE: u64 = 1024 * 1024;

pub(super) fn run(mut args: impl Iterator<Item = OsString>) -> io::Result<()> {
    let (Some(source), Some(directory), Some(name), None) =
        (args.next(), args.next(), args.next(), args.next())
    else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: sill-storage --import SOURCE DIRECTORY BASENAME",
        ));
    };
    let (source, _) = image::open_regular(&source, true)?;
    let directory = image::pin(&directory)?;
    import_raw(&directory, &name, &source, IMAGE_SIZE, IMAGE_SIZE)
}
