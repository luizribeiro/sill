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

impl Vmcb {
    pub fn initialize(
        &mut self,
        io: u64,
        msrs: u64,
        nested: u64,
        entry: u64,
        virtual_legacy: bool,
        preemption: bool,
    ) {
        let cooperative_tsc = virtual_legacy && !preemption;
        self.write(
            0x0c,
            INTERCEPT_CPUID
                | INTERCEPT_HLT
                | INTERCEPT_INVLPGA
                | INTERCEPT_IOIO
                | INTERCEPT_MSR
                | INTERCEPT_SHUTDOWN
                | if preemption { INTERCEPT_INTR } else { 0 }
                | if virtual_legacy { INTERCEPT_PAUSE } else { 0 }
                | if cooperative_tsc { INTERCEPT_RDTSC } else { 0 },
        );
        self.write(
            0x10,
            INTERCEPT_SVM | if cooperative_tsc { INTERCEPT_RDTSCP } else { 0 },
        );
        self.write(0x40, io);
        self.write(0x48, msrs);
        self.write(0x58, 1u32);
        if virtual_legacy {
            self.write(0x60, 1u32 << 24);
        }
        self.write(0x90, 1u64);
        self.write(0xb0, nested);

        self.segment(0x00, 24, 0xc93, u32::MAX, 0);
        self.segment(0x10, 16, 0xc9b, u32::MAX, 0);
        self.segment(0x20, 24, 0xc93, u32::MAX, 0);
        self.segment(0x30, 24, 0xc93, u32::MAX, 0);
        self.segment(0x40, 24, 0xc93, u32::MAX, 0);
        self.segment(0x50, 24, 0xc93, u32::MAX, 0);
        self.segment(0x60, 0, 0, 31, linux::GDT as u64);
        self.segment(0x90, 0, 0x8b, 0x67, 0);
        self.write(STATE + 0xd0, 1u64 << 12);
        self.write(STATE + 0x148, 0u64);
        self.write(STATE + 0x158, 0x11u64);
        self.write(STATE + 0x160, 0x400u64);
        self.write(STATE + 0x168, 0xffff0ff0u64);
        self.write(STATE + 0x170, 2u64);
        self.write(STATE + 0x1d8, linux::STACK as u64);
        self.write(STATE + 0x268, 0x0007040600070406u64);
        self.set_rip(entry);
    }

    fn segment(&mut self, offset: usize, selector: u16, flags: u16, limit: u32, base: u64) {
        let offset = STATE + offset;
        self.write(offset, selector);
        self.write(offset + 2, flags);
        self.write(offset + 4, limit);
        self.write(offset + 8, base);
    }
}
