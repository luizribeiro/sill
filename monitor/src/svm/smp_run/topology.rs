use super::super::{Registers as GuestRegisters, Vmcb, smp::AppCpu};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Registers {
    pub eax: u32,
    pub ebx: u32,
    pub ecx: u32,
    pub edx: u32,
}

/// Returns only leaves owned by the topology fixture.
pub fn leaf(cpu: AppCpu, function: u32, subleaf: u32, mut base: Registers) -> Option<Registers> {
    let id = cpu.index() as u32;
    match function {
        1 => {
            base.ebx = (base.ebx & 0xffff) | (2 << 16) | (id << 24);
            base.ecx &= !((1 << 5) | (1 << 21) | (1 << 24) | (1 << 31));
            base.edx |= (1 << 9) | (1 << 28);
        }
        0xb | 0x1f => {
            let (shift, threads, kind) = match subleaf {
                0 => (0, 1, 1),
                1 => (1, 2, 2),
                _ => (0, 0, 0),
            };
            base = Registers {
                eax: shift,
                ebx: threads,
                ecx: (kind << 8) | (subleaf & 0xff),
                edx: id,
            };
        }
        0x80000001 => base.ecx &= !((1 << 2) | (1 << 21)),
        // Both vCPUs use the same continuous TCG clock on the monitor CPU.
        0x80000007 => base.edx |= 1 << 8,
        0x80000008 => base.ecx = (base.ecx & !0x0000f0ff) | (1 << 12) | 1,
        _ => return None,
    }
    Some(base)
}

pub(super) fn handle(cpu: AppCpu, vmcb: &mut Vmcb, regs: &mut GuestRegisters) -> bool {
    let request = vmcb.rax() as u32;
    if vmcb.exit_code() == 0x7c && regs.rcx as u32 == 0x1b {
        if vmcb.exit_info1() == 0 {
            vmcb.set_rax(0xfee0_0800 | if cpu == AppCpu::Bsp { 0x100 } else { 0 });
            regs.rdx = 0;
        }
        vmcb.advance(2);
        return true;
    }
    if vmcb.exit_code() != 0x72 {
        return false;
    }
    let host = core::arch::x86_64::__cpuid_count(request, regs.rcx as u32);
    let base = Registers {
        eax: host.eax,
        ebx: host.ebx,
        ecx: host.ecx,
        edx: host.edx,
    };
    let value = leaf(cpu, request, regs.rcx as u32, base).unwrap_or(base);
    vmcb.set_rax(u64::from(value.eax));
    regs.rbx = u64::from(value.ebx);
    regs.rcx = u64::from(value.ecx);
    regs.rdx = u64::from(value.edx);
    vmcb.advance(2);
    true
}
