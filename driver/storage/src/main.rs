mod import_command;
mod manifest_command;

use std::{
    env,
    ffi::OsString,
    io::{self, ErrorKind},
};

use sill_storage::{IMAGE_SIZE, image, upload};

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
        if server == "--upload-select-server" {
            let (read_only, capacity) = selection_policy(args)?;
            return upload::serve_selecting_at_capacity(
                address, &directory, &token, read_only, capacity,
            );
        }
        if args.next().is_none() {
            return upload::serve(address, &directory, &token);
        }
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "usage: sill-storage --upload-server ADDRESS DIRECTORY TOKEN_FILE",
        ));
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

fn selection_policy(args: impl Iterator<Item = OsString>) -> io::Result<(bool, u64)> {
    let usage = || {
        io::Error::new(
            ErrorKind::InvalidInput,
            "usage: sill-storage --upload-select-server ADDRESS DIRECTORY TOKEN_FILE [--read-only] [--bytes LENGTH]",
        )
    };
    let mut args = args.peekable();
    let read_only = args.next_if(|arg| arg == "--read-only").is_some();
    let capacity = if args.next_if(|arg| arg == "--bytes").is_some() {
        args.next()
            .and_then(|arg| arg.to_str()?.parse().ok())
            .ok_or_else(usage)?
    } else {
        IMAGE_SIZE
    };
    if args.next().is_some() {
        return Err(usage());
    }
    Ok((read_only, capacity))
}

#[cfg(test)]
#[test]
fn selects_the_default_or_an_explicit_capacity_from_the_cli() {
    let parse = |values: &[&str]| selection_policy(values.iter().copied().map(OsString::from));
    assert_eq!(parse(&[]).unwrap(), (false, IMAGE_SIZE));
    assert_eq!(parse(&["--read-only"]).unwrap(), (true, IMAGE_SIZE));
    assert_eq!(
        parse(&["--read-only", "--bytes", "2097152"]).unwrap(),
        (true, 2 * IMAGE_SIZE)
    );
    for bad in [
        &["--bytes"][..],
        &["--bytes", "bad"],
        &["--bytes", "512", "extra"],
    ] {
        assert_eq!(parse(bad).unwrap_err().kind(), ErrorKind::InvalidInput);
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
