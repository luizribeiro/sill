use core::{arch::x86_64::__cpuid_count, fmt::Write, num::NonZeroU32, ptr::addr_of_mut};

use crate::{
    linux::managed::Preparation,
    memory::GuestRole,
    serial::{ConsolePort, Serial},
};

use super::{
    Aligned, GuestXstate, Vmcb, demand::eager_retirement::EagerRetirement, guest_ram, tables,
};

pub(super) static mut VMCB: Aligned<Vmcb> = Aligned(Vmcb::zero());
pub(super) static mut XSTATE: GuestXstate = GuestXstate::reset();
const ASID: NonZeroU32 = NonZeroU32::new(2).unwrap();

enum Phase {
    Waiting,
    Preparing(Preparation),
    Ready(u64),
    Selected,
    Failed,
}

pub(super) struct Replacement(Phase);

impl Replacement {
    pub(super) fn new() -> Self {
        assert!(
            __cpuid_count(0x8000_000a, 0).ebx > ASID.get(),
            "managed reuse requires a fresh guest ASID"
        );
        ConsolePort::REPLACEMENT.initialize();
        Self(Phase::Waiting)
    }

    pub(super) fn selected(&self) -> bool {
        matches!(self.0, Phase::Selected)
    }

    pub(super) fn prepare(&mut self, retirement: &mut EagerRetirement, tsc_khz: u64) {
        if matches!(self.0, Phase::Waiting)
            && let Some(ram) = retirement.take()
        {
            match Preparation::new(ram, tsc_khz) {
                Ok(preparation) => self.0 = Phase::Preparing(preparation),
                Err(error) => self.fail(error),
            }
        }
        if let Phase::Preparing(preparation) = &mut self.0 {
            // SAFETY: Retirement yielded this exclusive, detached App window once.
            let ram = unsafe { guest_ram(GuestRole::Application, false) };
            match preparation.step(ram) {
                Ok(Some(entry)) => {
                    self.0 = Phase::Ready(entry);
                    let _ = writeln!(Serial, "\nSILL_MANAGED_REPLACEMENT_READY");
                }
                Ok(None) => {}
                Err(error) => self.fail(error),
            }
        }
    }

    pub(super) fn select(&mut self) -> bool {
        let Phase::Ready(entry) = self.0 else {
            return false;
        };
        let layout = tables::initialize_replacement();
        // SAFETY: Only the monitor owns this dormant VMCB and its fresh root.
        let vmcb = unsafe { &mut *addr_of_mut!(VMCB.0) };
        vmcb.initialize(
            layout.io,
            layout.msrs,
            layout.nested,
            entry,
            true,
            true,
            ASID,
        );
        self.0 = Phase::Selected;
        let _ = writeln!(
            Serial,
            "\nSILL_MANAGED_REPLACEMENT_SELECTED asid={} root={:#x}",
            ASID.get(),
            layout.nested
        );
        true
    }

    fn fail(&mut self, error: &str) {
        self.0 = Phase::Failed;
        let _ = writeln!(Serial, "\nSILL_MANAGED_REPLACEMENT_PREPARE_FAILED {error}");
    }
}
