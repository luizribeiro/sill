use core::arch::x86_64::__cpuid_count;

use super::{Registers, Vmcb, io::IoExit};

pub fn handle(vmcb: &mut Vmcb, registers: &mut Registers) {
    match vmcb.exit_code() {
        0x72 => emulate_cpuid(vmcb, registers),
        0x78 => vmcb.advance(1),
        0x7b => emulate_io(vmcb),
        0x7c => emulate_msr(vmcb, registers),
        code => panic!(
            "guest exit {code:#x} at {:#x}, info {:#x}, {:#x}",
            vmcb.rip(),
            vmcb.exit_info1(),
            vmcb.exit_info2()
        ),
    }
}

fn emulate_cpuid(vmcb: &mut Vmcb, registers: &mut Registers) {
    let leaf = vmcb.rax() as u32;
    let mut result = __cpuid_count(leaf, registers.rcx as u32);
    match leaf {
        1 => {
            result.ecx &= !((1 << 5) | (1 << 21) | (1 << 31));
            result.edx &= !(1 << 9);
        }
        0x80000001 => result.ecx &= !(1 << 2),
        _ => {}
    }
    vmcb.set_rax(u64::from(result.eax));
    registers.rbx = u64::from(result.ebx);
    registers.rcx = u64::from(result.ecx);
    registers.rdx = u64::from(result.edx);
    vmcb.advance(2);
}

fn emulate_io(vmcb: &mut Vmcb) {
    let info = vmcb.exit_info1();
    let io = IoExit::decode(info)
        .unwrap_or_else(|| panic!("unsupported guest I/O at {:#x}", info >> 16));
    vmcb.finish_io(io, u32::MAX);
}

fn emulate_msr(vmcb: &mut Vmcb, registers: &mut Registers) {
    if vmcb.exit_info1() == 0 {
        vmcb.set_rax(0);
        registers.rdx = 0;
    }
    vmcb.advance(2);
}
