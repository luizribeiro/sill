use core::arch::x86_64::CpuidResult;

#[path = "../src/svm/exits/cpuid.rs"]
mod cpuid;

fn native_leaf() -> CpuidResult {
    CpuidResult {
        eax: kani::any(),
        ebx: kani::any(),
        ecx: kani::any(),
        edx: kani::any(),
    }
}

#[kani::proof]
fn reports_osxsave_from_the_guest_control_register() {
    let native = native_leaf();
    let cr4: u64 = kani::any();
    let guest = cpuid::linux_leaf(1, 0, native, cr4);
    let xsave = native.ecx & (1 << 26) != 0;
    let osxsave = guest.ecx & (1 << 27) != 0;
    assert_eq!(osxsave, xsave && cr4 & (1 << 18) != 0);
    let denied = (1 << 5) | (1 << 21) | (1 << 31);
    assert_eq!(guest.ecx & denied, 0);
    assert_eq!(
        guest.ecx & !(denied | (1 << 27)),
        native.ecx & !(denied | (1 << 27))
    );
    assert_eq!(guest.edx, native.edx & !(1 << 9));
    assert_eq!((guest.eax, guest.ebx), (native.eax, native.ebx));
}

#[kani::proof]
fn hides_unvirtualized_supervisor_and_dynamic_xstate() {
    let native = native_leaf();
    let cr4: u64 = kani::any();
    let flags = cpuid::linux_leaf(0xd, 1, native, cr4);
    assert_eq!(flags.eax, native.eax & !0x18);
    assert_eq!((flags.ebx, flags.ecx, flags.edx), (native.ebx, 0, 0));

    let subleaf: u32 = kani::any_where(|index| *index >= 2);
    let component = cpuid::linux_leaf(0xd, subleaf, native, cr4);
    if native.ecx & 1 != 0 {
        assert_eq!(
            (component.eax, component.ebx, component.ecx, component.edx),
            (0, 0, 0, 0)
        );
    } else {
        assert_eq!(component.ecx, native.ecx & !4);
        assert_eq!(
            (component.eax, component.ebx, component.edx),
            (native.eax, native.ebx, native.edx)
        );
    }
    let features = cpuid::linux_leaf(7, 0, native, cr4);
    assert_eq!(features.ecx, native.ecx & !(1 << 7));
    assert_eq!((features.eax, features.ebx), (native.eax, native.ebx));
}

#[kani::proof]
fn hides_only_the_structured_spec_ctrl_and_ssbd_bits_in_edx() {
    let native = native_leaf();
    let cr4: u64 = kani::any();
    let features = cpuid::linux_leaf(7, 0, native, cr4);
    assert_eq!(
        features.edx,
        native.edx & !((1 << 31) | (1 << 26))
    );
    let subleaf: u32 = kani::any_where(|index| *index > 0);
    assert_eq!(cpuid::linux_leaf(7, subleaf, native, cr4), native);
    assert_eq!(cpuid::linux_leaf(0x8000_0008, 0, native, cr4), native);
}
