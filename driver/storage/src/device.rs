use std::{
    ffi::{c_int, c_long, c_void},
    fs::File,
    io,
    num::NonZeroU64,
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    ptr::{self, NonNull},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

use crate::{MAILBOX_SIZE, Mailbox, MailboxSession, Volume};

const O_NOFOLLOW: i32 = 0o400000;
const PROT_READ_WRITE: c_int = 3;
const MAP_SHARED: c_int = 1;
const OFFER: usize = 0x20;
const SELECTION: usize = 0x48;
const ACCEPTANCE: usize = 0x50;
const SELECTION_TIMEOUT: Duration = Duration::from_secs(5);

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

pub(crate) struct Session<'device> {
    device: &'device Device,
    endpoint: MailboxSession,
}

pub fn serve_mailbox(attachment: Option<u64>, volume: Volume) -> io::Result<()> {
    Device::open()?.bind(attachment, volume)?.serve()
}

pub fn serve_peer_mailbox(attachment: Option<u64>, volume: Volume) -> io::Result<()> {
    Device::open_path("/dev/sill-storage-peer")?
        .bind(attachment, volume)?
        .serve()
}

impl Device {
    pub(crate) fn open() -> io::Result<Self> {
        Self::open_path("/dev/sill-storage")
    }

    fn open_path(path: &str) -> io::Result<Self> {
        let device = File::options()
            .read(true)
            .write(true)
            .custom_flags(O_NOFOLLOW)
            .open(path)?;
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

    pub(crate) fn select(&self, image: NonZeroU64) -> io::Result<()> {
        let offer = self.field(OFFER);
        if offer.load(Ordering::Acquire) != 0 {
            return Err(io::Error::other("storage offer already exists"));
        }
        self.field(SELECTION)
            .compare_exchange(0, image.get().to_le(), Ordering::Release, Ordering::Relaxed)
            .map_err(|_| io::Error::other("storage image already selected"))?;
        self.wait_for_epoch(OFFER)
    }

    fn wait_for_epoch(&self, offset: usize) -> io::Result<()> {
        let field = self.field(offset);
        let deadline = Instant::now() + SELECTION_TIMEOUT;
        while field.load(Ordering::Acquire) != 1u64.to_le() {
            if Instant::now() >= deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    fn field(&self, offset: usize) -> &AtomicU64 {
        // SAFETY: The mapped device provides aligned atomic control fields.
        // All callers use the shared wire offsets inside the first page.
        unsafe { self.base.add(offset).cast::<AtomicU64>().as_ref() }
    }

    pub(crate) fn bind(&self, attachment: Option<u64>, volume: Volume) -> io::Result<Session<'_>> {
        // SAFETY: Session cannot outlive the mapped, locked device. The
        // monitor follows mailbox ownership and keeps any published offer fixed.
        let mailbox = unsafe { Mailbox::from_mapping(self.base, MAILBOX_SIZE) }
            .ok_or_else(|| io::Error::other("invalid storage mailbox mapping"))?;
        let endpoint = mailbox.bind_attachment(attachment, volume)?;
        println!("sill-storage: ready");
        Ok(Session {
            device: self,
            endpoint,
        })
    }
}

impl Session<'_> {
    pub(crate) fn wait_for_acceptance(&self) -> io::Result<()> {
        self.device.wait_for_epoch(ACCEPTANCE)
    }

    pub(crate) fn serve(mut self) -> ! {
        loop {
            if !self.endpoint.poll() {
                thread::sleep(Duration::from_millis(1));
            }
        }
    }
}
