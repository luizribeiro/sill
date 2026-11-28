use std::{
    io,
    sync::atomic::{AtomicU32, AtomicU64, Ordering},
};

pub(super) const OFFSET: usize = 0x20;

#[repr(C)]
pub(super) struct Readiness {
    pub(super) epoch: AtomicU64,
    image: AtomicU64,
    capacity: AtomicU64,
    flags: AtomicU32,
    version: AtomicU32,
    acknowledged: AtomicU64,
}

const _: () = assert!(std::mem::size_of::<Readiness>() == 0x28);

impl Readiness {
    pub(super) fn claim(
        &self,
        image: Option<u64>,
        capacity: u64,
        read_only: bool,
    ) -> io::Result<()> {
        let epoch = self.epoch.load(Ordering::Acquire);
        if epoch == 0 && image.is_none() {
            return Ok(());
        }
        if epoch == 0
            || image != Some(u64::from_le(self.image.load(Ordering::Relaxed)))
            || capacity != u64::from_le(self.capacity.load(Ordering::Relaxed))
            || u32::from(read_only) != u32::from_le(self.flags.load(Ordering::Relaxed))
            || u32::from_le(self.version.load(Ordering::Relaxed)) != 1
        {
            return Err(io::Error::other(
                "storage attachment offer does not match volume",
            ));
        }
        self.acknowledged
            .compare_exchange(0, epoch, Ordering::Release, Ordering::Relaxed)
            .map(|_| ())
            .map_err(|_| io::Error::other("storage attachment already claimed"))
    }
}
