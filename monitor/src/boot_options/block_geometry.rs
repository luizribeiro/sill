const SECTOR_BYTES: u64 = 512;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DiskGeometry(u64);

impl DiskGeometry {
    pub(crate) const DEFAULT: Self = Self(1024 * 1024);

    pub(crate) const fn from_bytes(bytes: u64) -> Option<Self> {
        // Driver positional I/O uses a signed offset.
        if bytes != 0 && bytes <= i64::MAX as u64 && bytes.is_multiple_of(SECTOR_BYTES) {
            Some(Self(bytes))
        } else {
            None
        }
    }

    pub(crate) const fn bytes(self) -> u64 {
        self.0
    }

    pub(crate) const fn sectors(self) -> u64 {
        self.0 / SECTOR_BYTES
    }
}
