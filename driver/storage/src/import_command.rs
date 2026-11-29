use std::{ffi::OsString, io};

use sill_storage::{IMAGE_SIZE, image, import_raw};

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
