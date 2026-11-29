#[path = "../src/boot_options.rs"]
mod boot_options;
#[path = "../src/linux_image.rs"]
mod linux_image;
#[path = "../src/memory.rs"]
mod memory;
#[path = "../src/svm/uart.rs"]
mod uart;

use linux_image::LinuxImage;
use memory::{
    DUAL_GUEST_END, GUEST_BASE, GUEST_END, GUEST_SIZE, GuestRam, GuestRole, HUGE_PAGE_SIZE,
    MAX_GUESTS, guest_page_directory,
};

const INITRD_SIZE: usize = 0x15000;
const KERNEL_ADDRESS: usize = 0x1000000;
const SETUP_SIZE: usize = 512 * 40;

fn kernel_fixture() -> Vec<u8> {
    let mut kernel = vec![0; SETUP_SIZE + 4096];
    kernel[0x1f1] = 39;
    kernel[0x1f4..0x1f8].copy_from_slice(&256u32.to_le_bytes());
    kernel[0x1fe..0x200].copy_from_slice(&[0x55, 0xaa]);
    kernel[0x201] = 0x6a;
    kernel[0x202..0x206].copy_from_slice(b"HdrS");
    kernel[0x206..0x208].copy_from_slice(&0x020fu16.to_le_bytes());
    kernel[0x211] = 1;
    kernel[0x22c..0x230].copy_from_slice(&0x7fff_ffffu32.to_le_bytes());
    kernel[0x230..0x234].copy_from_slice(&0x20_0000u32.to_le_bytes());
    kernel[0x234] = 1;
    kernel[0x236..0x238].copy_from_slice(&1u16.to_le_bytes());
    kernel[0x238..0x23c].copy_from_slice(&2047u32.to_le_bytes());
    kernel[0x258..0x260].copy_from_slice(&(KERNEL_ADDRESS as u64).to_le_bytes());
    kernel[0x260..0x264].copy_from_slice(&0x300_0000u32.to_le_bytes());
    kernel[SETUP_SIZE..].fill(0xa5);
    kernel
}

#[test]
fn loads_header_payload_and_page_aligned_initramfs() {
    let kernel = kernel_fixture();
    let image = LinuxImage::parse(&kernel, INITRD_SIZE, GUEST_SIZE, 96).unwrap();
    assert_eq!(image.header, &kernel[0x1f1..0x26c]);
    assert_eq!(image.payload, &kernel[SETUP_SIZE..]);
    assert_eq!(image.entry, KERNEL_ADDRESS);
    assert_eq!(image.initrd, GUEST_SIZE - INITRD_SIZE);
}

#[test]
fn rejects_missing_header_and_truncated_kernel() {
    let kernel = kernel_fixture();
    assert!(LinuxImage::parse(&kernel[..512], INITRD_SIZE, GUEST_SIZE, 96).is_err());
    assert_eq!(
        LinuxImage::parse(&kernel[..kernel.len() - 1], INITRD_SIZE, GUEST_SIZE, 96).unwrap_err(),
        "truncated Linux protected-mode payload",
    );
}

#[test]
fn rejects_initramfs_overlapping_kernel_decompression_space() {
    let kernel = kernel_fixture();
    assert_eq!(
        LinuxImage::parse(&kernel, INITRD_SIZE, 0x3f_ffff, 96).unwrap_err(),
        "Linux kernel overlaps initramfs",
    );
}

#[test]
fn rejects_oversized_command_line() {
    assert_eq!(
        LinuxImage::parse(&kernel_fixture(), INITRD_SIZE, GUEST_SIZE, 2049).unwrap_err(),
        "Linux command line exceeds kernel limit",
    );
}

#[test]
fn nested_page_directory_maps_exactly_the_reserved_guest_ram() {
    check_nested_page_directory(GuestRole::Single, GUEST_BASE, GUEST_END);
    check_nested_page_directory(GuestRole::Driver, GUEST_BASE, GUEST_END);
    check_nested_page_directory(GuestRole::Application, GUEST_END, DUAL_GUEST_END);
    check_nested_page_directory(
        GuestRole::ApplicationPeer,
        DUAL_GUEST_END,
        DUAL_GUEST_END + GUEST_SIZE,
    );
}

