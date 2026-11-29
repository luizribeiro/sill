use core::arch::x86_64::{__cpuid_count, CpuidResult};

pub(crate) fn is_qemu_tcg() -> bool {
    tcg_cpuid(__cpuid_count(1, 0).ecx, __cpuid_count(0x4000_0000, 0))
}

pub(crate) fn is_amd_kvm() -> bool {
    amd_kvm_cpuid(
        __cpuid_count(0, 0),
        __cpuid_count(1, 0),
        __cpuid_count(0x4000_0000, 0),
    )
}

fn amd_kvm_cpuid(cpu: CpuidResult, features: CpuidResult, platform: CpuidResult) -> bool {
    const REQUIRED: u32 = (1 << 4) | (1 << 5) | (1 << 9) | (1 << 16);
    (cpu.ebx, cpu.edx, cpu.ecx)
        == (
            u32::from_le_bytes(*b"Auth"),
            u32::from_le_bytes(*b"enti"),
            u32::from_le_bytes(*b"cAMD"),
        )
        && features.edx & REQUIRED == REQUIRED
        && features.ecx & (1 << 31) != 0
        && platform.eax >= 0x4000_0001
        && (platform.ebx, platform.ecx, platform.edx)
            == (
                u32::from_le_bytes(*b"KVMK"),
                u32::from_le_bytes(*b"VMKV"),
                u32::from_le_bytes(*b"M\0\0\0"),
            )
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

#[cfg(test)]
#[test]
fn kvm_timer_requires_amd_identity_and_apic_access_features() {
    let amd = CpuidResult {
        eax: 1,
        ebx: u32::from_le_bytes(*b"Auth"),
        ecx: u32::from_le_bytes(*b"cAMD"),
        edx: u32::from_le_bytes(*b"enti"),
    };
    let kvm = CpuidResult {
        eax: 0x4000_0001,
        ebx: u32::from_le_bytes(*b"KVMK"),
        ecx: u32::from_le_bytes(*b"VMKV"),
        edx: u32::from_le_bytes(*b"M\0\0\0"),
    };
    let features = CpuidResult {
        eax: 0,
        ebx: 0,
        ecx: 1 << 31,
        edx: (1 << 4) | (1 << 5) | (1 << 9) | (1 << 16),
    };
    assert!(amd_kvm_cpuid(amd, features, kvm));
    assert!(!amd_kvm_cpuid(kvm, features, kvm));
    assert!(!amd_kvm_cpuid(amd, features, amd));
    assert!(!amd_kvm_cpuid(amd, CpuidResult { ecx: 0, ..features }, kvm));
    for bit in [4, 5, 9, 16] {
        let missing = CpuidResult {
            edx: features.edx & !(1 << bit),
            ..features
        };
        assert!(!amd_kvm_cpuid(amd, missing, kvm));
    }
}
