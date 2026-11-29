use core::num::NonZeroU32;

use crate::linux;

use super::{STATE, Vmcb};

const INTERCEPT_INTR: u32 = 1;
const INTERCEPT_RDTSC: u32 = 1 << 14;
const INTERCEPT_CPUID: u32 = 1 << 18;
const INTERCEPT_PAUSE: u32 = 1 << 23;
const INTERCEPT_HLT: u32 = 1 << 24;
const INTERCEPT_INVLPGA: u32 = 1 << 26;
const INTERCEPT_IOIO: u32 = 1 << 27;
const INTERCEPT_MSR: u32 = 1 << 28;
const INTERCEPT_SHUTDOWN: u32 = 1 << 31;
const INTERCEPT_SVM: u32 = 0x7f;
const INTERCEPT_RDTSCP: u32 = 1 << 7;
const RESET_SEGMENT: u16 = 0xf000;
const RESET_BASE: u64 = 0xffff_0000;
const RESET_IP: u64 = 0xfff0;

impl Vmcb {
    pub const DEFAULT_ASID: NonZeroU32 = NonZeroU32::MIN;

    pub fn initialize(
        &mut self,
        io: u64,
        msrs: u64,
        nested: u64,
        entry: u64,
        virtual_legacy: bool,
        preemption: bool,
        asid: NonZeroU32,
    ) {
        self.initialize_controls(io, msrs, nested, virtual_legacy, preemption, asid);
        self.segment(0x00, 24, 0xc93, u32::MAX, 0);
        self.segment(0x10, 16, 0xc9b, u32::MAX, 0);
        self.segment(0x20, 24, 0xc93, u32::MAX, 0);
        self.segment(0x30, 24, 0xc93, u32::MAX, 0);
        self.segment(0x40, 24, 0xc93, u32::MAX, 0);
        self.segment(0x50, 24, 0xc93, u32::MAX, 0);
        self.segment(0x60, 0, 0, 31, linux::GDT as u64);
        self.segment(0x90, 0, 0x8b, 0x67, 0);
        self.write(STATE + 0x158, 0x11u64);
        self.set_rsp(linux::STACK as u64);
        self.set_rip(entry);
    }

    fn initialize_controls(
        &mut self,
        io: u64,
        msrs: u64,
        nested: u64,
        virtual_legacy: bool,
        preemption: bool,
        asid: NonZeroU32,
    ) {
        let cooperative = virtual_legacy && !preemption;
        self.write(
            0x0c,
            INTERCEPT_CPUID
                | INTERCEPT_HLT
                | INTERCEPT_INVLPGA
                | INTERCEPT_IOIO
                | INTERCEPT_MSR
                | INTERCEPT_SHUTDOWN
                | if preemption { INTERCEPT_INTR } else { 0 }
                | if cooperative {
                    INTERCEPT_PAUSE | INTERCEPT_RDTSC
                } else {
                    0
                },
        );
        self.write(
            0x10,
            INTERCEPT_SVM | if cooperative { INTERCEPT_RDTSCP } else { 0 },
        );
        self.write(0x40, io);
        self.write(0x48, msrs);
        self.write(0x58, asid.get());
        if virtual_legacy {
            self.write(0x60, 1u32 << 24);
        }
        self.write(0x90, 1u64);
        self.write(0xb0, nested);

        self.write(STATE + 0xd0, 1u64 << 12);
        self.write(STATE + 0x148, 0u64);
        self.write(STATE + 0x160, 0x400u64);
        self.write(STATE + 0x168, 0xffff0ff0u64);
        self.write(STATE + 0x170, 2u64);
        self.write(STATE + 0x268, 0x0007040600070406u64);
    }

    pub fn initialize_reset(
        &mut self,
        io: u64,
        msrs: u64,
        nested: u64,
        preemption: bool,
        asid: NonZeroU32,
    ) {
        *self = Self::zero();
        self.initialize_controls(io, msrs, nested, true, preemption, asid);
        self.initialize_real_mode(RESET_SEGMENT, RESET_BASE, RESET_IP);
    }

