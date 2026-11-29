#![no_std]
#![no_main]

#[path = "amdvi/acpi.rs"]
mod acpi;
#[path = "amdvi/pci.rs"]
mod amdvi_pci;
mod boot_options;
mod boot_ram;
mod boot_verification;
#[path = "amdvi/inspection.rs"]
mod inspection;
#[path = "amdvi/ivrs.rs"]
mod ivrs;
mod linux;
mod memory;
mod multiboot2;
mod multiboot_mmap;
mod serial;
mod svm;
mod virtio;

use boot_options::block_geometry::{DiskGeometry, block_geometry};
use core::{
    arch::{asm, global_asm},
    fmt::Write,
    panic::PanicInfo,
    ptr::write_bytes,
};
use memory::{GUEST_SIZE, GuestRam, GuestRole, MAX_GUESTS, storage_layout::MailboxLayout};
use serial::Serial;

global_asm!(include_str!("boot.S"));

const KERNEL: &[u8] = include_bytes!(env!("SILL_GUEST_KERNEL"));
const INITRD: &[u8] = include_bytes!(env!("SILL_GUEST_INITRD"));

struct BootProfile<'a> {
    roles: &'static [GuestRole],
    firmware: Option<(GuestRole, svm::FirmwareRom)>,
    networking: bool,
    storage_mailbox: Option<MailboxLayout>,
    storage_read_only: bool,
    peer_storage_read_only: bool,
    storage_geometry: [DiskGeometry; 2],
    storage_manual: bool,
    disk_smoke: Option<boot_options::DiskSmoke<'a>>,
    preemption: Option<svm::Preemption>,
    scheduling_stats: bool,
    reserve_driver: bool,
    watchdog_ib700: bool,
    demand: bool,
    shared_demand: bool,
    max_app_pages: usize,
    storage_ready: bool,
    storage_select: bool,
    persistent_store: bool,
    storage_restore: bool,
    smp: bool,
    linux_smp: bool,
    guest_serial: bool,
    managed: bool,
    locked_application_io: bool,
    managed_reuse: bool,
}

#[unsafe(no_mangle)]
extern "C" fn monitor_main(boot_magic: u32, boot_info: u32) -> ! {
    Serial::initialize();
    let mut command = [0; 1024];
    let profile = boot_selection(boot_magic, boot_info, &mut command);
    let _ = writeln!(Serial, "SILL_MONITOR_READY");
    let tsc_khz =
        (profile.roles.len() > 1 || profile.firmware.is_some()).then(svm::clock::calibrate_tsc_khz);
    if profile.managed {
        let _ = writeln!(Serial, "SILL_PAYLOAD_PREPARE");
    }
    if profile.demand {
        // SAFETY: Boot selection verified the exclusive App window before any guest runs.
        unsafe { svm::demand::prepare(profile.max_app_pages) };
    }
    let shared = profile.shared_demand.then(|| {
        // SAFETY: Boot verified the arena and excluded DMA, devices, and other sparse ownership.
        unsafe { svm::demand::shared::Shared::prepare(profile.max_app_pages) }
    });
    let entries = load_linux(&profile, tsc_khz, shared.as_ref());
    let boot = if let Some((role, rom)) = profile.firmware {
        let ram = GuestRam::for_role(role);
        // SAFETY: Boot selection verified this exclusive eager RAM window before VMRUN.
        unsafe { write_bytes(ram.base as *mut u8, 0, GUEST_SIZE) };
        svm::GuestBoot::firmware(entries, role, rom)
    } else {
        if profile.managed
            && entries[..profile.roles.len()]
                .iter()
                .all(|&entry| entry != 0)
        {
            let _ = writeln!(Serial, "SILL_PAYLOAD_READY");
        }
        if profile.smp {
            svm::smp_run::run(
                [entries[0], entries[1]],
                tsc_khz.expect("sill.smp requires dual guests"),
                profile.linux_smp,
            );
        }
        svm::GuestBoot::linux(entries)
    };
    svm::run(
        profile.roles,
        boot,
        tsc_khz,
        profile.networking,
        profile.storage_mailbox,
        [profile.storage_read_only, profile.peer_storage_read_only],
        profile.storage_geometry,
        profile.disk_smoke.is_some() || profile.persistent_store,
        profile.preemption,
        profile.scheduling_stats,
        profile.reserve_driver,
        profile.watchdog_ib700,
        profile.demand,
        profile.storage_ready,
        profile.storage_select,
        profile.guest_serial,
        profile.managed,
        profile.locked_application_io,
        profile.managed_reuse,
        shared,
    )
}

