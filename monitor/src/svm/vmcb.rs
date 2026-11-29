use core::ptr::{read_volatile, write_volatile};

use super::io::IoExit;

#[path = "vmcb/setup.rs"]
mod setup;

const STATE: usize = 0x400;
const EXIT_CODE: usize = 0x70;
const EXIT_INFO1: usize = 0x78;
const EXIT_INFO2: usize = 0x80;
const TLB_CONTROL: usize = 0x5c;
const INTERRUPT_STATE: usize = 0x68;
const INTERRUPT_CONTROL: usize = 0x60;
const INTERRUPT_VECTOR: usize = 0x64;
const V_IRQ: u32 = 1 << 8;
const V_IGNORE_TPR: u32 = 1 << 20;
const CS: usize = STATE + 0x10;
const EFER: usize = STATE + 0xd0;
const RFLAGS: usize = STATE + 0x170;
const RIP: usize = STATE + 0x178;
const CR4: usize = STATE + 0x148;
const CR3: usize = STATE + 0x150;
const RSP: usize = STATE + 0x1d8;
const RAX: usize = STATE + 0x1f8;

pub struct Vmcb([u8; 4096]);

impl Vmcb {
    pub const fn zero() -> Self {
        Self([0; 4096])
    }

    pub fn address(&self) -> u64 {
        self.0.as_ptr() as u64
    }

    pub fn exit_code(&self) -> u64 {
        self.read(EXIT_CODE)
    }
    pub fn exit_info1(&self) -> u64 {
        self.read(EXIT_INFO1)
    }
    pub fn exit_info2(&self) -> u64 {
        self.read(EXIT_INFO2)
    }
    pub fn rip(&self) -> u64 {
        self.read(RIP)
    }
    pub fn rax(&self) -> u64 {
        self.read(RAX)
    }
    pub fn set_rip(&mut self, value: u64) {
        self.write(RIP, value)
    }
    pub fn set_rax(&mut self, value: u64) {
        self.write(RAX, value)
    }

    pub fn advance(&mut self, length: u64) {
        self.set_rip(self.rip().wrapping_add(length));
    }

    pub fn finish_io(&mut self, io: IoExit, value: u32) {
        if io.input {
            self.set_rax(io.input_register(self.rax(), value));
        }
        self.set_rip(self.exit_info2());
    }

    pub fn cr4(&self) -> u64 {
        self.read(CR4)
    }
    pub fn cr3(&self) -> u64 {
        self.read(CR3)
    }

    pub(super) fn is_long64(&self) -> bool {
        self.read(EFER) & (1 << 10) != 0 && self.read(CS) & (1 << (16 + 9)) != 0
    }

    pub(super) fn nx_enabled(&self) -> bool {
        self.read(EFER) & (1 << 11) != 0
    }

    pub(super) fn cpl(&self) -> u8 {
        (self.read(STATE + 0xc8) >> 24) as u8
    }

    pub(super) fn direction_flag(&self) -> bool {
        self.read(RFLAGS) & (1 << 10) != 0
    }
    pub fn rsp(&self) -> u64 {
        self.read(RSP)
    }
    pub fn set_rsp(&mut self, value: u64) {
        self.write(RSP, value);
    }

    pub fn flush_tlb(&mut self) {
        self.write(TLB_CONTROL, 1u8);
    }

    pub(super) fn request_revocation_flush(&mut self) {
        self.write(EXIT_CODE, u64::MAX);
        self.flush_tlb();
    }

    pub fn resume_hlt(&mut self) {
        self.advance(1);
        self.write(INTERRUPT_STATE, self.read(INTERRUPT_STATE) as u32 & !1);
    }

    pub fn can_inject_irq(&self) -> bool {
        self.read(RFLAGS) & (1 << 9) != 0
            && self.read(INTERRUPT_STATE) & 1 == 0
            && self.read(INTERRUPT_CONTROL) as u32 & V_IRQ == 0
    }

    pub fn inject_irq(&mut self, vector: u8) {
        // User-mode IRQ entry under TCG needs the guest's normal interrupt path.
        let control = self.read(INTERRUPT_CONTROL) as u32;
        self.write(INTERRUPT_VECTOR, u32::from(vector));
        self.write(INTERRUPT_CONTROL, control | V_IRQ | V_IGNORE_TPR);
    }

    fn read(&self, offset: usize) -> u64 {
        // SAFETY: Used only with naturally aligned u64 fields in the page-aligned VMCB.
        unsafe { read_volatile(self.0.as_ptr().add(offset).cast()) }
    }

    fn write<T>(&mut self, offset: usize, value: T) {
        // SAFETY: Callers use the documented VMCB field widths and natural alignments.
        unsafe { write_volatile(self.0.as_mut_ptr().add(offset).cast(), value) }
    }
}

#[cfg(test)]
#[test]
fn requires_lma_and_the_saved_cs_long_bit_for_64_bit_code() {
    #[repr(C, align(4096))]
    struct AlignedVmcb(Vmcb);

    let mut storage = AlignedVmcb(Vmcb::zero());
    let vmcb = &mut storage.0;
    assert!(!vmcb.is_long64());
    vmcb.write(EFER, 1u64 << 10);
    assert!(!vmcb.is_long64());
    vmcb.write(CS + 2, 1u16 << 9);
    assert!(vmcb.is_long64());
    vmcb.write(EFER, 1u64 << 8);
    assert!(!vmcb.is_long64());
}

#[cfg(test)]
#[test]
fn reads_saved_privilege_direction_and_execute_disable_fields() {
    #[repr(C, align(4096))]
    struct AlignedVmcb(Vmcb);

    let mut storage = AlignedVmcb(Vmcb::zero());
    let vmcb = &mut storage.0;
    assert_eq!(vmcb.cpl(), 0);
    assert!(!vmcb.direction_flag());
    assert!(!vmcb.nx_enabled());
    vmcb.write(STATE + 0xcb, 3u8);
    vmcb.write(RFLAGS, 1u64 << 10);
    vmcb.write(EFER, 1u64 << 11);
    assert_eq!(vmcb.cpl(), 3);
    assert!(vmcb.direction_flag());
    assert!(vmcb.nx_enabled());
}
