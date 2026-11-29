use core::{
    arch::asm,
    fmt::Write,
    ptr::{addr_of, addr_of_mut},
};

use crate::{memory::GuestRole, serial::Serial};

use super::{
    HOST_AUX, XstatePolicy, clock, enter_vm, exits, guest_ram, initialize_svm,
    legacy::Legacy,
    platform,
    quantum::Quantum,
    smp::{AppCpu, Effect, GuestLapic},
    smp_mmio,
};

mod context;
mod topology;
use context::{VMCBS, XSTATE};

const AP: usize = 2;
const APP: usize = 1;
const ROLES: [GuestRole; 3] = [
    GuestRole::Driver,
    GuestRole::Application,
    GuestRole::Application,
];

pub(crate) fn run(entries: [u64; 2], tsc_khz: u64, linux: bool) -> ! {
    assert!(platform::is_qemu_tcg(), "sill.smp requires QEMU TCG");
    initialize_svm();
    let xstate = XstatePolicy::detect();
    let (mut regs, application) = context::prepare(entries, linux);
    let mut quantum = linux.then(Quantum::initialize);
    let mut devices: [Legacy; 2] = core::array::from_fn(|_| Legacy::new(tsc_khz));
    let mut active = [true, true, false];
    let mut lapic = if linux {
        GuestLapic::linux()
    } else {
        GuestLapic::new()
    };
    let _ = writeln!(Serial, "SILL_GUEST_START");
    loop {
        for (slot, role) in ROLES.into_iter().enumerate() {
            if !active[slot] {
                continue;
            }
            // SAFETY: Only this scheduler runs; each vCPU uses distinct saved state.
            let vmcb = unsafe { &mut *addr_of_mut!(VMCBS[slot].0) };
            let state = unsafe { &mut *addr_of_mut!(XSTATE[slot]) };
            vmcb.flush_tlb();
            if linux && slot != 0 {
                lapic.update_timer(
                    if slot == AP { AppCpu::Ap } else { AppCpu::Bsp },
                    clock::timestamp(),
                );
            }
            if linux
                && slot != 0
                && vmcb.can_inject_irq()
                && let Some(irq) =
                    lapic.accept_irq(if slot == AP { AppCpu::Ap } else { AppCpu::Bsp })
            {
                vmcb.inject_irq(irq);
            }
            if linux && slot != AP {
                devices[role.slot()].poll(vmcb);
            }
            unsafe {
                xstate.load(state);
                if let Some(quantum) = &mut quantum {
                    quantum.arm();
                }
                enter_vm(vmcb.address(), addr_of!(HOST_AUX) as u64, &mut regs[slot]);
                xstate.save(state);
            }
            if quantum.as_ref().is_some_and(|q| q.finish(vmcb.exit_code())) {
                continue;
            }
            if slot != 0 {
                let cpu = if slot == AP { AppCpu::Ap } else { AppCpu::Bsp };
                if linux && topology::handle(cpu, vmcb, &mut regs[slot]) {
                    continue;
                }
                // SAFETY: Both App vCPUs are stopped during the monitor's MMIO access.
                let ram = unsafe { guest_ram(role, false) };
                if let Some(effect) = smp_mmio::handle(&mut lapic, cpu, vmcb, &mut regs[slot], ram)
                {
                    if let Effect::LaunchAp { vector } = effect {
                        // SAFETY: Only the BSP can issue a launch and the AP has never run.
                        let ap = unsafe { &mut *addr_of_mut!(VMCBS[AP].0) };
                        ap.initialize_ap(
                            application.io,
                            application.msrs,
                            application.nested,
                            vector,
                            linux,
                        );
                        active[AP] = true;
                        if linux {
                            let _ = writeln!(Serial, "\nSILL_LINUX_SMP_SIPI vector={vector:#x}");
                        }
                    }
                    continue;
                }
            }
            if !devices[role.slot()].handle(vmcb, &mut regs[slot])
                && let Err(reason) = exits::handle(vmcb, &mut regs[slot])
            {
                active[slot] = false;
                if slot != 0 {
                    active[APP] = false;
                    active[AP] = false;
                    lapic.stop();
                }
                let _ = writeln!(
                    Serial,
                    "SILL_SMP_STOPPED cpu={slot} {reason:?} exit={:#x} rip={:#x} info1={:#x} info2={:#x}",
                    vmcb.exit_code(),
                    vmcb.rip(),
                    vmcb.exit_info1(),
                    vmcb.exit_info2()
                );
            }
        }
        if !active.into_iter().any(|run| run) {
            // SAFETY: No vCPU remains runnable.
            unsafe { asm!("hlt", options(nomem, nostack)) };
        }
    }
}
