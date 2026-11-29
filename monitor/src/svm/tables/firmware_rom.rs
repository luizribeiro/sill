#[cfg(any(kani, test, feature = "firmware-image"))]
use super::PAGE_SIZE;

#[cfg(kani)]
#[path = "firmware_proof.rs"]
mod proof;

pub(super) const ROM_TOP: usize = 1 << 32;
pub(super) const ROM_MAX: usize = 4 << 20;
const LEGACY_TOP: usize = 1 << 20;
const LEGACY_MAX: usize = 128 << 10;
const READ_EXECUTE: u64 = 5;

#[derive(Clone, Copy)]
pub(crate) struct FirmwareRom {
    host: usize,
    size: usize,
}

impl FirmwareRom {
    #[cfg(any(kani, test, feature = "firmware-image"))]
    pub(super) fn new(host: usize, size: usize) -> Option<Self> {
        (host >= PAGE_SIZE
            && host.is_multiple_of(PAGE_SIZE)
            && (PAGE_SIZE..=ROM_MAX).contains(&size)
            && size.is_multiple_of(PAGE_SIZE)
            && host
                .checked_add(size)
                .is_some_and(|end| end <= crate::memory::GUEST_BASE))
        .then_some(Self { host, size })
    }

    pub(crate) fn embedded() -> Option<Self> {
        #[cfg(feature = "firmware-image")]
        {
            const BYTES: &[u8] = include_bytes!(env!("SILL_GUEST_FIRMWARE"));
            static ROM: super::Aligned<[u8; BYTES.len()]> =
                super::Aligned(*include_bytes!(env!("SILL_GUEST_FIRMWARE")));
            Some(Self::new(ROM.0.as_ptr() as usize, ROM.0.len()).expect("invalid firmware ROM"))
        }
        #[cfg(not(feature = "firmware-image"))]
        {
            None
        }
    }

    pub(super) fn page(self, guest: usize) -> Option<u64> {
        let high = ROM_TOP - self.size..ROM_TOP;
        let low = LEGACY_TOP - self.size.min(LEGACY_MAX)..LEGACY_TOP;
        let offset = if high.contains(&guest) {
            guest - high.start
        } else if low.contains(&guest) {
            self.size - (LEGACY_TOP - guest)
        } else {
            return None;
        };
        Some((self.host + offset) as u64 | READ_EXECUTE)
    }
}
