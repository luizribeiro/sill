#![allow(dead_code)]

use core::num::NonZeroU32;

#[path = "../src/svm/io.rs"]
mod io;
#[path = "../src/svm/smp.rs"]
mod smp;
#[path = "../src/svm/vmcb.rs"]
mod vmcb;

mod linux {
    pub const GDT: usize = 0x5000;
    pub const STACK: usize = 0x9000;
}

use smp::{AP_TRAMPOLINE_VECTOR, AppCpu, Effect, GuestLapic, LAPIC_BASE};
use vmcb::Vmcb;

#[test]
fn invalid_destination_clears_latch_and_only_valid_sipi_starts_ap() {
    let mut lapic = GuestLapic::new();
    let mut bsp = |offset, value| lapic.write(AppCpu::Bsp, LAPIC_BASE + offset, 4, value);
    assert_eq!(bsp(0x310, 1 << 24), Some(Effect::Ignored));
    assert_eq!(bsp(0x300, 0x4680), Some(Effect::Ignored));
    assert_eq!(bsp(0x310, 255 << 24), Some(Effect::Ignored));
    assert_eq!(bsp(0x300, 0xc500), Some(Effect::Ignored));
    assert_eq!(bsp(0x310, 1 << 24), Some(Effect::Ignored));
    assert_eq!(bsp(0x300, 0xc500), Some(Effect::ResetAp));
    assert_eq!(bsp(0x300, 0x4681), Some(Effect::Ignored));
    assert_eq!(
        bsp(0x300, 0x4680),
        Some(Effect::LaunchAp {
            vector: AP_TRAMPOLINE_VECTOR
        })
    );
    assert_eq!(bsp(0x300, 0x4680), Some(Effect::Ignored));
    assert_eq!(lapic.read(AppCpu::Bsp, LAPIC_BASE + 0x300, 4), Some(0x4680));
}

#[test]
fn role_and_word_boundaries_keep_registers_local() {
    let mut lapic = GuestLapic::new();
    assert_eq!(lapic.read(AppCpu::Ap, LAPIC_BASE + 0x20, 4), Some(1 << 24));
    assert_eq!(lapic.read(AppCpu::Bsp, LAPIC_BASE + 0x20, 4), Some(0));
    assert_eq!(lapic.read(AppCpu::Ap, LAPIC_BASE + 0x21, 4), None);
    assert_eq!(lapic.read(AppCpu::Ap, LAPIC_BASE + 0x20, 8), None);
    assert_eq!(lapic.write(AppCpu::Bsp, LAPIC_BASE + 0x20, 4, 123), None);
    assert_eq!(
        lapic.write(AppCpu::Ap, LAPIC_BASE + 0x310, 4, 1 << 24),
        Some(Effect::Ignored)
    );
    assert_eq!(lapic.read(AppCpu::Bsp, LAPIC_BASE + 0x310, 4), Some(0));
    lapic.write(AppCpu::Bsp, LAPIC_BASE + 0x310, 4, 1 << 24);
    lapic.stop();
    assert_eq!(
        lapic.write(AppCpu::Bsp, LAPIC_BASE + 0x300, 4, 0xc500),
        Some(Effect::Ignored)
    );
}

#[test]
fn sipi_resets_to_real_mode_with_the_application_tables() {
    #[repr(align(4096))]
    struct AlignedVmcb(Vmcb);
    let mut storage = AlignedVmcb(Vmcb::zero());
    let ap = &mut storage.0;
    let original_asid = NonZeroU32::new(2).unwrap();
    ap.initialize(0x1000, 0x2000, 0x3000, 0x100000, true, true, original_asid);
    let bytes = unsafe { std::slice::from_raw_parts(ap.address() as *const u8, 4096) };
    assert_eq!(bytes[0x58..0x5c], original_asid.get().to_le_bytes());
    ap.set_rax(93);
    ap.inject_irq(42);
    ap.initialize_ap(0x4000, 0x5000, 0x6000, AP_TRAMPOLINE_VECTOR, false);
    let bytes = unsafe { std::slice::from_raw_parts(ap.address() as *const u8, 4096) };
    let word = |at| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    assert_eq!(word(0x40), 0x4000);
    assert_eq!(word(0x48), 0x5000);
    assert_eq!(word(0x58), u64::from(Vmcb::DEFAULT_ASID.get()));
    assert_eq!(word(0xb0), 0x6000);
    assert_eq!(word(0x410), 0xffff_009b_8000);
    assert_eq!(word(0x418), 0x80000);
    assert_eq!(word(0x4d0), 1 << 12);
    assert_eq!(word(0x558), 0x6000_0010);
    assert_eq!(word(0x570), 2);
    assert_eq!(word(0x60) & (1 << 8), 0);
    assert_eq!(
        (ap.rip(), ap.rsp(), ap.rax(), ap.cr3(), ap.cr4()),
        (0, 0, 0, 0, 0)
    );
}

