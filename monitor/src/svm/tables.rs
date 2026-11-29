use core::{
    ops::RangeInclusive,
    ptr::{addr_of, addr_of_mut, write_volatile},
};

use crate::memory::{self, GUEST_SIZE, GuestRam, GuestRole, HUGE_PAGE_SIZE, MAX_GUESTS};

use super::{Aligned, PAGE_SIZE};

#[path = "tables/firmware.rs"]
mod firmware;
#[path = "tables/firmware_rom.rs"]
mod firmware_rom;
use firmware::FirmwareTables;
pub(crate) use firmware_rom::FirmwareRom;
#[cfg(any(test, feature = "firmware-vars"))]
pub(super) use firmware_rom::VariableWindow;

const DEVICE_PORTS: &[(u16, u16)] = &[
    (0x20, 0x21),
    (0x40, 0x43),
    (0x61, 0x61),
    (0x70, 0x71),
    (0x80, 0x80),
    (0xa0, 0xa1),
    (0x3f8, 0x3ff),
];
const IB700_PORTS: RangeInclusive<u16> = 0x441..=0x444;
const GUEST_MSRS: &[u32] = &[
    0x174, 0x175, 0x176, 0x277, 0xc0000080, 0xc0000081, 0xc0000082, 0xc0000083, 0xc0000084,
    0xc0000100, 0xc0000101, 0xc0000102,
];

static mut IOPM: [Aligned<[u8; 3 * PAGE_SIZE]>; 2] =
    [Aligned([0; 3 * PAGE_SIZE]), Aligned([0; 3 * PAGE_SIZE])];
static mut MSRPM: Aligned<[u8; 2 * PAGE_SIZE]> = Aligned([0; 2 * PAGE_SIZE]);
#[repr(C)]
struct NestedTables {
    root: [u64; 512],
    pdpt: [u64; 512],
    pd: [u64; 512],
}

impl NestedTables {
    const fn zero() -> Self {
        Self {
            root: [0; 512],
            pdpt: [0; 512],
            pd: [0; 512],
        }
    }

    fn detach(&mut self) {
        // SAFETY: The stopped vCPU has one populated root entry.
        unsafe { write_volatile(self.root.as_mut_ptr(), 0) };
    }
}

static mut NPT: [Aligned<NestedTables>; MAX_GUESTS] =
    [const { Aligned(NestedTables::zero()) }; MAX_GUESTS];
static mut REPLACEMENT_NPT: Aligned<NestedTables> = Aligned(NestedTables::zero());
static mut FIRMWARE_NPT: Aligned<FirmwareTables> = Aligned(FirmwareTables::zero());

pub struct TableAddresses {
    pub io: u64,
    pub msrs: u64,
    pub nested: u64,
}

pub fn initialize_permissions(
    virtual_legacy: bool,
    driver_ports: Option<(u16, u16)>,
    driver_pata: bool,
) {
    // SAFETY: These statics belong to the monitor's single CPU before the guest starts.
    unsafe {
        for slot in 0..2 {
            let io = &mut *addr_of_mut!(IOPM[slot].0);
            io.fill(0xff);
            for &(first, last) in DEVICE_PORTS {
                if virtual_legacy && matches!(first, 0x20 | 0xa0 | 0x3f8) {
                    continue;
                }
                set_ports(io, (first, last), true);
            }
            if slot == GuestRole::Driver.slot() {
                if let Some(ports) = driver_ports {
                    set_ports(io, ports, true);
                }
                if driver_pata {
                    for ports in super::pata::PORTS {
                        set_ports(io, ports, true);
                    }
                }
            }
        }

        let msrs = &mut *addr_of_mut!(MSRPM.0);
        msrs.fill(0xff);
        for &msr in GUEST_MSRS {
            let bit = match msr {
                0..=0x1fff => msr * 2,
                0xc0000000..=0xc0001fff => 0x4000 + (msr - 0xc0000000) * 2,
                _ => panic!("unsupported guest MSR {msr:#x}"),
            } as usize;
            msrs[bit / 8] &= !(3 << (bit % 8));
        }
    }
}

pub fn set_driver_ports(ports: (u16, u16), enabled: bool) {
    // SAFETY: The driver vCPU is stopped while its trapped PCI command is handled.
    let io = unsafe { &mut *addr_of_mut!(IOPM[GuestRole::Driver.slot()].0) };
    set_ports(io, ports, enabled);
}

pub fn lock_application_io() {
    // SAFETY: The monitor initializes the App bitmap before guest entry.
    let io = unsafe { &mut *addr_of_mut!(IOPM[GuestRole::Application.slot()].0) };
    super::locked_iopm::lock_application_iopm(io);
}

fn set_ports(io: &mut [u8], (first, last): (u16, u16), enabled: bool) {
    for port in first..=last {
        let bit = usize::from(port);
        let mask = 1 << (bit % 8);
        if enabled && !IB700_PORTS.contains(&port) {
            io[bit / 8] &= !mask;
        } else {
            io[bit / 8] |= mask;
        }
    }
}

pub fn initialize_guest(role: GuestRole, leaf_tables: Option<usize>) -> TableAddresses {
    // SAFETY: Each role uses a fixed monitor-owned slot with distinct NPT pages.
    let tables = unsafe { &mut *addr_of_mut!(NPT[role.slot()].0) };
    initialize_tables(tables, role, leaf_tables)
}

