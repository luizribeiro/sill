use std::{
    ffi::{c_int, c_long, c_void},
    fs::File,
    io,
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    ptr::{self, NonNull},
    thread,
    time::Duration,
};

use crate::{MAILBOX_SIZE, Mailbox, Volume};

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

pub(crate) struct Device {
    _mapping: Mapping,
    base: NonNull<u8>,
    _file: File,
}

pub fn serve_mailbox(attachment: Option<u64>, volume: Volume) -> io::Result<()> {
    Device::open()?.serve(attachment, volume)
}

impl Device {
    pub(crate) fn open() -> io::Result<Self> {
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
        Ok(Self {
            _mapping: mapping,
            base,
            _file: device,
        })
    }

    fn serve(&self, attachment: Option<u64>, volume: Volume) -> io::Result<()> {
        // SAFETY: The mapping outlives this locked endpoint.
        let mailbox = unsafe { Mailbox::from_mapping(self.base, MAILBOX_SIZE) }
            .ok_or_else(|| io::Error::other("invalid storage mailbox mapping"))?;
        let mut endpoint = mailbox.bind_attachment(attachment, volume)?;
        println!("sill-storage: ready");
        loop {
            if !endpoint.poll() {
                thread::sleep(Duration::from_millis(1));
            }
        }
    }
}