fn load_linux(
    profile: &BootProfile<'_>,
    tsc_khz: Option<u64>,
    shared: Option<&svm::demand::shared::Shared>,
) -> [u64; MAX_GUESTS] {
    let mut entries = [0; MAX_GUESTS];
    for (&role, entry) in profile.roles.iter().zip(&mut entries) {
        if profile.firmware.is_some_and(|(owner, _)| owner == role) {
            continue;
        }
        let loaded = linux::load(
            KERNEL,
            INITRD,
            role,
            tsc_khz,
            profile.networking.then_some(profile.roles.len()),
            profile.storage_mailbox,
            if role == memory::GuestRole::ApplicationPeer {
                profile.peer_storage_read_only
            } else {
                profile.storage_read_only
            },
            profile.storage_ready,
            profile.storage_select,
            profile.storage_manual,
            (role == GuestRole::Driver && profile.storage_geometry[0] != DiskGeometry::DEFAULT)
                .then(|| profile.storage_geometry[0].bytes()),
            profile.persistent_store,
            profile.storage_restore,
            profile.guest_serial,
            profile.disk_smoke.as_ref(),
            profile.linux_smp && role == GuestRole::Application,
            shared.and_then(|sparse| sparse.writer(role)).or_else(|| {
                (profile.demand && role == GuestRole::Application)
                    .then_some(svm::demand::write as linux::BootWrite)
            }),
        );
        match loaded {
            Ok(address) => *entry = address,
            Err(message) if profile.managed && role.is_application() => {
                let _ = writeln!(Serial, "SILL_APPLICATION_PREPARE_FAILED {message}");
            }
            Err(message) => panic!("{message}"),
        }
    }
    entries
}