pub(super) fn initialize_firmware(
    owner: super::firmware_role::FirmwareRole,
    rom: FirmwareRom,
) -> TableAddresses {
    let role = owner.owner();
    // SAFETY: The sole firmware vCPU owns these unpublished tables and port bitmap.
    let (tables, firmware, io) = unsafe {
        (
            &mut *addr_of_mut!(NPT[role.slot()].0),
            &mut *addr_of_mut!(FIRMWARE_NPT.0),
            &mut *addr_of_mut!(IOPM[role.slot()].0),
        )
    };
    super::locked_iopm::lock_application_iopm(io);
    let addresses = initialize_tables(tables, role, None);
    firmware.install(tables, GuestRam::for_role(role), rom);
    addresses
}

#[cfg(feature = "firmware-vars")]
pub(super) fn set_firmware_variable_pages(window: VariableWindow, visible: bool) {
    // SAFETY: The sole firmware vCPU is stopped and the scheduler owns these tables.
    let tables = unsafe { &mut *addr_of_mut!(FIRMWARE_NPT.0) };
    tables.set_variable_pages(window, visible);
}

fn initialize_tables(
    tables: &mut NestedTables,
    role: GuestRole,
    leaf_tables: Option<usize>,
) -> TableAddresses {
    // SAFETY: The scheduler has never entered this unpopulated nested root.
    unsafe {
        write_volatile(tables.root.as_mut_ptr(), tables.pdpt.as_ptr() as u64 | 7);
        write_volatile(tables.pdpt.as_mut_ptr(), tables.pd.as_ptr() as u64 | 7);
    }
    if let Some(base) = leaf_tables {
        assert!(matches!(
            role,
            GuestRole::Application | GuestRole::ApplicationPeer
        ));
        assert!(base.is_multiple_of(PAGE_SIZE));
        tables.pd.fill(0);
        for (index, entry) in tables.pd[..GUEST_SIZE / HUGE_PAGE_SIZE]
            .iter_mut()
            .enumerate()
        {
            *entry = (base + index * PAGE_SIZE) as u64 | 7;
        }
    } else {
        tables.pd = memory::guest_page_directory(GuestRam::for_role(role));
    }
    let io_role = if role == GuestRole::ApplicationPeer {
        GuestRole::Application
    } else {
        role
    };
    TableAddresses {
        io: unsafe { addr_of!(IOPM[io_role.slot()]) as u64 },
        msrs: addr_of!(MSRPM) as u64,
        nested: tables.root.as_ptr() as u64,
    }
}

pub(super) fn initialize_replacement() -> TableAddresses {
    // SAFETY: The replacement owns a fresh root unavailable to either old context.
    let tables = unsafe { &mut *addr_of_mut!(REPLACEMENT_NPT.0) };
    initialize_tables(tables, GuestRole::Application, None)
}

pub(super) fn detach_replacement() {
    // SAFETY: The caller has stopped the only vCPU using the replacement root.
    unsafe { (*addr_of_mut!(REPLACEMENT_NPT.0)).detach() };
}

pub(super) fn detach_application() {
    detach_guest(GuestRole::Application);
}

pub(super) fn detach_guest(role: GuestRole) {
    // SAFETY: The caller has stopped the vCPUs using this monitor-only NPT slot.
    unsafe { (*addr_of_mut!(NPT[role.slot()].0)).detach() };
}

#[cfg(test)]
#[test]
fn detach_disables_reachability_and_preserves_retired_table_contents() {
    let mut tables = NestedTables::zero();
    tables.root[0] = 0x10007;
    tables.pdpt[0] = 0x20007;
    tables.pd[0] = 0x30007;
    tables.detach();
    assert_eq!(tables.root, [0; 512]);
    assert_eq!(tables.pdpt[0], 0x20007);
    assert_eq!(tables.pd[0], 0x30007);
}

#[cfg(test)]
#[test]
fn locks_only_application_io_for_both_generations() {
    initialize_permissions(true, None, false);
    // SAFETY: This contract is the sole test using the permission-table statics.
    let driver_before = unsafe { (*addr_of!(IOPM))[GuestRole::Driver.slot()].0 };
    lock_application_io();
    let original = initialize_guest(GuestRole::Application, None);
    let replacement = initialize_replacement();
    let peer = initialize_guest(GuestRole::ApplicationPeer, None);
    assert_eq!(original.io, replacement.io);
    assert_eq!(original.io, peer.io);
    assert_eq!(original.io, addr_of!(IOPM) as u64 + (3 * PAGE_SIZE) as u64);
    assert_ne!(original.nested, replacement.nested);
    assert_ne!(original.nested, peer.nested);
    assert_ne!(replacement.nested, peer.nested);
    // SAFETY: The lock has completed and no test mutates these statics concurrently.
    let iopm = unsafe { &*addr_of!(IOPM) };
    assert_eq!(iopm[GuestRole::Driver.slot()].0, driver_before);
    assert_eq!(
        iopm[GuestRole::Application.slot()].0,
        [u8::MAX; 3 * PAGE_SIZE]
    );
}
