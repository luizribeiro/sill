use super::{Registers, Vmcb};

impl Registers {
    fn mapped(&mut self, register: u8) -> &mut u64 {
        match register {
            1 => &mut self.rcx,
            2 => &mut self.rdx,
            3 => &mut self.rbx,
            5 => &mut self.rbp,
            6 => &mut self.rsi,
            7 => &mut self.rdi,
            8..=15 => &mut self.extended[usize::from(register - 8)],
            _ => unreachable!("register is stored in the VMCB"),
        }
    }

    pub fn read(&mut self, vmcb: &Vmcb, register: u8) -> u64 {
        match register {
            0 => vmcb.rax(),
            4 => vmcb.rsp(),
            _ => *self.mapped(register),
        }
    }

    pub fn write(&mut self, vmcb: &mut Vmcb, register: u8, value: u64) {
        match register {
            0 => vmcb.set_rax(value),
            4 => vmcb.set_rsp(value),
            _ => *self.mapped(register) = value,
        }
    }
}
