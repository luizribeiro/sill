use core::ops::Range;

use crate::amdvi_pci::Capability;

const Q35_PAGE: u64 = 0xfed8_0000;
const PAGE_BYTES: u64 = 4096;

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Error {
    Platform,
    Location,
    Disabled,
}

pub(crate) struct Aperture(u64);

impl Aperture {
    /// The probe target must already be corroborated against the Q35 PCI function.
    pub(crate) fn admit(is_qemu_tcg: bool, capability: &Capability) -> Result<Self, Error> {
        if !is_qemu_tcg {
            return Err(Error::Platform);
        }
        if capability.function.segment != 0 || capability.mmio_base != Q35_PAGE {
            return Err(Error::Location);
        }
        if !capability.aperture_enabled {
            return Err(Error::Disabled);
        }
        Ok(Self(capability.mmio_base))
    }

    pub(crate) fn page(&self) -> Range<u64> {
        self.0..self.0 + PAGE_BYTES
    }
}
