use core::arch::x86_64::__cpuid_count;

use super::{Registers, Vmcb, io::IoExit};

#[path = "exits/cpuid.rs"]
mod cpuid;

const SHUTDOWN: u64 = 0x7f;

#[derive(Debug)]
pub(super) enum GuestExit {
    Shutdown,
    BackingLimit,
    UnsupportedIo,
    Unhandled,
}

pub(super) fn handle(vmcb: &mut Vmcb, registers: &mut Registers) -> Result<(), GuestExit> {
    match vmcb.exit_code() {
        0x72 => emulate_cpuid(vmcb, registers),
        0x78 => vmcb.advance(1),
        0x7b => emulate_io(vmcb)?,
        0x7c => emulate_msr(vmcb, registers),
        SHUTDOWN => return Err(GuestExit::Shutdown),
        _ => return Err(GuestExit::Unhandled),
    }
    Ok(())
}

fn emulate_cpuid(vmcb: &mut Vmcb, registers: &mut Registers) {
    let leaf = vmcb.rax() as u32;
    let subleaf = registers.rcx as u32;
    let result = cpuid::linux_leaf(leaf, subleaf, __cpuid_count(leaf, subleaf), vmcb.cr4());
    vmcb.set_rax(u64::from(result.eax));
    registers.rbx = u64::from(result.ebx);
    registers.rcx = u64::from(result.ecx);
    registers.rdx = u64::from(result.edx);
    vmcb.advance(2);
}

fn emulate_io(vmcb: &mut Vmcb) -> Result<(), GuestExit> {
    let io = IoExit::decode(vmcb.exit_info1()).ok_or(GuestExit::UnsupportedIo)?;
    vmcb.finish_io(io, u32::MAX);
    Ok(())
}

fn emulate_msr(vmcb: &mut Vmcb, registers: &mut Registers) {
    if vmcb.exit_info1() == 0 {
        vmcb.set_rax(0);
        registers.rdx = 0;
    }
    vmcb.advance(2);
}
