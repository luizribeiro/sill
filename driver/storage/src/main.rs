mod import_command;
mod manifest_command;

use std::{
    env,
    ffi::OsString,
    io::{self, ErrorKind},
};

use sill_storage::{image, upload};

fn parse_args(
    mut args: impl Iterator<Item = OsString>,
) -> io::Result<(OsString, bool, Option<u64>)> {
    let mut first = args.next();
    let attachment = if first.as_deref().is_some_and(|arg| arg == "--attachment-id") {
        let id = manifest_command::attachment_id(args.next())?;
        first = args.next();
        Some(id.get())
    } else {
        None
    };
    let read_only = first.as_deref().is_some_and(|arg| arg == "--read-only");
    let image = if read_only { args.next() } else { first };
    let image = image.filter(|_| args.next().is_none()).ok_or_else(|| {
        io::Error::new(
            ErrorKind::InvalidInput,
            "usage: sill-storage [--attachment-id ID] [--read-only] IMAGE",
        )
    })?;
    Ok((image, read_only, attachment))
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1).peekable();
    if args.next_if(|arg| arg == "--import").is_some() {
        return import_command::run(args);
    }
    if args.next_if(|arg| arg == "--import-attachment").is_some() {
        return manifest_command::import(args);
    }
    if let Some(server) =
        args.next_if(|arg| arg == "--upload-server" || arg == "--upload-select-server")
    {
        let (Some(address), Some(directory), Some(token)) = (args.next(), args.next(), args.next())
        else {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "storage upload requires ADDRESS DIRECTORY TOKEN_FILE",
            ));
        };
        let address = address
            .to_str()
            .and_then(|text| text.parse().ok())
            .ok_or_else(|| {
                io::Error::new(
                    ErrorKind::InvalidInput,
                    "invalid numeric upload listener address",
                )
            })?;
        return match (server == "--upload-select-server", args.next()) {
            (false, None) => upload::serve(address, &directory, &token),
            (true, None) => upload::serve_selecting(address, &directory, &token, false),
            (true, Some(mode)) if mode == "--read-only" && args.next().is_none() => {
                upload::serve_selecting(address, &directory, &token, true)
            }
            _ => Err(io::Error::new(
                ErrorKind::InvalidInput,
                "usage: sill-storage --upload-server ADDRESS DIRECTORY TOKEN_FILE or --upload-select-server ADDRESS DIRECTORY TOKEN_FILE [--read-only]",
            )),
        };
    }
    let peer = args.next_if(|arg| arg == "--peer-mailbox").is_some();
    let (volume, attachment) = if args.next_if(|arg| arg == "--attach-manifest").is_some() {
        manifest_command::open(args)?
    } else {
        let (image, read_only, attachment) = parse_args(args)?;
        (image::open_volume(&image, read_only)?, attachment)
    };

    if peer {
        sill_storage::serve_peer_mailbox(attachment, volume)
    } else {
        sill_storage::serve_mailbox(attachment, volume)
    }
}

#[cfg(test)]
#[test]
fn parses_volume_image_access_and_arity() {
    let parse = |args: &[&str]| parse_args(args.iter().copied().map(OsString::from));
    assert_eq!(
        parse(&["volume.raw"]).unwrap(),
        ("volume.raw".into(), false, None)
    );
    assert_eq!(
        parse(&["--read-only", "volume.raw"]).unwrap(),
        ("volume.raw".into(), true, None)
    );
    assert_eq!(
        parse(&["--attachment-id", "1", "--read-only", "volume.raw"]).unwrap(),
        ("volume.raw".into(), true, Some(1))
    );
    for args in [
        &[][..],
        &["--read-only"],
        &["volume.raw", "extra"],
        &["--read-only", "volume.raw", "extra"],
        &["--attachment-id", "0", "volume.raw"],
        &["--attachment-id", "x", "volume.raw"],
        &["--attachment-id", "1"],
    ] {
        assert_eq!(parse(args).unwrap_err().kind(), ErrorKind::InvalidInput);
    }
}
