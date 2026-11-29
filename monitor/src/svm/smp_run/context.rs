use core::ptr::addr_of_mut;

use crate::{linux, memory::GuestRole};

use super::super::{Aligned, GuestXstate, Registers, Vmcb, tables};

pub(super) static mut VMCBS: [Aligned<Vmcb>; 3] = [
    Aligned(Vmcb::zero()),
    Aligned(Vmcb::zero()),
    Aligned(Vmcb::zero()),
];
pub(super) static mut XSTATE: [GuestXstate; 3] = [
    GuestXstate::reset(),
    GuestXstate::reset(),
    GuestXstate::reset(),
];

pub(super) fn prepare(
    entries: [u64; 2],
    preemption: bool,
) -> ([Registers; 3], tables::TableAddresses) {
    tables::initialize_permissions(true, None, false);
    let driver = tables::initialize_guest(GuestRole::Driver, None);
    let application = tables::initialize_guest(GuestRole::Application, None);
    let mut regs: [Registers; 3] = core::array::from_fn(|_| Registers::default());

    for (slot, (layout, entry)) in [&driver, &application].into_iter().zip(entries).enumerate() {
        // SAFETY: The scheduler owns each private VMCB and has started neither guest.
        let vmcb = unsafe { &mut *addr_of_mut!(VMCBS[slot].0) };
        vmcb.initialize(
            layout.io,
            layout.msrs,
            layout.nested,
            entry,
            true,
            preemption,
            Vmcb::DEFAULT_ASID,
        );
        regs[slot].rsi = linux::BOOT_PARAMS as u64;
    }
    (regs, application)
}
