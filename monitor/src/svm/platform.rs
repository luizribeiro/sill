use core::arch::x86_64::{__cpuid_count, CpuidResult};

pub(crate) fn is_qemu_tcg() -> bool {
    tcg_cpuid(__cpuid_count(1, 0).ecx, __cpuid_count(0x4000_0000, 0))
}

fn tcg_cpuid(features: u32, vendor: CpuidResult) -> bool {
    features & (1 << 31) != 0
        && vendor.eax >= 0x4000_0000
        && vendor.ebx.to_le_bytes() == *b"TCGT"
        && vendor.ecx.to_le_bytes() == *b"CGTC"
        && vendor.edx.to_le_bytes() == *b"GTCG"
}

#[cfg(test)]
#[test]
fn requires_tcg_identity_and_hypervisor_bit() {
    let mut vendor = CpuidResult {
        eax: 0x4000_0001,
        ebx: u32::from_le_bytes(*b"TCGT"),
        ecx: u32::from_le_bytes(*b"CGTC"),
        edx: u32::from_le_bytes(*b"GTCG"),
    };
    assert!(tcg_cpuid(1 << 31, vendor));
    assert!(!tcg_cpuid(0, vendor));
    vendor.edx = 0;
    assert!(!tcg_cpuid(1 << 31, vendor));
}