fn boot_selection(boot_magic: u32, boot_info: u32, command: &mut [u8]) -> BootProfile<'_> {
    let v2 = (boot_magic == multiboot2::MAGIC).then(|| {
        // SAFETY: The boot entry supplies the pointer from the trusted bootloader.
        unsafe { boot_verification::v2::read(boot_info) }
    });
    let (length, physical_end) = if let Some(v2) = &v2 {
        let arguments = v2.command();
        assert!(
            svm::platform::is_qemu_tcg()
                || arguments
                    .split(u8::is_ascii_whitespace)
                    .all(|argument| argument.is_empty() || argument == b"sill.dual"),
            "Multiboot2 options require QEMU TCG"
        );
        assert!(
            arguments.len() < command.len(),
            "Multiboot2 command line is too long"
        );
        command[..arguments.len()].copy_from_slice(arguments);
        (arguments.len(), 0)
    } else {
        multiboot1_command(boot_magic, boot_info, command)
    };
    let arguments = &command[..length];
    let roles = boot_options::roles(arguments);
    let standalone_firmware = boot_options::has_argument(arguments, b"sill.firmware");
    let app_firmware = boot_options::has_argument(arguments, b"sill.app.firmware");
    assert!(
        !standalone_firmware || !app_firmware,
        "sill.firmware and sill.app.firmware are separate profiles"
    );
    let firmware = (standalone_firmware || app_firmware).then(|| {
        let role = if app_firmware {
            assert!(
                roles == [GuestRole::Driver, GuestRole::Application],
                "sill.app.firmware requires one Application alongside the Driver"
            );
            GuestRole::Application
        } else {
            assert!(
                roles == [GuestRole::Single],
                "firmware requires one CPU-only guest"
            );
            GuestRole::Single
        };
        let rom =
            svm::FirmwareRom::embedded().expect("firmware ROM unavailable in this monitor image");
        (role, rom)
    });
    let shared_demand = boot_options::has_argument(arguments, b"sill.demand.shared");
    assert!(
        !shared_demand || roles.len() == memory::MAX_GUESTS,
        "sill.demand.shared requires sill.apps=2"
    );
    let backing_roles = if shared_demand { &roles[..2] } else { roles };
    assert!(
        v2.is_some() || physical_end >= boot_options::guest_ram_end(backing_roles) as u64,
        "insufficient guest RAM"
    );
    let networking = boot_options::has_argument(arguments, b"sill.net");
    assert!(
        !networking || roles.len() >= 2,
        "sill.net requires sill.dual"
    );
    let storage_mailbox = boot_options::has_argument(arguments, b"sill.block");
    let storage_pair = boot_options::has_argument(arguments, b"sill.block.pair");
    assert!(
        !storage_mailbox || roles.len() == if storage_pair { memory::MAX_GUESTS } else { 2 },
        "sill.block requires sill.dual"
    );
    let disk_smoke = boot_options::disk_smoke(arguments);
    assert!(
        disk_smoke.is_none() || (storage_mailbox && !networking),
        "sill.block.disk requires sill.block without sill.net"
    );
    let storage_read_only =
        boot_options::block_read_only(arguments, storage_mailbox && disk_smoke.is_none());
    let peer_storage_read_only = boot_options::has_argument(arguments, b"sill.block.peer-ro");
    assert!(
        !peer_storage_read_only || storage_pair,
        "sill.block.peer-ro requires sill.block.pair"
    );
    let preemption = boot_options::has_argument(arguments, b"sill.preempt");
    let kvm_preemption = boot_options::has_argument(arguments, b"sill.preempt.kvm");
    assert!(
        !kvm_preemption
            || (v2.is_none()
                && boot_options::kvm_preemption_profile(arguments)
                && svm::platform::is_amd_kvm()),
        "sill.preempt.kvm requires the AMD KVM eager dual CPU-only profile"
    );
    let scheduling_stats = boot_options::has_argument(arguments, b"sill.sched.stats");
    assert!(
        !scheduling_stats || preemption,
        "sill.sched.stats requires sill.preempt"
    );
    assert!(
        !preemption || roles.len() >= 2,
        "sill.preempt requires sill.dual"
    );
    assert!(
        !preemption || disk_smoke.is_none(),
        "sill.preempt and sill.block.disk require separate outer IRQ routing"
    );
    let demand = boot_options::demand_application(
        arguments,
        roles.len() == 2,
        networking || storage_mailbox,
    );
    let max_app_pages = boot_options::demand_budget::app_backing_limit(
        arguments,
        demand || shared_demand,
        memory::GUEST_SIZE / svm::PAGE_SIZE,
        if shared_demand { 2 } else { 1 },
    );
    let storage_ready = boot_options::block_ready(
        arguments,
        storage_mailbox && disk_smoke.is_none() && preemption,
    );
    let storage_select = boot_options::block_select(arguments, storage_ready && networking);
    let persistent_store = boot_options::has_argument(arguments, b"sill.block.store");
    let linux_smp = boot_options::has_argument(arguments, b"sill.smp.linux");
    assert!(
        !linux_smp || cfg!(feature = "linux-smp-fixture"),
        "Linux SMP needs the ACPI fixture"
    );
    let smp = linux_smp || boot_options::has_argument(arguments, b"sill.smp");
    assert!(
        !smp || (roles.len() == 2 && !networking && !storage_mailbox && !preemption && !demand),
        "sill.smp requires eager CPU-only dual guests"
    );
    let guest_serial = boot_options::has_argument(arguments, b"sill.serial");
    let custom_geometry = block_geometry(arguments, storage_ready && guest_serial, storage_pair);
    assert!(
        !guest_serial
            || firmware.is_some()
            || (preemption
                && !demand
                && (!storage_mailbox
                    || storage_select
                    || storage_pair
                    || custom_geometry.is_some())),
        "sill.serial requires a firmware guest or preemptive eager guests with a supported storage profile"
    );
    let managed = boot_options::has_argument(arguments, b"sill.manage");
    let storage_restore = boot_options::has_argument(arguments, b"sill.block.restore");
    assert!(
        !persistent_store || storage_select || (storage_pair && networking && managed),
        "sill.block.store requires selected storage or a managed network storage pair"
    );
    assert!(
        !storage_restore || (persistent_store && storage_pair && networking && managed),
        "sill.block.restore requires a managed persistent storage pair"
    );
    let watchdog_ib700 = boot_options::watchdog_ib700(
        arguments,
        preemption
            && roles.len() == 2
            && !smp
            && !networking
            && !storage_mailbox
            && !demand
            && !managed,
    );
    assert!(!managed || guest_serial, "sill.manage requires sill.serial");
    assert!(
        !managed || firmware.is_none(),
        "sill.manage requires sill.dual"
    );
    assert!(
        !managed || !storage_select,
        "sill.manage and sill.block.select use separate Application startup gates"
    );
    let locked_application_io = boot_options::locked_application_io(
        arguments,
        roles.len() >= 2 && (!storage_mailbox || storage_pair) && !demand && !smp,
    );
    assert!(
        roles.len() != memory::MAX_GUESTS || (guest_serial && locked_application_io),
        "sill.apps=2 requires independent serial consoles and locked Application I/O"
    );
    assert!(
        !shared_demand
            || (locked_application_io
                && preemption
                && guest_serial
                && !demand
                && !networking
                && !storage_mailbox
                && !smp
                && !managed),
        "sill.demand.shared requires locked CPU-only concurrent guests with serial consoles"
    );
    let managed_reuse = boot_options::has_argument(arguments, b"sill.manage.reuse");
    let reserve_driver = boot_options::has_argument(arguments, b"sill.sched.reserve-driver");
    assert!(
        !reserve_driver
            || (preemption
                && locked_application_io
                && !networking
                && !storage_mailbox
                && !demand
                && !shared_demand
                && !managed_reuse),
        "sill.sched.reserve-driver requires locked preemptive eager CPU-only guests without reuse"
    );
    assert!(
        !storage_pair
            || (storage_mailbox
                && storage_ready
                && guest_serial
                && locked_application_io
                && !storage_select
                && disk_smoke.is_none()),
        "sill.block.pair requires independent preemptive block and serial guests"
    );
    assert!(
        !managed_reuse || managed,
        "sill.manage.reuse requires sill.manage"
    );
    assert!(
        !managed_reuse || (roles.len() == 2 && !networking && !storage_mailbox),
        "sill.manage.reuse requires one CPU-only Application slot"
    );
    let ivrs = boot_options::has_argument(arguments, b"sill.boot.ivrs");
    assert!(
        !app_firmware
            || (cfg!(feature = "firmware-disk")
                && storage_select
                && storage_read_only
                && guest_serial
                && preemption
                && !storage_pair
                && !smp
                && !demand
                && !shared_demand
                && !managed),
        "sill.app.firmware requires a selected read-only disk and preemptive serial guests"
    );
    let ivrs_pci = boot_options::has_argument(arguments, b"sill.boot.ivrs-pci");
    let ivrs_mmio = boot_options::has_argument(arguments, b"sill.boot.ivrs-mmio");
    assert!(
        !ivrs_mmio || ivrs_pci,
        "sill.boot.ivrs-mmio requires sill.boot.ivrs-pci"
    );
    assert!(
        !ivrs_pci || ivrs,
        "sill.boot.ivrs-pci requires sill.boot.ivrs"
    );
    assert!(!ivrs || v2.is_some(), "sill.boot.ivrs requires Multiboot2");
    if let Some(v2) = &v2 {
        use boot_verification::v2::Discovery;
        let discovery = ivrs.then_some(match (ivrs_pci, ivrs_mmio) {
            (_, true) => Discovery::Mmio,
            (true, false) => Discovery::Pci,
            _ => Discovery::Firmware,
        });
        // SAFETY: The trusted bootloader describes initialized PC firmware RAM.
        unsafe { boot_verification::v2::verify(v2, boot_info, backing_roles, discovery) };
    } else if kvm_preemption
        || firmware.is_some()
        || smp
        || locked_application_io
        || demand
        || guest_serial
        || boot_options::has_argument(arguments, b"sill.boot.verify-ram")
    {
        assert!(
            kvm_preemption || svm::platform::is_qemu_tcg(),
            "{}",
            if firmware.is_some() {
                "sill.firmware requires QEMU TCG"
            } else if locked_application_io {
                "sill.app.lock-io requires QEMU TCG"
            } else {
                "boot RAM verification requires QEMU TCG"
            }
        );
        // SAFETY: The direct QEMU Multiboot loader supplies the bounded boot objects.
        unsafe {
            boot_verification::verify(
                boot_info,
                length,
                physical_end.min(1 << 30) as usize,
                backing_roles,
            )
        };
        let _ = writeln!(Serial, "SILL_BOOT_RAM_VERIFIED");
    }
    BootProfile {
        roles,
        firmware,
        networking,
        storage_mailbox: storage_mailbox.then_some(if storage_pair {
            MailboxLayout::Pair
        } else {
            MailboxLayout::Single
        }),
        storage_read_only,
        peer_storage_read_only: storage_read_only || peer_storage_read_only,
        storage_geometry: custom_geometry.unwrap_or([DiskGeometry::DEFAULT; 2]),
        storage_manual: custom_geometry.is_some() && !storage_pair && !storage_select,
        disk_smoke,
        preemption: preemption.then_some(if kvm_preemption {
            svm::Preemption::NestedKvm
        } else {
            svm::Preemption::Tcg
        }),
        scheduling_stats,
        reserve_driver,
        watchdog_ib700,
        demand,
        shared_demand,
        max_app_pages,
        storage_ready,
        storage_select,
        persistent_store,
        storage_restore,
        smp,
        linux_smp,
        guest_serial,
        managed,
        locked_application_io,
        managed_reuse,
    }
}