    /// Prepare an independent AP VMCB for the decoded SIPI vector.
    /// The caller must verify the trampoline and provide this App's tables.
    pub fn initialize_ap(&mut self, io: u64, msrs: u64, nested: u64, vector: u8, preemption: bool) {
        *self = Self::zero();
        self.initialize_controls(io, msrs, nested, true, preemption, Self::DEFAULT_ASID);
        let vector = u16::from(vector);
        self.initialize_real_mode(vector << 8, u64::from(vector) << 12, 0);
    }

    fn initialize_real_mode(&mut self, selector: u16, base: u64, ip: u64) {
        self.segment(0x10, selector, 0x9b, 0xffff, base);
        for offset in [0x00, 0x20, 0x30, 0x40, 0x50] {
            self.segment(offset, 0, 0x93, 0xffff, 0);
        }
        self.segment(0x60, 0, 0, 0xffff, 0);
        self.segment(0x70, 0, 0x82, 0xffff, 0);
        self.segment(0x80, 0, 0, 0xffff, 0);
        self.segment(0x90, 0, 0x8b, 0xffff, 0);
        self.write(STATE + 0x158, 0x6000_0010u64);
        self.set_rsp(0);
        self.set_rip(ip);
    }

    fn segment(&mut self, offset: usize, selector: u16, flags: u16, limit: u32, base: u64) {
        let offset = STATE + offset;
        self.write(offset, selector);
        self.write(offset + 2, flags);
        self.write(offset + 4, limit);
        self.write(offset + 8, base);
    }
}

#[cfg(test)]
#[test]
fn preemptive_guests_yield_to_interrupts_without_trapping_pause() {
    #[repr(C, align(4096))]
    struct AlignedVmcb(Vmcb);

    for (legacy, preemptive, expected) in [
        (false, false, 0),
        (true, false, INTERCEPT_PAUSE | INTERCEPT_RDTSC),
        (true, true, INTERCEPT_INTR),
    ] {
        let mut storage = AlignedVmcb(Vmcb::zero());
        let vmcb = &mut storage.0;
        vmcb.initialize(0, 0, 0, 0, legacy, preemptive, Vmcb::DEFAULT_ASID);
        let relevant = INTERCEPT_INTR | INTERCEPT_PAUSE | INTERCEPT_RDTSC;
        assert_eq!((vmcb.read(0x08) >> 32) as u32 & relevant, expected);
        assert_eq!(
            vmcb.read(0x10) as u32 & INTERCEPT_RDTSCP != 0,
            legacy && !preemptive
        );
    }
}

#[cfg(test)]
#[test]
fn firmware_reset_preserves_role_controls() {
    #[repr(C, align(4096))]
    struct AlignedVmcb(Vmcb);

    let mut storage = AlignedVmcb(Vmcb::zero());
    let vmcb = &mut storage.0;
    let relevant = INTERCEPT_INTR | INTERCEPT_PAUSE | INTERCEPT_RDTSC;
    for (preemption, asid, expected) in [
        (false, 1, INTERCEPT_PAUSE | INTERCEPT_RDTSC),
        (true, 2, INTERCEPT_INTR),
    ] {
        vmcb.initialize_reset(
            0x1000,
            0x4000,
            0x7000,
            preemption,
            NonZeroU32::new(asid).unwrap(),
        );
        assert_eq!(vmcb.read(0x58) as u32, asid);
        assert_eq!((vmcb.read(0x08) >> 32) as u32 & relevant, expected);
        assert_eq!(vmcb.read(0x10) as u32 & INTERCEPT_RDTSCP != 0, !preemption);
        assert_eq!(vmcb.read(0xb0), 0x7000);
        assert_eq!(vmcb.rip(), RESET_IP);
    }
}
