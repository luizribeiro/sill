use core::arch::{asm, x86_64::__cpuid_count};

const XSAVE_SIZE: usize = 16 * 1024;
const CR4_OSXSAVE: u64 = 1 << 18;

#[repr(C, align(64))]
pub struct GuestXstate {
    bytes: [u8; XSAVE_SIZE],
    xcr0: u64,
}

impl GuestXstate {
    pub const fn reset() -> Self {
        let mut bytes = [0; XSAVE_SIZE];
        bytes[0] = 0x7f;
        bytes[1] = 0x03;
        bytes[24] = 0x80;
        bytes[25] = 0x1f;
        Self { bytes, xcr0: 1 }
    }
}

#[derive(Clone, Copy)]
pub struct XstatePolicy(u64);

impl XstatePolicy {
    pub fn detect() -> Self {
        if __cpuid_count(1, 0).ecx & (1 << 26) == 0 {
            return Self(0);
        }
        let info = __cpuid_count(0xd, 0);
        assert!(
            info.ecx as usize <= XSAVE_SIZE,
            "unsupported CPU extended state size"
        );
        Self(u64::from(info.edx) << 32 | u64::from(info.eax))
    }

    pub unsafe fn load(self, state: &GuestXstate) {
        // SAFETY: The monitor has exclusive use of the processor during a state switch.
        unsafe {
            if self.0 == 0 {
                asm!("fxrstor64 [{state}]", state = in(reg) state.bytes.as_ptr(), options(nostack));
                return;
            }
            let cr4 = enable_xsave();
            set_xcr0(self.0);
            asm!("xrstor64 [{state}]", state = in(reg) state.bytes.as_ptr(),
                in("eax") self.0 as u32, in("edx") (self.0 >> 32) as u32, options(nostack));
            set_xcr0(state.xcr0);
            write_cr4(cr4);
        }
    }

    pub unsafe fn save(self, state: &mut GuestXstate) {
        // SAFETY: The monitor has exclusive use of the processor during a state switch.
        unsafe {
            if self.0 == 0 {
                asm!("fxsave64 [{state}]", state = in(reg) state.bytes.as_mut_ptr(), options(nostack));
                return;
            }
            let cr4 = enable_xsave();
            state.xcr0 = xcr0();
            asm!("xsave64 [{state}]", state = in(reg) state.bytes.as_mut_ptr(),
                in("eax") state.xcr0 as u32, in("edx") (state.xcr0 >> 32) as u32, options(nostack));
            write_cr4(cr4);
        }
    }
}

unsafe fn enable_xsave() -> u64 {
    let cr4: u64;
    unsafe {
        asm!("mov {cr4}, cr4", cr4 = out(reg) cr4, options(nostack));
        write_cr4(cr4 | CR4_OSXSAVE);
    }
    cr4
}

unsafe fn write_cr4(value: u64) {
    unsafe { asm!("mov cr4, {value}", value = in(reg) value, options(nostack)) }
}

unsafe fn xcr0() -> u64 {
    let low: u32;
    let high: u32;
    unsafe { asm!("xgetbv", in("ecx") 0, out("eax") low, out("edx") high, options(nostack)) };
    u64::from(high) << 32 | u64::from(low)
}

unsafe fn set_xcr0(mask: u64) {
    unsafe {
        asm!("xsetbv", in("ecx") 0, in("eax") mask as u32,
            in("edx") (mask >> 32) as u32, options(nostack))
    }
}
