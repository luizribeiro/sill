use core::arch::x86_64::CpuidResult;

pub(super) fn single_cpu(
    function: u32,
    subleaf: u32,
    mut result: CpuidResult,
    apic_enabled: bool,
) -> CpuidResult {
    match function {
        1 => {
            result.ebx = (result.ebx & 0xffff) | (1 << 16);
            result.ecx &= !((1 << 5) | (1 << 21) | (1 << 24) | (1 << 31));
            result.edx = (result.edx & !((1 << 28) | (1 << 9))) | (u32::from(apic_enabled) << 9);
        }
        4 | 0x8000001d => result.eax &= (1 << 14) - 1,
        0xb | 0x1f => {
            let (count, kind) = match subleaf {
                0 => (1, 1),
                1 => (1, 2),
                _ => (0, 0),
            };
            result = CpuidResult {
                eax: 0,
                ebx: count,
                ecx: (kind << 8) | (subleaf & 0xff),
                edx: 0,
            };
        }
        0x80000001 => result.ecx &= !((1 << 2) | (1 << 21)),
        0x80000008 => result.ecx &= !0x0000_f0ff,
        _ => {}
    }
    result
}

#[cfg(test)]
#[test]
fn exposes_one_xapic_cpu_without_the_unimplemented_timer_and_svm_features() {
    let host = CpuidResult {
        eax: u32::MAX,
        ebx: u32::MAX,
        ecx: u32::MAX,
        edx: u32::MAX,
    };
    let features = single_cpu(1, 0, host, true);
    assert_eq!(features.ebx >> 16, 1);
    assert_eq!(features.ecx & ((1 << 21) | (1 << 24)), 0);
    assert_eq!(features.edx & ((1 << 9) | (1 << 28)), 1 << 9);
    assert_eq!(single_cpu(1, 0, host, false).edx & (1 << 9), 0);
    assert_eq!(single_cpu(0xb, 1, host, true).ebx, 1);
    assert_eq!(single_cpu(0xb, 2, host, true).ebx, 0);
    assert_eq!(single_cpu(0x80000008, 0, host, true).ecx & 0xf0ff, 0);
}
