#[path = "../src/memory.rs"]
#[allow(dead_code)]
mod memory;
use memory::{GuestRam, GuestRole, guest_page_directory};

const MIB: usize = 1024 * 1024;
const GUEST_BYTES: usize = 256 * MIB;
const LEAF_BYTES: usize = 2 * MIB;
const PHYSICAL_LEAF_MASK: u64 = ((1u64 << 52) - 1) & !((1u64 << 21) - 1);
const LEAF_FLAGS: u64 = 0x87;

#[kani::proof]
#[kani::unwind(130)]
fn per_role_page_directory_offsets_and_holes() {
    let role = match kani::any::<u8>() {
        0 => GuestRole::Single,
        1 => GuestRole::Driver,
        2 => GuestRole::Application,
        3 => GuestRole::ApplicationPeer,
        _ => return,
    };
    let index: usize = kani::any();
    let byte: usize = kani::any();
    kani::assume(index < 512 && byte < LEAF_BYTES);
    let assigned_base = match role {
        GuestRole::Single | GuestRole::Driver => 128 * MIB,
        GuestRole::Application => 384 * MIB,
        GuestRole::ApplicationPeer => 640 * MIB,
    };
    let entries = guest_page_directory(GuestRam::for_role(role));
    let entry = entries[index];
    let gpa = index * LEAF_BYTES + byte;
    if gpa < GUEST_BYTES {
        let translated = (entry & PHYSICAL_LEAF_MASK) as usize + byte;
        assert_eq!(entry & !PHYSICAL_LEAF_MASK, LEAF_FLAGS);
        assert_eq!(translated, assigned_base + gpa);
        assert!(translated < assigned_base + GUEST_BYTES);
        if role == GuestRole::Driver && gpa >= 0x0ffef000 {
            assert!(translated >= 384 * MIB - 0x11000);
            assert!(translated < 384 * MIB);
        }
    } else {
        assert_eq!(entry, 0);
    }
}

#[kani::proof]
fn role_admission_slots_are_disjoint() {
    let driver = GuestRam::for_role(GuestRole::Driver).base;
    let application = GuestRam::for_role(GuestRole::Application).base;
    assert!(driver >= 128 * MIB);
    assert!(driver + GUEST_BYTES <= application);
    let peer = GuestRam::for_role(GuestRole::ApplicationPeer).base;
    assert!(application + GUEST_BYTES <= peer);
    assert!(peer + GUEST_BYTES <= 896 * MIB);
    assert_eq!(GuestRam::for_role(GuestRole::Single).base, driver);
    assert_eq!(GuestRole::Driver.boot_ram_size(true), 0x0ffef000);
    assert_eq!(GuestRole::Application.boot_ram_size(true), GUEST_BYTES);
}
