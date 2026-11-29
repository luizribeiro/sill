use core::arch::asm;

pub unsafe fn read_msr(register: u32) -> u64 {
    let (low, high): (u32, u32);
    // SAFETY: The caller selects an MSR readable on the active CPU.
    unsafe { asm!("rdmsr", in("ecx") register, out("eax") low, out("edx") high, options(nostack)) };
    (u64::from(high) << 32) | u64::from(low)
}

pub unsafe fn write_msr(register: u32, value: u64) {
    // SAFETY: The caller selects an MSR and value supported by the active CPU.
    unsafe {
        asm!("wrmsr", in("ecx") register, in("eax") value as u32, in("edx") (value >> 32) as u32, options(nostack))
    };
}

pub(super) unsafe fn set_bits(register: u32, bits: u64) {
    // SAFETY: The caller owns the MSR and supplies supported bit selections.
    let prior = unsafe { read_msr(register) };
    if prior & bits != bits {
        unsafe { write_msr(register, prior | bits) };
    }
}