#[test]
fn firmware_reset_uses_the_hidden_high_cs_base_and_reset_ip() {
    #[repr(align(4096))]
    struct AlignedVmcb(Vmcb);
    let mut storage = AlignedVmcb(Vmcb::zero());
    let vmcb = &mut storage.0;
    vmcb.initialize(0, 0, 0, 0x100000, true, true, Vmcb::DEFAULT_ASID);
    vmcb.set_rax(93);
    vmcb.inject_irq(42);
    vmcb.initialize_reset(0x1000, 0x4000, 0x6000, false, Vmcb::DEFAULT_ASID);
    let bytes = unsafe { std::slice::from_raw_parts(vmcb.address() as *const u8, 4096) };
    let word = |at| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    assert_eq!(
        (word(0x40), word(0x48), word(0xb0)),
        (0x1000, 0x4000, 0x6000)
    );
    assert_eq!(word(0x410), 0xffff_009b_f000);
    assert_eq!(word(0x418), 0xffff_0000);
    assert_eq!(word(0x418) + vmcb.rip(), 0xffff_fff0);
    assert_eq!(word(0x4d0), 1 << 12);
    assert_eq!(word(0x558), 0x6000_0010);
    assert_eq!(word(0x570), 2);
    assert_eq!(word(0x60) & (1 << 8), 0);
    assert_eq!(
        (vmcb.rip(), vmcb.rsp(), vmcb.rax(), vmcb.cr3(), vmcb.cr4()),
        (0xfff0, 0, 0, 0, 0)
    );
}

#[test]
fn linux_svr_is_per_vcpu_and_init_resets_only_ap() {
    let addr = LAPIC_BASE + 0xf0;
    let mut capsule = GuestLapic::new();
    assert!(!capsule.accepts(addr, 4, false));
    assert_eq!(capsule.read(AppCpu::Bsp, addr, 4), None);
    assert_eq!(capsule.write(AppCpu::Bsp, addr, 4, 0x1ff), None);

    let mut linux = GuestLapic::linux();
    assert!(linux.accepts(addr, 4, false));
    assert!(linux.accepts(addr, 4, true));
    assert!(!linux.accepts(addr + 1, 4, false));
    assert!(!linux.accepts(addr, 2, true));
    assert_eq!(linux.read(AppCpu::Bsp, addr, 4), Some(0xff));
    assert_eq!(linux.read(AppCpu::Ap, addr, 4), Some(0xff));
    assert_eq!(
        linux.write(AppCpu::Bsp, addr, 4, 0xffff_01fe),
        Some(Effect::Ignored)
    );
    assert_eq!(linux.read(AppCpu::Bsp, addr, 4), Some(0x1fe));
    assert_eq!(linux.read(AppCpu::Ap, addr, 4), Some(0xff));
    assert_eq!(
        linux.write(AppCpu::Ap, addr, 4, 0x1fd),
        Some(Effect::Ignored)
    );
    linux.write(AppCpu::Bsp, LAPIC_BASE + 0x310, 4, 1 << 24);
    assert_eq!(
        linux.write(AppCpu::Bsp, LAPIC_BASE + 0x300, 4, 0xc500),
        Some(Effect::ResetAp)
    );
    assert_eq!(linux.read(AppCpu::Ap, addr, 4), Some(0xff));
    assert_eq!(linux.read(AppCpu::Bsp, addr, 4), Some(0x1fe));
}

#[test]
fn linux_sipi_starts_once_in_allowed_low_ram() {
    let mut lapic = GuestLapic::linux();
    let mut bsp = |offset, value| lapic.write(AppCpu::Bsp, LAPIC_BASE + offset, 4, value);
    assert_eq!(bsp(0x310, 1 << 24), Some(Effect::Ignored));
    assert_eq!(bsp(0x300, 0xc500), Some(Effect::ResetAp));
    assert_eq!(bsp(0x300, 0x8500), Some(Effect::Ignored));
    assert_eq!(bsp(0x300, 0x0620), Some(Effect::Ignored));
    assert_eq!(bsp(0x300, 0x069f), Some(Effect::Ignored));
    assert_eq!(bsp(0x300, 0x0699), Some(Effect::LaunchAp { vector: 0x99 }));
    assert_eq!(bsp(0x300, 0x0699), Some(Effect::Ignored));
}
