use core::{
    arch::{asm, global_asm, x86_64::__cpuid_count},
    fmt::Write,
    mem::{offset_of, size_of},
    num::{NonZeroU32, NonZeroU64},
    ptr::{addr_of, addr_of_mut, write_bytes},
    slice,
};

use crate::{
    boot_options::block_geometry::DiskGeometry,
    linux,
    memory::{GuestRam, GuestRole, MAX_GUESTS, storage_layout::MailboxLayout},
    serial::{ConsolePort, Serial},
};

mod amd_chipset;
mod amdvi_probe;
pub(crate) mod clock;
mod console_output;
pub(crate) mod demand;
mod exits;
mod firmware_apic;
mod firmware_block;
#[cfg(feature = "firmware-vars")]
mod firmware_flash;
#[cfg(feature = "firmware-vars")]
mod firmware_flash_io;
mod firmware_fwcfg;
mod firmware_fwcfg_io;
mod firmware_pci;
mod firmware_pm_timer;
mod firmware_role;
mod firmware_tpm;
mod gpr;
mod io;
mod legacy;
mod lifecycle;
mod locked_iopm;
mod mmio;
mod mmio_decode;
mod msr;
mod net_link;
pub(crate) mod network;
mod paging;
mod pata;
mod pic;
pub(crate) mod platform;
mod quantum;
mod replacement;
mod smp;
mod smp_mmio;
pub(crate) mod smp_run;
mod stats;
pub(crate) mod storage;
mod storage_admission;
mod tables;
mod turns;
mod uart;
mod upstream;
pub(crate) mod vmcb;
mod watchdog;
mod xstate;
pub(crate) use amdvi_probe::inspect_amdvi;
use demand::{eager_retirement::EagerRetirement, shared::Shared};
pub(crate) use tables::FirmwareRom;
use vmcb::Vmcb;
use xstate::{GuestXstate, XstatePolicy};

global_asm!(include_str!("entry.S"));

pub(crate) const PAGE_SIZE: usize = 4096;
const EFER: u32 = 0xc0000080;
const VM_HSAVE_PA: u32 = 0xc0010117;
const NXE: u64 = 1 << 11;
const SVME: u64 = 1 << 12;

#[repr(C, align(4096))]
struct Aligned<T>(T);

#[repr(C)]
#[derive(Default)]
struct Registers {
    rbx: u64,
    rcx: u64,
    rdx: u64,
    rsi: u64,
    rdi: u64,
    rbp: u64,
    extended: [u64; 8],
}

const _: () = assert!(offset_of!(Registers, extended) == 48 && size_of::<Registers>() == 112);

static mut VMCBS: [Aligned<Vmcb>; MAX_GUESTS] = [const { Aligned(Vmcb::zero()) }; MAX_GUESTS];
static mut HOST_AUX: Aligned<[u8; PAGE_SIZE]> = Aligned([0; PAGE_SIZE]);
static mut HOST_SAVE: Aligned<[u8; PAGE_SIZE]> = Aligned([0; PAGE_SIZE]);
static mut GUEST_XSTATE: [GuestXstate; MAX_GUESTS] = [const { GuestXstate::reset() }; MAX_GUESTS];

unsafe extern "C" {
    fn enter_vm(vmcb: u64, host_aux: u64, registers: *mut Registers);
}

use firmware_role::FirmwareRole;

pub(crate) struct GuestBoot {
    linux: [u64; MAX_GUESTS],
    firmware: Option<(FirmwareRole, FirmwareRom)>,
}

impl GuestBoot {
    pub(crate) fn linux(entries: [u64; MAX_GUESTS]) -> Self {
        Self {
            linux: entries,
            firmware: None,
        }
    }

