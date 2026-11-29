#![allow(dead_code)]

#[path = "../src/svm/locked_iopm.rs"]
mod locked_iopm;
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
    #[kani::unwind(8)]
    fn locked_app_io_intercepts_every_port_and_width() {
        use super::locked_iopm::intercepts;

        let port: u16 = kani::any();
        let width: u8 = kani::any();
        let byte: usize = kani::any();
        let driver_byte: u8 = kani::any();
        kani::assume(byte < 3 * PAGE_SIZE);
        // SAFETY: The harness owns both statics, and the symbolic byte is in bounds.
        unsafe {
            let driver = addr_of_mut!(IOPM[GuestRole::Driver.slot()].0);
            (*driver)[byte] = driver_byte;
            lock_application_io();
            let app = &(*addr_of!(IOPM))[GuestRole::Application.slot()].0;

            assert_eq!(app[byte], u8::MAX);
            assert!(intercepts(app, port, width));
            assert_eq!((*driver)[byte], driver_byte);
        }
    }

    #[kani::proof]
    #[kani::unwind(32)]
    fn dual_app_io_passes_through_only_complete_legacy_spans() {
        use super::locked_iopm::intercepts;

        let port: u16 = kani::any();
        let width: u8 = kani::any();
        kani::assume(matches!(width, 1 | 2 | 4));
        initialize_permissions(true, None, false);

        let start = u32::from(port);
        let end = start + u32::from(width);
        let legacy = (start >= 0x40 && end <= 0x44)
            || (start >= 0x70 && end <= 0x72)
            || (width == 1 && matches!(port, 0x61 | 0x80));

        // SAFETY: This harness owns the initialized bitmap exclusively.
        let app = unsafe { &(*addr_of!(IOPM))[GuestRole::Application.slot()].0 };
        assert_eq!(!intercepts(app, port, width), legacy);
    }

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

    #[kani::proof]
    #[kani::unwind(34)]
    fn watchdog_ports_intercept_complete_and_crossing_io() {
        use super::locked_iopm::intercepts;

        // Exercise an entire NE2K-sized grant across the protected ports, even
        // though the real assignment rejects BAR addresses in this region.
        let ports = (0x430, 0x44f);
        initialize_permissions(kani::any(), Some(ports), kani::any());
        let enabled: bool = kani::any();
        set_driver_ports(ports, enabled);

        let port: u16 = kani::any();
        let width: u8 = kani::any();
        kani::assume(matches!(width, 1 | 2 | 4));
        kani::assume(port <= 0x444 && u32::from(port) + u32::from(width) > 0x441);
        // SAFETY: The harness exclusively owns both initialized guest bitmaps.
        let iopm = unsafe { &*addr_of!(IOPM) };
        assert!(intercepts(&iopm[GuestRole::Driver.slot()].0, port, width));
        assert!(intercepts(&iopm[GuestRole::Application.slot()].0, port, width));
        for adjacent in [0x440, 0x445] {
            assert_eq!(
                intercepts(&iopm[GuestRole::Driver.slot()].0, adjacent, 1),
                !enabled
            );
        }
    }

    #[kani::proof]
    #[kani::unwind(32)]
    fn msr_permissions_match_the_native_guest_allowlist() {
        let slot: u16 = kani::any();
        kani::assume(slot < 4 * (2 * PAGE_SIZE) as u16);
        initialize_permissions(true, None, false);

        let index = u32::from(slot & 0x1fff);
        let register = match slot >> 13 {
            0 => index,
            1 => 0xc000_0000 + index,
            2 => 0xc001_0000 + index,
            _ => u32::MAX,
        };
        let native = matches!(
            register,
            0x174..=0x176 | 0x277 | 0xc000_0080..=0xc000_0084 | 0xc000_0100..=0xc000_0102
        );
        let byte = usize::from(slot / 4);
        let shift = (slot % 4) * 2;
        // SAFETY: The initializer has exclusive ownership and has returned.
        let permission = unsafe { (&*addr_of!(MSRPM)).0[byte] };
        assert_eq!((permission >> shift) & 3, if native { 0 } else { 3 });
    }
}
