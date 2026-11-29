use core::ops::Range;

use crate::amdvi_pci::Capability;

const Q35_PAGE: u64 = 0xfed8_0000;
const PAGE_BYTES: u64 = 4096;

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Error {
    Platform,
    Location,
    Disabled,
    Unavailable,
    Configured,
}

pub(crate) struct Aperture(u64);

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Observation {
    pub extended_features: u64,
}

#[repr(u64)]
enum Register {
    DeviceTable = 0,
    CommandBuffer = 8,
    EventLog = 0x10,
    Control = 0x18,
    ExtendedFeatures = 0x30,
}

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

    /// The caller supplies ordered, naturally aligned 64-bit reads of the admitted page.
    pub(crate) fn observe(
        &self,
        mut read: impl FnMut(u64) -> Option<u64>,
    ) -> Result<Observation, Error> {
        let mut register = |reg: Register| read(self.0 + reg as u64).ok_or(Error::Unavailable);
        for reg in [
            Register::Control,
            Register::DeviceTable,
            Register::CommandBuffer,
            Register::EventLog,
        ] {
            if register(reg)? != 0 {
                return Err(Error::Configured);
            }
        }
        Ok(Observation {
            extended_features: register(Register::ExtendedFeatures)?,
        })
    }
}