fn multiboot1_command(boot_magic: u32, boot_info: u32, command: &mut [u8]) -> (usize, u64) {
    assert_eq!(
        boot_magic, 0x2badb002,
        "expected Multiboot v1 boot information"
    );
    assert!(boot_info != 0 && boot_info.is_multiple_of(4) && boot_info <= (1 << 30) - 20);
    // SAFETY: The bootloader provides the first five aligned fields at this address.
    let info = unsafe { &*(boot_info as *const [u32; 5]) };
    assert!(info[0] & 1 != 0, "Multiboot memory size is required");
    let physical_end = 0x100000 + u64::from(info[2]) * 1024;
    let length = if info[0] & (1 << 2) == 0 {
        0
    } else {
        // SAFETY: The flagged pointer comes from the Multiboot loader.
        unsafe {
            read_boot_string(
                info[4] as usize,
                physical_end.min(1 << 30) as usize,
                command,
                "command line",
            )
        }
    };
    (length, physical_end)
}

unsafe fn read_boot_string(address: usize, end: usize, bytes: &mut [u8], object: &str) -> usize {
    assert!(address != 0 && address < end, "invalid Multiboot {object}");
    for (index, byte) in bytes.iter_mut().take(end - address).enumerate() {
        // SAFETY: The string is bootloader-provided and bounded by the initial mapping.
        *byte = unsafe { ((address + index) as *const u8).read() };
        if *byte == 0 {
            return index;
        }
    }
    panic!("unterminated Multiboot {object}");
}

#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    let _ = writeln!(Serial, "SILL_MONITOR_ERROR {info}");
    loop {
        // SAFETY: This is the terminal monitor error path.
        unsafe { asm!("cli", "hlt", options(nomem, nostack)) }
    }
}
