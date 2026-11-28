mod image;

use std::{
    env,
    ffi::{c_int, c_long, c_void},
    fs::File,
    io::{self, ErrorKind},
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    ptr::{self, NonNull},
    thread,
    time::Duration,
};

use sill_storage::{MAILBOX_SIZE, Mailbox};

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

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let image = args
        .next()
        .filter(|_| args.next().is_none())
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "usage: sill-storage IMAGE"))?;
    let mut volume = image::open_volume(&image)?;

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
    let mut mailbox = unsafe { Mailbox::from_mapping(base, MAILBOX_SIZE) }
        .ok_or_else(|| io::Error::other("invalid storage mailbox mapping"))?;
    println!("sill-storage: ready");
    loop {
        if !mailbox.poll(&mut volume) {
            thread::sleep(Duration::from_millis(1));
        }
    }
}
