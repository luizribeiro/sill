use core::arch::x86_64::__cpuid_count;

use crate::inspection::{Aperture, Observation};

use super::{EFER, NXE, msr, platform};

#[path = "amdvi_probe/mapping.rs"]
mod mapping;

const PAT: u32 = 0x277;
const PAT_UC_SLOT: u32 = 3;
const UC: u8 = 0;

#[derive(Debug)]
pub(crate) enum Error {
    Cpu,
    Cache,
    Mapping,
    Registers,
}

pub(crate) struct Report {
    pub observation: Observation,
    pub pte: u64,
    pub pat: u8,
}

/// The caller must own the boot CPU and finish the probe before guest setup.
pub(crate) unsafe fn inspect_amdvi(aperture: &Aperture) -> Result<Report, Error> {
    if !platform::is_qemu_tcg()
        || __cpuid_count(0x80000000, 0).eax < 0x80000001
        || __cpuid_count(0x80000001, 0).edx & (1 << 20) == 0
        || __cpuid_count(1, 0).edx & (1 << 16) == 0
    {
        return Err(Error::Cpu);
    }
    // SAFETY: CPUID admits these host MSRs and this early boot CPU owns them.
    let pat = unsafe { msr::read_msr(PAT) };
    let pat = (pat >> (PAT_UC_SLOT * 8)) as u8;
    if pat != UC {
        return Err(Error::Cache);
    }
    unsafe { msr::set_bits(EFER, NXE) };
    if unsafe { msr::read_msr(EFER) } & NXE == 0 {
        return Err(Error::Cpu);
    }
    // SAFETY: Host NXE is active, the selected PAT slot is UC, and no guest runs.
    let window = unsafe { mapping::Window::install(aperture) }?;
    let observation = aperture
        .observe(|address| {
            aperture
                .read_offset(address)
                .map(|offset| unsafe { window.read(offset) })
        })
        .map_err(|_| Error::Registers)?;
    let pte = window.leaf() & !(1 << 5);
    if pte != aperture.read_only_uc_leaf() {
        return Err(Error::Mapping);
    }
    window.finish()?;
    Ok(Report {
        observation,
        pte,
        pat,
    })
}
