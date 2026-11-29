#[path = "boot_options/block_geometry.rs"]
pub(crate) mod block_geometry;
#[path = "boot_options/demand_budget.rs"]
pub(crate) mod demand_budget;

use crate::memory::{GUEST_END, GUEST_SIZE, GuestRole};

pub fn roles(arguments: &[u8]) -> &'static [GuestRole] {
    if has_argument(arguments, b"sill.apps=2") {
        assert!(
            has_argument(arguments, b"sill.dual"),
            "sill.apps=2 requires sill.dual"
        );
        &[
            GuestRole::Driver,
            GuestRole::Application,
            GuestRole::ApplicationPeer,
        ]
    } else if has_argument(arguments, b"sill.dual") {
        &[GuestRole::Driver, GuestRole::Application]
    } else {
        &[GuestRole::Single]
    }
}

pub fn has_argument(arguments: &[u8], name: &[u8]) -> bool {
    arguments
        .split(|byte| byte.is_ascii_whitespace())
        .any(|argument| argument == name)
}

pub(crate) fn kvm_preemption_profile(arguments: &[u8]) -> bool {
    const CORE: [&[u8]; 3] = [b"sill.dual", b"sill.preempt", b"sill.preempt.kvm"];
    const MANAGED: [&[u8]; 3] = [b"sill.serial", b"sill.manage", b"sill.app.lock-io"];
    let options = arguments
        .split(u8::is_ascii_whitespace)
        .filter(|argument| argument.starts_with(b"sill."));
    let includes = |name: &[u8]| options.clone().any(|argument| argument == name);
    let count = options.clone().count();
    CORE.into_iter().all(includes)
        && (count == CORE.len()
            || (count == CORE.len() + MANAGED.len() && MANAGED.into_iter().all(includes)))
}

#[cfg(test)]
#[test]
fn kvm_preemption_accepts_only_the_direct_cpu_profile() {
    let valid = b"/boot/sill-monitor.bin sill.dual sill.preempt sill.preempt.kvm";
    assert!(kvm_preemption_profile(valid));
    assert!(kvm_preemption_profile(
        b"sill.preempt.kvm sill.dual sill.preempt"
    ));
    assert!(!kvm_preemption_profile(
        b"sill.dual sill.preempt.kvm sill.preempt.kvm"
    ));
    assert!(!kvm_preemption_profile(b"sill.dual sill.preempt.kvm"));
    assert!(!kvm_preemption_profile(
        b"sill.dual sill.preempt sill.preempt.kvm sill.net"
    ));
    assert!(kvm_preemption_profile(
        b"sill.dual sill.preempt sill.preempt.kvm sill.manage sill.app.lock-io sill.serial"
    ));
    assert!(!kvm_preemption_profile(
        b"sill.dual sill.preempt sill.preempt.kvm sill.manage sill.serial"
    ));
    assert!(!kvm_preemption_profile(
        b"sill.dual sill.preempt sill.preempt.kvm sill.manage sill.app.lock-io sill.serial sill.manage.reuse"
    ));
}

pub(crate) fn watchdog_ib700(arguments: &[u8], supported: bool) -> bool {
    let mut values = arguments
        .split(|byte| byte.is_ascii_whitespace())
        .filter_map(|argument| argument.strip_prefix(b"sill.watchdog="));
    let Some(backend) = values.next() else {
        return false;
    };
    assert!(values.next().is_none(), "duplicate sill.watchdog argument");
    assert!(backend == b"ib700", "unsupported sill.watchdog backend");
    assert!(
        supported,
        "sill.watchdog=ib700 requires preemptive CPU-only eager dual guests"
    );
    true
}

pub fn guest_ram_end(roles: &[GuestRole]) -> usize {
    let last_slot = roles.iter().map(|role| role.slot()).max().unwrap_or(0);
    GUEST_END + last_slot * GUEST_SIZE
}

pub(crate) struct DiskSmoke<'a> {
    pub(crate) phase: &'a str,
    pub(crate) nonce: &'a str,
}

pub(crate) fn demand_application(arguments: &[u8], dual: bool, devices: bool) -> bool {
    let demand = has_argument(arguments, b"sill.demand");
    assert!(!demand || dual, "sill.demand requires sill.dual");
    assert!(!demand || !devices, "sill.demand requires CPU-only guests");
    demand
}

pub(crate) fn locked_application_io(arguments: &[u8], supported_profile: bool) -> bool {
    let locked = has_argument(arguments, b"sill.app.lock-io");
    assert!(
        !locked || supported_profile,
        "sill.app.lock-io requires eager guests without block devices or SMP"
    );
    locked
}