    pub(crate) fn firmware(entries: [u64; MAX_GUESTS], role: GuestRole, rom: FirmwareRom) -> Self {
        let owner = FirmwareRole::new(role).expect("invalid firmware guest role");
        Self {
            linux: entries,
            firmware: Some((owner, rom)),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Preemption {
    Tcg,
    NestedKvm,
}

pub fn run(
    roles: &[GuestRole],
    boot: GuestBoot,
    tsc_khz: Option<u64>,
    networking: bool,
    storage_mailbox: Option<MailboxLayout>,
    storage_read_only: [bool; 2],
    storage_geometry: [DiskGeometry; 2],
    driver_pata: bool,
    preemption: Option<Preemption>,
    scheduling_stats: bool,
    reserve_driver: bool,
    watchdog_ib700: bool,
    demand_application: bool,
    storage_ready: bool,
    storage_select: bool,
    guest_serial: bool,
    managed: bool,
    locked_application_io: bool,
    managed_reuse: bool,
    mut shared: Option<Shared>,
) -> ! {
    assert!(
        !demand_application
            || (roles.len() == 2 && !networking && storage_mailbox.is_none() && !driver_pata),
        "sparse Application RAM requires the CPU-only dual profile"
    );
    let concurrent_applications = roles.contains(&GuestRole::ApplicationPeer);
    let firmware_application = boot
        .firmware
        .is_some_and(|(owner, _)| owner.owns(GuestRole::Application));
    let direct_ram = !demand_application && shared.is_none();
    if concurrent_applications {
        assert!(locked_application_io);
        assert!(
            __cpuid_count(0x8000_000a, 0).ebx > MAX_GUESTS as u32,
            "concurrent Applications require a distinct ASID for every guest"
        );
    }
    if let Some((owner, _)) = boot.firmware {
        assert!(owner.admitted(roles), "invalid firmware guest roles");
        assert!(
            !owner.owns(GuestRole::Application)
                || __cpuid_count(0x8000_000a, 0).ebx > owner.asid().get(),
            "firmware Application requires its own ASID"
        );
    }
    let _host_nx = initialize_svm();
    let mut firmware_apic = boot
        .firmware
        .map(|(owner, rom)| firmware_apic::FirmwareApic::new(owner, rom));
    #[cfg(feature = "firmware-vars")]
    let mut firmware_flash = boot.firmware.map(|(owner, rom)| {
        assert!(_host_nx, "firmware variable flash requires host nested NX");
        // SAFETY: The sole firmware vCPU has never started and owns its variable bank.
        unsafe { firmware_flash_io::VariableFlash::new(owner, rom) }
    });
    let mut firmware_cfg = boot
        .firmware
        .map(|(owner, rom)| firmware_fwcfg_io::FirmwareConfig::new(owner, rom));
    let firmware_rate = boot.firmware.map(|_| {
        tsc_khz
            .and_then(|khz| khz.checked_mul(1000))
            .and_then(NonZeroU64::new)
            .expect("firmware requires a calibrated TSC")
    });
    let mut firmware_pci = firmware_rate.map(|rate| {
        let mut pci = firmware_pci::PciConfig::new(guest_serial);
        if firmware_application {
            pci.enable_block();
        }
        (pci, firmware_pm_timer::Timer::new(clock::timestamp(), rate))
    });
    let virtual_legacy = roles.len() > 1 || boot.firmware.is_some();
    let xstate = virtual_legacy.then(XstatePolicy::detect);
    let mut quantum = preemption.map(|mode| match mode {
        Preemption::Tcg => quantum::Quantum::initialize(),
        Preemption::NestedKvm => {
            quantum::Quantum::initialize_nested_kvm(tsc_khz.expect("preemption requires TSC rate"))
        }
    });
    let mut kvm_driver_timer_seen = false;
    let mut stats = scheduling_stats
        .then(|| stats::Stats::new(tsc_khz.expect("scheduling stats require a calibrated TSC")));
    let mut network = networking.then(|| {
        network::Network::discover(storage_mailbox, concurrent_applications)
            .expect("missing QEMU upstream NIC at 00:05.0")
    });
    let mut storage = storage_mailbox.map(|layout| {
        storage::Ports::new(
            tsc_khz.expect("storage requires a TSC rate"),
            layout,
            storage_read_only,
            storage_geometry,
            firmware_application,
        )
    });
    let pata = driver_pata.then(|| pata::Pata::initialize(preemption.is_some()));
    tables::initialize_permissions(
        virtual_legacy,
        network.as_ref().map(network::Network::upstream_ports),
        pata.is_some(),
    );
    if locked_application_io {
        tables::lock_application_io();
        let _ = writeln!(Serial, "SILL_APPLICATION_IO_LOCKED");
    }
    let mut legacy =
        core::array::from_fn::<_, MAX_GUESTS, _>(|_| legacy::Legacy::new(tsc_khz.unwrap_or(0)));
    let standalone_firmware = boot
        .firmware
        .is_some_and(|(owner, _)| owner.owns(GuestRole::Single));
    if guest_serial && standalone_firmware {
        legacy[GuestRole::Single.slot()].attach_console(ConsolePort::FIRMWARE);
    } else if guest_serial {
        legacy[GuestRole::Driver.slot()].attach_console(ConsolePort::DRIVER);
        legacy[GuestRole::Application.slot()].attach_console(ConsolePort::APPLICATION);
        if concurrent_applications {
            legacy[GuestRole::ApplicationPeer.slot()].attach_console(ConsolePort::APPLICATION_PEER);
        }
    }
    let mut registers = core::array::from_fn::<_, MAX_GUESTS, _>(|_| Registers::default());
    let mut lifecycle = managed.then(|| lifecycle::Slots::new(concurrent_applications));
    let mut replacement = managed_reuse.then(replacement::Replacement::new);
    for (index, &role) in roles.iter().enumerate() {
        // SAFETY: Guest roles select distinct page-aligned slots owned by this loop.
        let vmcb = unsafe { &mut *addr_of_mut!(VMCBS[role.slot()].0) };
        if let Some((owner, rom)) = boot.firmware.filter(|(owner, _)| owner.owns(role)) {
            legacy[role.slot()].configure_firmware_rtc(
                crate::memory::GUEST_SIZE,
                firmware_rate.expect("firmware requires a calibrated TSC"),
            );
            let tables = tables::initialize_firmware(owner, rom);
            #[cfg(feature = "firmware-vars")]
            if let Some(flash) = &firmware_flash {
                flash.publish_array();
            }
            vmcb.initialize_reset(
                tables.io,
                tables.msrs,
                tables.nested,
                preemption.is_some(),
                owner.asid(),
            );
            registers[role.slot()].rdx = u64::from(__cpuid_count(1, 0).eax);
            continue;
        }
        let entry = boot.linux[index];
        if entry == 0
            && let Some(device) = application_lifecycle(&mut lifecycle, role)
        {
            device.prepare_failed();
            continue;
        }
        let leaf_tables = shared
            .as_ref()
            .and_then(|sparse| sparse.leaf_tables(role))
            .or_else(|| {
                (demand_application && role == GuestRole::Application).then(demand::leaf_tables)
            });
        let tables = tables::initialize_guest(role, leaf_tables);
        let asid = if concurrent_applications {
            NonZeroU32::new(role.slot() as u32 + 1).expect("nonzero guest ASID")
        } else {
            Vmcb::DEFAULT_ASID
        };
        if concurrent_applications {
            let _ = writeln!(
                Serial,
                "SILL_CONCURRENT_GUEST {role:?} asid={} root={:#x}",
                asid.get(),
                tables.nested
            );
        }
        if managed_reuse && role == GuestRole::Application {
            let _ = writeln!(
                Serial,
                "SILL_MANAGED_ORIGINAL_SELECTED asid={} root={:#x}",
                Vmcb::DEFAULT_ASID.get(),
                tables.nested
            );
        }
        vmcb.initialize(
            tables.io,
            tables.msrs,
            tables.nested,
            entry,
            virtual_legacy,
            preemption.is_some(),
            asid,
        );
        registers[role.slot()].rsi = linux::BOOT_PARAMS as u64;
    }
    if demand_application {
        demand::report();
    }
    if let Some(sparse) = &shared {
        sparse.report();
    }
    let mut startup = [GuestRole::Application, GuestRole::ApplicationPeer].map(|role| {
        let layout = storage_mailbox.filter(|_| storage_ready)?;
        let slot = role.slot() - GuestRole::Application.slot();
        storage::Startup::new(
            tsc_khz.expect("storage startup requires a TSC rate"),
            layout,
            role,
            storage_read_only[slot],
            storage_geometry[slot],
            storage_select,
        )
    });
    let _ = writeln!(Serial, "SILL_GUEST_START");
    let mut stopped = [false; MAX_GUESTS];
    let mut revocation = demand::revocation::Revocation::Dormant;
    let mut managed_retirement = match preemption {
        Some(Preemption::NestedKvm) => EagerRetirement::reserve_until_reboot(),
        _ => EagerRetirement::new(),
    };
    let mut watchdog = watchdog_ib700.then(|| {
        let device = watchdog::Ib700::arm(tsc_khz.expect("watchdog requires a monitor TSC rate"));
        let _ = writeln!(Serial, "SILL_WATCHDOG_ARMED IB700");
        device
    });
    let schedule = turns::schedule(roles, reserve_driver);
    loop {
        for &role in schedule {
            let firmware_target = boot.firmware.filter(|(owner, _)| owner.owns(role));
            // A Driver can claim an attachment before the operator creates its guest.
            if role.is_application() {
                let peer = role == GuestRole::ApplicationPeer;
                match storage_admission::advance(
                    peer,
                    &mut startup,
                    &mut stopped[role.slot()],
                    lifecycle.as_mut(),
                    storage::Startup::state,
                ) {
                    storage_admission::Update::NoGate => {}
                    storage_admission::Update::Waiting | storage_admission::Update::Cancelled => {
                        continue;
                    }
                    storage_admission::Update::Ready => {
                        if storage_mailbox == Some(MailboxLayout::Pair) {
                            let _ = writeln!(Serial, "\nSILL_STORAGE_ATTACHMENT_READY {role:?}");
                        } else {
                            let _ = writeln!(Serial, "\nSILL_STORAGE_ATTACHMENT_READY");
                        }
                        if firmware_target.is_some() {
                            let _ = writeln!(Serial, "SILL_FIRMWARE_ATTACHMENT_READY");
                        }
                    }
                    storage_admission::Update::Expired => {
                        if storage_mailbox == Some(MailboxLayout::Pair) {
                            let _ = writeln!(Serial, "\nSILL_STORAGE_STARTUP_EXPIRED {role:?}");
                        } else {
                            let _ = writeln!(Serial, "\nSILL_STORAGE_STARTUP_EXPIRED");
                        }
                        continue;
                    }
                }
                if !storage_admission::entry_allowed(
                    peer,
                    stopped[role.slot()],
                    lifecycle.as_ref(),
                    &startup,
                ) {
                    continue;
                }
            } else if !runnable(role, &stopped, lifecycle.as_ref()) {
                continue;
            }
            if demand_application && role == GuestRole::Driver {
                demand::scrub(&revocation);
            }
            if role == GuestRole::Driver
                && let Some(sparse) = &mut shared
            {
                sparse.scrub();
            }
            if managed
                && role == GuestRole::Driver
                && let Some(pages) = managed_retirement.scrub(|address| {
                    // SAFETY: The managed CPU-only App window has been detached and flushed.
                    unsafe { write_bytes(address as *mut u8, 0, PAGE_SIZE) };
                })
            {
                let _ = writeln!(Serial, "\nSILL_MANAGED_APPLICATION_SCRUBBED pages={pages}");
            }
            if role == GuestRole::Driver
                && let Some(next) = &mut replacement
            {
                next.prepare(&mut managed_retirement, tsc_khz.expect("managed TSC rate"));
            }
            let selected_replacement = replacement
                .as_ref()
                .is_some_and(replacement::Replacement::selected);
            let second_app = role == GuestRole::Application && selected_replacement;
            // SAFETY: The monitor is the unique owner of each VMCB slot.
            let vmcb = unsafe {
                if second_app {
                    &mut *addr_of_mut!(replacement::VMCB.0)
                } else {
                    &mut *addr_of_mut!(VMCBS[role.slot()].0)
                }
            };
            let role_regs = &mut registers[role.slot()];
            let role_legacy = &mut legacy[role.slot()];
            // SAFETY: VMCB and host save state have fixed, aligned identity-mapped addresses.
            unsafe {
                if let Some(xstate) = xstate {
                    let flush = revocation.request(role);
                    let managed_flush = managed_retirement.request(role);
                    let shared_flush = shared.as_ref().and_then(|sparse| sparse.request(role));
                    if flush.is_some() || managed_flush.is_some() || shared_flush.is_some() {
                        vmcb.request_revocation_flush();
                    } else {
                        vmcb.flush_tlb();
                    }
                    if let Some(network) = &mut network {
                        network.poll(role, role_legacy, |candidate| {
                            runnable(candidate, &stopped, lifecycle.as_ref())
                                && (!candidate.is_application()
                                    || startup[candidate.slot() - GuestRole::Application.slot()]
                                        .is_none())
                        });
                    }
                    if let Some(ports) = &mut storage {
                        if let Some((owner, _)) = firmware_target {
                            if firmware_pci
                                .as_ref()
                                .is_some_and(|(pci, _)| pci.block_dma_enabled())
                                && let Some(disk) = ports.by_role(role)
                            {
                                firmware_block::poll(owner, disk);
                            }
                        } else {
                            storage::poll(ports, role, role_legacy);
                        }
                    }
                    if role == GuestRole::Driver
                        && pata.as_ref().is_some_and(pata::Pata::take_interrupt)
                    {
                        role_legacy.pic.raise(pata::DRIVER_IRQ);
                    }
                    if firmware_target.is_some()
                        && let Some(apic) = &mut firmware_apic
                    {
                        apic.poll(vmcb);
                    }
                    role_legacy.poll(vmcb);
                    if role == GuestRole::Driver
                        && let Some(stats) = &mut stats
                        && let Some(report) = stats.driver_boundary(stats::timestamp())
                    {
                        let _ = writeln!(Serial, "\n{report}");
                        stats.start(stats::timestamp());
                    }
                    let guest = if second_app {
                        &mut *addr_of_mut!(replacement::XSTATE)
                    } else {
                        &mut *addr_of_mut!(GUEST_XSTATE[role.slot()])
                    };
                    xstate.load(guest);
                    if let Some(quantum) = &mut quantum {
                        quantum.arm();
                    }
                    let started = stats.as_ref().map(|_| stats::timestamp());
                    enter_vm(vmcb.address(), addr_of!(HOST_AUX) as u64, role_regs);
                    let finished = started.map(|_| stats::timestamp());
                    xstate.save(guest);
                    if let (Some(stats), Some(started), Some(finished)) =
                        (&mut stats, started, finished)
                    {
                        stats.entered(role, started, finished);
                    }
                    if let Some(device) = application_lifecycle(&mut lifecycle, role) {
                        device.record_entry(vmcb.exit_code() != u64::MAX);
                    }
                    if let Some(quantum) = &quantum
                        && quantum.finish(vmcb.exit_code())
                    {
                        if matches!(preemption, Some(Preemption::NestedKvm))
                            && role == GuestRole::Driver
                            && !kvm_driver_timer_seen
                        {
                            kvm_driver_timer_seen = true;
                            let _ = writeln!(Serial, "\nSILL_KVM_DRIVER_TIMER_ACK");
                        }
                        continue;
                    }
                    if let Some(exit) = flush.as_ref().map(|_| vmcb.exit_code())
                        && revocation.observe(flush, exit)
                    {
                        let _ = writeln!(
                            Serial,
                            "\nSILL_DEMAND_QEMU_TLB_FLUSH_CONFIRMED exit={exit:#x}"
                        );
                    }
                    if managed_retirement.observe(managed_flush, vmcb.exit_code()) {
                        let _ = writeln!(Serial, "\nSILL_MANAGED_QEMU_TLB_FLUSH_CONFIRMED");
                    }
                    if let (Some(sparse), Some(request)) = (&mut shared, shared_flush) {
                        sparse.observe(request, vmcb.exit_code());
                    }
                } else {
                    enter_vm(vmcb.address(), addr_of!(HOST_AUX) as u64, role_regs);
                }
            }
            if let Some(device) = &mut lifecycle
                && handle_lifecycle_access(
                    vmcb,
                    role,
                    device,
                    &mut managed_retirement,
                    replacement.as_mut(),
                )
            {
                if !selected_replacement
                    && replacement
                        .as_ref()
                        .is_some_and(replacement::Replacement::selected)
                {
                    let slot = GuestRole::Application.slot();
                    registers[slot] = Registers {
                        rsi: linux::BOOT_PARAMS as u64,
                        ..Registers::default()
                    };
                    legacy[slot] = legacy::Legacy::new(tsc_khz.unwrap_or(0));
                    legacy[slot].attach_console(ConsolePort::REPLACEMENT);
                    stopped[slot] = false;
                }
                continue;
            }
            let demand_result = if let Some(sparse) = &shared {
                sparse.fault(role, vmcb)
            } else if demand_application {
                demand::handle(role, vmcb)
            } else {
                Ok(false)
            };
            if matches!(demand_result, Ok(true)) {
                continue;
            }
            if direct_ram
                && !second_app
                && firmware_target.is_none()
                && amd_chipset::handle(vmcb, role_regs, || {
                    // SAFETY: Guest physical addresses index this stopped guest's private eager RAM.
                    unsafe { guest_ram(role, storage_mailbox) }
                })
            {
                continue;
            }
            if network
                .as_mut()
                .is_some_and(|network| network.handle(role, vmcb, role_regs))
                || (firmware_target.is_none()
                    && storage
                        .as_mut()
                        .is_some_and(|storage| storage::handle(storage, role, vmcb, role_regs)))
            {
                continue;
            }
            let firmware_result = if let Some((owner, rom)) = firmware_target {
                if let Some((pci, timer)) = &mut firmware_pci
                    && vmcb.exit_code() == 0x7b
                    && let Some(io) = io::IoExit::decode(vmcb.exit_info1())
                {
                    let write = (!io.input).then(|| vmcb.rax() as u32);
                    let value = if let Some(offset) =
                        pci.block_configuration_offset(io.port, io.width)
                        && let Some(disk) = storage.as_mut().and_then(|ports| ports.by_role(role))
                    {
                        disk.pci_access(offset, io.width, write)
                    } else {
                        pci.access(io.port, io.width, write).or_else(|| {
                            (io.input && io.width == 4 && pci.pm_timer_port() == Some(io.port))
                                .then(|| timer.read(clock::timestamp()))
                        })
                    };
                    if let Some(value) = value {
                        vmcb.finish_io(io, value);
                        continue;
                    }
                }
                if let Some((pci, _)) = &firmware_pci
                    && let Some(disk) = storage.as_mut().and_then(|ports| ports.by_role(role))
                    && firmware_block::mmio(owner, rom, pci, disk, vmcb, role_regs).is_some()
                {
                    continue;
                }
                #[cfg(feature = "firmware-vars")]
                if let Some(flash) = &mut firmware_flash
                    && flash.handle(vmcb, role_regs).is_some()
                {
                    continue;
                }
                if firmware_tpm::handle(vmcb, role_regs, owner, rom) {
                    continue;
                }
                let configuration = firmware_cfg
                    .as_mut()
                    .map_or(Ok(false), |cfg| cfg.handle(vmcb, role_regs));
                if matches!(configuration, Ok(true)) {
                    continue;
                }
                configuration.and_then(|_| {
                    firmware_apic
                        .as_mut()
                        .map_or(Ok(false), |apic| apic.handle(vmcb, role_regs))
                })
            } else {
                Ok(false)
            };
            if matches!(firmware_result, Ok(true)) {
                continue;
            }
            if (!virtual_legacy || !role_legacy.handle(vmcb, role_regs))
                && let Err(reason) = firmware_result
                    .and(demand_result)
                    .and_then(|_| exits::handle(vmcb, role_regs))
            {
                stopped[role.slot()] = true;
                if concurrent_applications && role.is_application() {
                    if let Some(sparse) = &mut shared {
                        sparse.retire(role);
                    } else {
                        tables::detach_guest(role);
                    }
                }
                if let Some(device) = application_lifecycle(&mut lifecycle, role) {
                    device.record_exit(matches!(reason, exits::GuestExit::Shutdown));
                    if !concurrent_applications {
                        retire_managed_app(&mut managed_retirement, second_app);
                    }
                }
                let _ = writeln!(Serial, "SILL_GUEST_STOPPED {role:?} {reason:?}");
                let (code, rip) = (vmcb.exit_code(), vmcb.rip());
                let (info1, info2) = (vmcb.exit_info1(), vmcb.exit_info2());
                let _ = writeln!(
                    Serial,
                    "exit {code:#x} rip {rip:#x} info {info1:#x} {info2:#x}"
                );
                if demand_application && role == GuestRole::Application {
                    demand::retire();
                    revocation.detached();
                    let _ = writeln!(Serial, "\nSILL_DEMAND_CPU_REVOCATION_PENDING");
                }
            }
        }
        let idle = roles
            .iter()
            .all(|&role| !runnable(role, &stopped, lifecycle.as_ref()));
        if let Some(watchdog) = &mut watchdog {
            watchdog.progress();
            if idle {
                quantum
                    .as_ref()
                    .expect("watchdog requires preemption")
                    .wait_idle();
            }
        } else if idle {
            // SAFETY: There are no remaining guests to schedule.
            unsafe { asm!("hlt", options(nomem, nostack)) };
        }
    }
}

fn handle_lifecycle_access(
    vmcb: &mut Vmcb,
    role: GuestRole,
    device: &mut lifecycle::Slots,
    app_retirement: &mut EagerRetirement,
    mut replacement: Option<&mut replacement::Replacement>,
) -> bool {
    if vmcb.exit_code() != 0x7b {
        return false;
    }
    let Some(io) = io::IoExit::decode(vmcb.exit_info1()) else {
        return false;
    };
    let driver = role == GuestRole::Driver;
    let word = vmcb.rax() as u32;
    if let Some(next) = replacement.as_mut()
        && let Some(first) = device.get_mut(false)
        && first.wants_replacement(driver, io.port, io.width, io.input, word)
        && next.select()
    {
        *first = lifecycle::Lifecycle::replacement();
    }
    let Some((value, stopped_peer)) = device.access(driver, io.port, io.width, io.input, word)
    else {
        return false;
    };
    if let Some(peer) = stopped_peer {
        if device.get(true).is_some() {
            tables::detach_guest(if peer {
                GuestRole::ApplicationPeer
            } else {
                GuestRole::Application
            });
        } else {
            retire_managed_app(
                app_retirement,
                replacement.is_some_and(|next| next.selected()),
            );
        }
        let _ = writeln!(Serial, "\nSILL_MANAGED_OPERATOR_STOP id={}", word >> 8);
    }
    vmcb.finish_io(io, value);
    true
}

fn retire_managed_app(app_retirement: &mut EagerRetirement, second_app: bool) {
    if second_app {
        tables::detach_replacement();
        return;
    }
    tables::detach_application();
    app_retirement.detached();
    let _ = writeln!(Serial, "\nSILL_MANAGED_APPLICATION_DETACHED");
}

fn runnable(
    role: GuestRole,
    stopped: &[bool; MAX_GUESTS],
    lifecycle: Option<&lifecycle::Slots>,
) -> bool {
    !stopped[role.slot()]
        && (!role.is_application()
            || lifecycle.is_none_or(|device| {
                device
                    .get(role == GuestRole::ApplicationPeer)
                    .is_some_and(lifecycle::Lifecycle::runnable)
            }))
}

fn application_lifecycle(
    lifecycle: &mut Option<lifecycle::Slots>,
    role: GuestRole,
) -> Option<&mut lifecycle::Lifecycle> {
    if !role.is_application() {
        return None;
    }
    lifecycle
        .as_mut()?
        .get_mut(role == GuestRole::ApplicationPeer)
}

fn initialize_svm() -> bool {
    let extended = __cpuid_count(0x80000000, 0).eax;
    assert!(extended >= 0x8000000a, "CPU does not provide SVM");
    let features = __cpuid_count(0x80000001, 0);
    assert!(features.ecx & (1 << 2) != 0, "CPU does not provide SVM");
    assert!(
        __cpuid_count(0x8000000a, 0).edx & 1 != 0,
        "CPU does not provide nested paging"
    );

    let host_nx = features.edx & (1 << 20) != 0;
    let enable = SVME | if host_nx { NXE } else { 0 };
    // SAFETY: The monitor owns these MSRs and runs on one CPU.
    unsafe {
        msr::set_bits(EFER, enable);
        msr::write_msr(VM_HSAVE_PA, addr_of!(HOST_SAVE) as u64);
    }
    host_nx
}

unsafe fn guest_ram(role: GuestRole, storage_mailbox: Option<MailboxLayout>) -> &'static mut [u8] {
    let base = GuestRam::for_role(role).base;
    // SAFETY: The caller owns this RAM range while the guest is stopped.
    unsafe {
        slice::from_raw_parts_mut(
            base as *mut u8,
            role.ram_size_with_mailboxes(storage_mailbox),
        )
    }
}
