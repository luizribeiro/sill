#![allow(dead_code)]

#[path = "../src/svm/demand/eager_retirement.rs"]
mod eager_retirement;
#[path = "../src/memory.rs"]
mod memory;
#[path = "../src/svm/demand/revocation.rs"]
mod revocation;

use memory::GuestRole;
use revocation::Revocation;

const PAGE_SIZE: usize = 4096;

#[kani::proof]
fn observation_requires_detachment_and_a_flush_requested_driver_exit() {
    let detached: bool = kani::any();
    let entered_and_returned: bool = kani::any();
    let exit: u64 = kani::any();
    let role = match kani::any::<u8>() {
        0 => GuestRole::Single,
        1 => GuestRole::Driver,
        _ => GuestRole::Application,
    };
    let mut state = Revocation::Dormant;
    if detached {
        state.detached();
    }
    let request = state.request(role);
    let expected = detached
        && entered_and_returned
        && role == GuestRole::Driver
        && (exit == 0x72 || exit == 0x78);
    let observed = entered_and_returned && state.observe(request, exit);
    assert_eq!(observed, expected);
    let pending = state == Revocation::Pending;
    assert_eq!(pending, detached && !observed);
    assert_eq!(state == Revocation::Observed, observed);
    if observed {
        state.detached();
        assert!(state.request(GuestRole::Driver).is_none());
        assert_eq!(state, Revocation::Observed);
    }
}
