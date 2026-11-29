mod import_command;
mod manifest_command;

use std::{
    env,
    ffi::{OsString, c_int, c_long, c_void},
    fs::File,
    io::{self, ErrorKind},
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    ptr::{self, NonNull},
    thread,
    time::Duration,
};

use sill_storage::{MAILBOX_SIZE, Mailbox, image};

const O_NOFOLLOW: i32 = 0o400000;
const PROT_READ_WRITE: c_int = 3;
const MAP_SHARED: c_int = 1;

unsafe extern "C" {
    fn mmap(
        addr: *mut c_void,
        len: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: c_long,
    ) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
}

struct Mapping(*mut c_void);

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: The guard owns a successful mmap of MAILBOX_SIZE bytes.
        unsafe { munmap(self.0, MAILBOX_SIZE) };
    }
}

fn parse_args(
    mut args: impl Iterator<Item = OsString>,
) -> io::Result<(OsString, bool, Option<u64>)> {
    let mut first = args.next();
    let attachment = if first.as_deref().is_some_and(|arg| arg == "--attachment-id") {
        let id = args
            .next()
            .and_then(|arg| arg.to_str()?.parse::<u64>().ok())
            .filter(|id| *id != 0)
            .ok_or_else(|| {
                io::Error::new(ErrorKind::InvalidInput, "invalid attachment image ID")
            })?;
        first = args.next();
        Some(id)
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
    let (image, read_only, attachment) = parse_args(args)?;
    let volume = image::open_volume(&image, read_only)?;

    let device = File::options()
        .read(true)
        .write(true)
        .custom_flags(O_NOFOLLOW)
        .open("/dev/sill-storage")?;
    device.try_lock()?;
    // SAFETY: The dedicated device exposes exactly one coherent mailbox at offset zero.
    let base = unsafe {
        mmap(
            ptr::null_mut(),
            MAILBOX_SIZE,
            PROT_READ_WRITE,
            MAP_SHARED,
            device.as_raw_fd(),
            0,
        )
    };
    if base as isize == -1 {
        return Err(io::Error::last_os_error());
    }
    let mapping = Mapping(base);
    let base = NonNull::new(mapping.0.cast())
        .ok_or_else(|| io::Error::other("mailbox mapped at a null address"))?;
    // SAFETY: The mapping outlives this endpoint. The device lock keeps one
    // service instance active, and the monitor follows mailbox ownership.
    let mailbox = unsafe { Mailbox::from_mapping(base, MAILBOX_SIZE) }
        .ok_or_else(|| io::Error::other("invalid storage mailbox mapping"))?;
    let mut session = mailbox.bind_attachment(attachment, volume)?;
    println!("sill-storage: ready");
    loop {
        if !session.poll() {
            thread::sleep(Duration::from_millis(1));
        }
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
