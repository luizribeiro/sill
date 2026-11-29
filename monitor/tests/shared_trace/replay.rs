use crate::memory::GuestRole;

use super::{
    Aligned, PAGE_SIZE, Vmcb,
    demand::shared::Shared,
    exit_code, tables,
    witness::{Arena, PROBE, leaf},
};

const OLD: GuestRole = GuestRole::Application;
const PEER: GuestRole = GuestRole::ApplicationPeer;
const DRIVER: GuestRole = GuestRole::Driver;
const PROBE_PAGES: usize = 112;

#[test]
fn replays_shared_cpu_trace() {
    let path =
        std::env::var_os("SILL_SHARED_CPU_TRACE").expect("one projected trace file required");
    let schedule = std::fs::read_to_string(path).unwrap();
    let arena = Arena::map();
    // SAFETY: This process owns its fixed arena and has no executing guest or device.
    let mut shared = unsafe { Shared::prepare(512) };
    let old = tables::initialize_guest(OLD, shared.leaf_tables(OLD));
    let peer = tables::initialize_guest(PEER, shared.leaf_tables(PEER));
    let mut vmcb = Aligned(Vmcb::zero());
    let mut request = None;
    let mut original = 0;
    let mut reused = false;
    for row in schedule.lines() {
        let (event, expected) = row.split_once(' ').unwrap();
        match event {
            "Dirty" => {
                shared.writer(OLD).unwrap()(PROBE, &[0x47]).unwrap();
                original = leaf(&shared, OLD, PROBE);
                assert_ne!(original, 0);
            }
            "Detach" => shared.retire(OLD),
            "AskDriver" | "AskPeer" | "RetryDriver" => {
                request = shared.request(if event == "AskPeer" { PEER } else { DRIVER });
                if request.is_some() {
                    vmcb.0.request_revocation_flush();
                    assert_eq!(vmcb.0.exit_code(), u64::MAX);
                    // SAFETY: The aligned VMCB owns this architectural control byte.
                    assert_eq!(
                        unsafe { (vmcb.0.address() as *const u8).add(0x5c).read() },
                        1
                    );
                }
            }
            "Cpuid" | "Hlt" | "Interrupt" | "NestedFault" | "Shutdown" | "NoEntry"
            | "RetryCpuid" => {
                if let Some(request) = request.take() {
                    shared.observe(request, exit_code(event));
                }
            }
            "Scrub" => {
                for _ in 0..4 {
                    shared.scrub();
                }
            }
            "PeerProbe" => {
                for index in 0..PROBE_PAGES {
                    let gpa = PROBE + index * PAGE_SIZE;
                    shared.writer(PEER).unwrap()(gpa + 512, &[0]).unwrap();
                    reused |= leaf(&shared, PEER, gpa) == original;
                }
            }
            _ => panic!("unknown trace event {event}"),
        }
        assert_ne!(root_entry(peer.nested), 0);
        let attached = root_entry(old.nested) != 0;
        let page = arena.page(original);
        let dirty = page[0] == 0x47;
        assert!(dirty || page[0] == 0);
        assert!(page[1..].iter().all(|byte| *byte == 0));
        let state = if attached || reused {
            "mapped"
        } else if dirty {
            "retiring"
        } else {
            "free"
        };
        let can_request = shared.request(DRIVER).is_some();
        let actual = format!(
            "{state} {} {} {} {}",
            u8::from(can_request),
            u8::from(request.is_some()),
            u8::from(dirty),
            u8::from(reused)
        );
        assert_eq!(actual, expected, "trace conformance mismatch after {event}");
        assert!(attached || shared.writer(OLD).unwrap()(PROBE, &[0]).is_err());
    }
}

fn root_entry(address: u64) -> u64 {
    // SAFETY: The actual initialized nested root is aligned, monitor-owned and live.
    unsafe { (address as *const u64).read_volatile() }
}
