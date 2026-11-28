#![allow(dead_code)]

#[path = "../src/memory.rs"]
mod memory;
#[path = "../src/svm/pata.rs"]
mod pata;
#[path = "../src/svm/platform.rs"]
mod platform;

const PAGE_SIZE: usize = 4096;
#[repr(C, align(4096))]
struct Aligned<T>(T);

mod tables {
    include!("../src/svm/tables.rs");

    #[kani::proof]
    #[kani::unwind(32)]
    fn disk_profile_iopm_grants_only_driver_ata_ports() {
        let port: u16 = kani::any();
        let disk: bool = kani::any();
        // The disk profile requires dual mode and excludes the upstream NIC.
        initialize_permissions(true, None, disk);

        let baseline = matches!(port, 0x40..=0x43 | 0x61 | 0x70..=0x71 | 0x80);
        let ata = matches!(port, 0x1f0..=0x1f7 | 0x3f6);
        let port = usize::from(port);
        let mask = 1 << (port % 8);
        // SAFETY: The harness has exclusive ownership and the initializer returned.
        let (driver, application) = unsafe {
            let iopm = &*addr_of!(IOPM);
            (
                iopm[GuestRole::Driver.slot()].0[port / 8],
                iopm[GuestRole::Application.slot()].0[port / 8],
            )
        };

        assert_eq!(driver & mask == 0, baseline || (disk && ata));
        assert_eq!(application & mask == 0, baseline);
    }
}