pub(crate) fn block_read_only(arguments: &[u8], ram_storage: bool) -> bool {
    let read_only = has_argument(arguments, b"sill.block.ro");
    assert!(
        !read_only || ram_storage,
        "sill.block.ro requires RAM-backed sill.block"
    );
    read_only
}

pub(crate) fn block_select(arguments: &[u8], networked_readiness: bool) -> bool {
    let select = has_argument(arguments, b"sill.block.select");
    assert!(
        !select || networked_readiness,
        "sill.block.select requires sill.net and sill.block.ready"
    );
    select
}

pub(crate) fn block_ready(arguments: &[u8], preemptive_ram_block: bool) -> bool {
    let ready = has_argument(arguments, b"sill.block.ready");
    assert!(
        !ready || preemptive_ram_block,
        "sill.block.ready requires preemptive RAM-backed sill.block"
    );
    ready
}

pub(crate) fn disk_smoke(arguments: &[u8]) -> Option<DiskSmoke<'_>> {
    if !has_argument(arguments, b"sill.block.disk") {
        return None;
    }
    let value = |key| {
        let mut matches = arguments
            .split(|byte| byte.is_ascii_whitespace())
            .filter_map(|argument| argument.strip_prefix(key));
        let value = matches.next().expect("missing disk smoke argument");
        assert!(matches.next().is_none(), "duplicate disk smoke argument");
        core::str::from_utf8(value).expect("disk smoke argument is not UTF-8")
    };
    let phase = value(b"sill.block.phase=".as_slice());
    let nonce = value(b"sill.block.nonce=".as_slice());
    assert!(
        matches!(phase, "write" | "read"),
        "invalid disk smoke phase"
    );
    assert!(
        nonce.len() == 32
            && nonce
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')),
        "invalid disk smoke nonce"
    );
    Some(DiskSmoke { phase, nonce })
}

#[cfg(test)]
mod disk_tests {
    use super::{
        block_read_only, block_ready, demand_application, disk_smoke, locked_application_io,
    };

    #[test]
    fn locked_io_requires_an_exact_opt_in() {
        assert!(!locked_application_io(b"sill.app.lock-io=1", false));
        assert!(locked_application_io(b"sill.dual sill.app.lock-io", true));
    }

    #[test]
    #[should_panic(
        expected = "sill.app.lock-io requires eager guests without block devices or SMP"
    )]
    fn locked_io_rejects_unsupported_profiles() {
        locked_application_io(b"sill.app.lock-io", false);
    }

    #[test]
    fn block_readiness_requires_an_exact_opt_in() {
        assert!(!block_ready(b"sill.block.ready=1", false));
        assert!(block_ready(
            b"sill.dual sill.block sill.preempt sill.block.ready",
            true
        ));
    }

    #[test]
    #[should_panic(expected = "sill.block.ready requires preemptive RAM-backed sill.block")]
    fn block_readiness_rejects_an_unsupported_profile() {
        block_ready(b"sill.dual sill.block sill.block.ready", false);
    }

    #[test]
    fn demand_requires_an_exact_opt_in() {
        assert!(!demand_application(b"sill.demand=1", false, true));
        assert!(demand_application(b"sill.dual sill.demand", true, false));
    }

    #[test]
    #[should_panic(expected = "sill.demand requires sill.dual")]
    fn demand_rejects_single_guest() {
        demand_application(b"sill.demand", false, false);
    }

    #[test]
    #[should_panic(expected = "sill.demand requires CPU-only guests")]
    fn demand_rejects_device_profiles() {
        demand_application(b"sill.dual sill.demand sill.block", true, true);
    }

    #[test]
    fn read_only_requires_an_exact_opt_in() {
        assert!(!block_read_only(b"sill.dual sill.block", true));
        assert!(!block_read_only(b"sill.block.ro=1", false));
        assert!(block_read_only(b"sill.dual sill.block sill.block.ro", true));
    }

    #[test]
    #[should_panic(expected = "sill.block.ro requires RAM-backed sill.block")]
    fn rejects_read_only_without_a_ram_backed_block_profile() {
        block_read_only(b"sill.block.ro", false);
    }

    #[test]
    fn parses_only_an_opted_in_disk_smoke() {
        assert!(disk_smoke(b"sill.dual sill.block sill.block.disk=0").is_none());
        let profile = disk_smoke(
            b"sill.block.phase=read sill.block.disk sill.block.nonce=0123456789abcdef0123456789abcdef",
        )
        .unwrap();
        assert_eq!(profile.phase, "read");
        assert_eq!(profile.nonce, "0123456789abcdef0123456789abcdef");
    }

    #[test]
    #[should_panic(expected = "invalid disk smoke nonce")]
    fn rejects_a_nonce_with_untrusted_command_line_text() {
        disk_smoke(b"sill.block.disk sill.block.phase=write sill.block.nonce=bad");
    }
}