fn check_nested_page_directory(role: GuestRole, base: usize, end: usize) {
    let pages = guest_page_directory(GuestRam::for_role(role));
    let page_count = GUEST_SIZE / HUGE_PAGE_SIZE;
    let page_flags = (HUGE_PAGE_SIZE - 1) as u64;
    for (index, &entry) in pages[..page_count].iter().enumerate() {
        assert_eq!(entry & !page_flags, (base + index * HUGE_PAGE_SIZE) as u64);
        assert_eq!(entry & page_flags, 0x87);
    }
    assert_eq!(
        (pages[page_count - 1] & !page_flags) + HUGE_PAGE_SIZE as u64,
        end as u64
    );
    assert!(pages[page_count..].iter().all(|&entry| entry == 0));
}

#[test]
fn boot_options_preserve_single_and_require_extra_ram_for_dual() {
    for arguments in [b"".as_slice(), b"sill.bin sill.dual=off", b"skip.sill.dual"] {
        let roles = boot_options::roles(arguments);
        assert_eq!(roles, &[GuestRole::Single]);
        assert_eq!(boot_options::guest_ram_end(roles), GUEST_END);
    }
    let roles = boot_options::roles(b"sill.bin \tsill.dual\n");
    assert_eq!(roles, &[GuestRole::Driver, GuestRole::Application]);
    assert_eq!(boot_options::guest_ram_end(roles), DUAL_GUEST_END);
}

#[test]
fn two_applications_require_a_third_distinct_ram_window() {
    let roles = boot_options::roles(b"sill.dual sill.apps=2");
    assert_eq!(roles.len(), MAX_GUESTS);
    assert_eq!(roles[MAX_GUESTS - 1], GuestRole::ApplicationPeer);
    assert_eq!(boot_options::guest_ram_end(roles), 896 * 1024 * 1024);
}

#[test]
fn driver_mailbox_stays_outside_usable_ram_and_the_initramfs() {
    use memory::{STORAGE_MAILBOX_GPA, STORAGE_MAILBOX_SIZE};
    let kernel = kernel_fixture();
    let usable = GuestRole::Driver.boot_ram_size(true);
    let image = LinuxImage::parse(&kernel, INITRD_SIZE, usable, 96).unwrap();
    assert!(boot_options::has_argument(
        b"sill.dual sill.mailbox",
        b"sill.mailbox"
    ));
    assert!(!boot_options::has_argument(
        b"sill.mailbox=off",
        b"sill.mailbox"
    ));
    assert_eq!(usable, 0x0ffef000);
    assert_eq!(usable + STORAGE_MAILBOX_SIZE, GUEST_SIZE);
    assert_eq!(usable, STORAGE_MAILBOX_GPA);
    assert_eq!(image.initrd + INITRD_SIZE, usable);
    assert_eq!(GuestRole::Driver.boot_ram_size(false), GUEST_SIZE);
    assert_eq!(GuestRole::Application.boot_ram_size(true), GUEST_SIZE);
    assert_eq!(GuestRole::Single.boot_ram_size(true), GUEST_SIZE);
}

#[test]
fn boot_ram_ranges_preserve_the_low_hole_and_driver_mailbox() {
    for role in [GuestRole::Single, GuestRole::Driver, GuestRole::Application] {
        for mailbox in [false, true] {
            let layout = role.boot_ram_layout(mailbox);
            let end = if mailbox && role == GuestRole::Driver {
                memory::STORAGE_MAILBOX_GPA
            } else {
                GUEST_SIZE
            };
            assert_eq!(layout.low, 0..0x9f000);
            assert_eq!(layout.high, 0x100000..end);
        }
    }
}
#[path = "../src/svm/storage/startup.rs"]
mod storage_startup;
