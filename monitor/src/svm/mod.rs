use core::{
    arch::{global_asm, x86_64::__cpuid_count},
    fmt::Write,
    mem::{offset_of, size_of},
    ptr::{addr_of, addr_of_mut},
};

use crate::{linux, serial::Serial};

mod exits;
mod msr;
mod tables;
mod vmcb;
use vmcb::Vmcb;

global_asm!(include_str!("entry.S"));

const PAGE_SIZE: usize = 4096;
const EFER: u32 = 0xc0000080;
const VM_HSAVE_PA: u32 = 0xc0010117;
const SVME: u64 = 1 << 12;

#[repr(C, align(4096))]
struct Aligned<T>(T);

#[repr(C)]
#[derive(Default)]
struct Registers {
    rbx: u64,
    rcx: u64,
    rdx: u64,
    rsi: u64,
    rdi: u64,
    rbp: u64,
    extended: [u64; 8],
}

const _: () = assert!(offset_of!(Registers, extended) == 48 && size_of::<Registers>() == 112);

static mut VMCB: Aligned<Vmcb> = Aligned(Vmcb::zero());
static mut HOST_AUX: Aligned<[u8; PAGE_SIZE]> = Aligned([0; PAGE_SIZE]);
static mut HOST_SAVE: Aligned<[u8; PAGE_SIZE]> = Aligned([0; PAGE_SIZE]);

unsafe extern "C" {
    fn enter_vm(vmcb: u64, host_aux: u64, registers: *mut Registers);
}

pub fn run(entry: u64) -> ! {
    let extended = __cpuid_count(0x80000000, 0).eax;
    assert!(extended >= 0x8000000a, "CPU does not provide SVM");
    assert!(
        __cpuid_count(0x80000001, 0).ecx & (1 << 2) != 0,
        "CPU does not provide SVM"
    );
    assert!(
        __cpuid_count(0x8000000a, 0).edx & 1 != 0,
        "CPU does not provide nested paging"
    );

    // SAFETY: The monitor owns these MSRs and runs on one CPU.
    unsafe {
        msr::write_msr(EFER, msr::read_msr(EFER) | SVME);
        msr::write_msr(VM_HSAVE_PA, addr_of!(HOST_SAVE) as u64);
    }
    let tables = tables::initialize();
    // SAFETY: The statics are page-aligned and exclusively used by the monitor and VMRUN.
    let vmcb = unsafe { &mut *addr_of_mut!(VMCB.0) };
    vmcb.initialize(tables.io, tables.msrs, tables.nested, entry);
    let mut registers = Registers {
        rsi: linux::BOOT_PARAMS as u64,
        ..Default::default()
    };
    let _ = writeln!(Serial, "SILL_GUEST_START");
    loop {
        // SAFETY: VMCB and host save state have fixed, aligned identity-mapped addresses.
        unsafe { enter_vm(vmcb.address(), addr_of!(HOST_AUX) as u64, &mut registers) };
        exits::handle(vmcb, &mut registers);
    }
}
