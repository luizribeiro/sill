use core::arch::x86_64::CpuidResult;

const XSAVE: u32 = 1 << 26;
const OSXSAVE: u32 = 1 << 27;
const CR4_OSXSAVE: u64 = 1 << 18;
const XSAVES: u32 = 1 << 3;
const XFD: u32 = 1 << 4;
const SPEC_CTRL: u32 = 1 << 26;
const SPEC_CTRL_SSBD: u32 = 1 << 31;
const ABSENT: CpuidResult = CpuidResult {
    eax: 0,
    ebx: 0,
    ecx: 0,
    edx: 0,
};

pub(crate) fn linux_leaf(
    function: u32,
    subleaf: u32,
    mut host: CpuidResult,
    guest_cr4: u64,
) -> CpuidResult {
    match (function, subleaf) {
        (1, _) => {
            host.ecx &= !((1 << 5) | (1 << 21) | OSXSAVE | (1 << 31));
            if host.ecx & XSAVE != 0 && guest_cr4 & CR4_OSXSAVE != 0 {
                host.ecx |= OSXSAVE;
            }
            host.edx &= !(1 << 9);
        }
        (7, 0) => {
            host.ecx &= !(1 << 7); // CET shadow stacks need supervisor xstate.
            // The intercepted SPEC_CTRL and PRED_CMD MSRs have no guest backing.
            host.edx &= !(SPEC_CTRL | SPEC_CTRL_SSBD);
        }
        (0xd, 1) => {
            host.eax &= !(XSAVES | XFD);
            host.ecx = 0;
            host.edx = 0;
        }
        (0xd, 2..) if host.ecx & 1 != 0 => host = ABSENT,
        (0xd, 2..) => host.ecx &= !(1 << 2),
        (0x8000_0001, _) => host.ecx &= !(1 << 2),
        _ => {}
    }
    host
}

#[cfg(test)]
#[test]
fn advertises_osxsave_from_guest_cr4_and_available_xsave() {
    let mut host = CpuidResult {
        ecx: XSAVE | OSXSAVE,
        ..ABSENT
    };
    assert_eq!(linux_leaf(1, 0, host, 0).ecx, XSAVE);
    assert_eq!(linux_leaf(1, 0, host, CR4_OSXSAVE).ecx, XSAVE | OSXSAVE);
    host.ecx = OSXSAVE;
    assert_eq!(linux_leaf(1, 0, host, CR4_OSXSAVE).ecx, 0);
}

#[cfg(test)]
#[test]
fn exposes_user_xstate_and_hides_unsupported_supervisor_state() {
    let mut host = CpuidResult {
        eax: 0x1f,
        ebx: 0x345,
        ecx: 1,
        edx: 2,
    };
    let features = linux_leaf(0xd, 1, host, 0);
    assert_eq!(
        (features.eax, features.ebx, features.ecx, features.edx),
        (7, 0x345, 0, 0)
    );
    assert_eq!(linux_leaf(0xd, 12, host, 0), ABSENT);
    host.ecx = 6;
    assert_eq!(linux_leaf(0xd, 9, host, 0), CpuidResult { ecx: 2, ..host });
    host.ecx = u32::MAX;
    assert_eq!(linux_leaf(7, 0, host, 0).ecx, u32::MAX & !(1 << 7));
}

#[cfg(test)]
#[test]
fn hides_spec_ctrl_and_dependent_ssbd_in_structured_feature_leaf() {
    let unrelated_feature = 1 << 4;
    for edx in [SPEC_CTRL_SSBD, SPEC_CTRL | SPEC_CTRL_SSBD] {
        let host = CpuidResult {
            edx: edx | unrelated_feature,
            ..ABSENT
        };
        assert_eq!(
            linux_leaf(7, 0, host, 0),
            CpuidResult {
                edx: unrelated_feature,
                ..host
            }
        );
        assert_eq!(linux_leaf(7, 1, host, 0), host);
    }
    let amd = CpuidResult {
        ebx: (1 << 24) | (1 << 25),
        ..ABSENT
    };
    assert_eq!(linux_leaf(0x8000_0008, 0, amd, 0), amd);
}
