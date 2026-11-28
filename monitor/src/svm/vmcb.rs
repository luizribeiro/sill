use core::ptr::{read_volatile, write_volatile};

mod setup;

const STATE: usize = 0x400;
const EXIT_CODE: usize = 0x70;
const EXIT_INFO1: usize = 0x78;
const EXIT_INFO2: usize = 0x80;
const RIP: usize = STATE + 0x178;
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

    fn read(&self, offset: usize) -> u64 {
        // SAFETY: Used only with naturally aligned u64 fields in the page-aligned VMCB.
        unsafe { read_volatile(self.0.as_ptr().add(offset).cast()) }
    }

    fn write<T>(&mut self, offset: usize, value: T) {
        // SAFETY: Callers use the documented VMCB field widths and natural alignments.
        unsafe { write_volatile(self.0.as_mut_ptr().add(offset).cast(), value) }
    }
}
