use core::{
    arch::{asm, global_asm, x86_64::__cpuid_count},
    ptr::write_volatile,
    sync::atomic::{AtomicU32, Ordering},
};

use super::{clock, msr, platform};

const LAPIC_BASE: usize = 0xfee0_0000;
const LAPIC_BASE_MSR: u32 = 0x1b;
const PAT_MSR: u32 = 0x277;
const VECTOR: usize = 0xef;
const SPURIOUS: usize = 0xff;
const INITIAL_COUNT: usize = 0x380;
const QUANTUM_COUNT: u32 = 1_000_000;
const INTR_EXIT: u64 = 0x60;
const ACK_LIMIT: usize = 10_000;

#[unsafe(no_mangle)]
static QUANTUM_ACKS: AtomicU32 = AtomicU32::new(0);
mod idt;

global_asm!(include_str!("quantum/irq.S"));

unsafe extern "C" {
    fn map_quantum_apic();
    fn quantum_interrupt();
    fn quantum_spurious();
    fn quantum_unhandled();
}

fn write_apic(offset: usize, value: u32) {
    // SAFETY: Initialization maps this supervisor-only APIC page before use.
    unsafe { write_volatile((LAPIC_BASE + offset) as *mut u32, value) };
}

pub(super) struct Quantum {
    before: u32,
}

impl Quantum {
    pub(super) fn initialize() -> Self {
        assert!(platform::is_qemu_tcg(), "sill.preempt requires QEMU TCG");
        Self::configure()
    }

    pub(super) fn initialize_nested_kvm(tsc_khz: u64) -> Self {
        // SAFETY: Boot admission checked MSR and PAT support.
        let pat = unsafe { msr::read_msr(PAT_MSR) };
        assert_eq!(
            (pat >> 24) & 0xff,
            0,
            "host APIC mapping requires UC PAT entry 3"
        );
        let quantum = Self::configure();
        quantum.verify_local_delivery(tsc_khz);
        quantum
    }

    fn configure() -> Self {
        assert!(
            __cpuid_count(1, 0).edx & (1 << 9) != 0,
            "sill.preempt requires a local APIC"
        );
        // SAFETY: The admitted PC supplies an xAPIC MSR. Verify its mode and fixed base before mapping it.
        let apic = unsafe { msr::read_msr(LAPIC_BASE_MSR) };
        assert_eq!(apic & !0x100, LAPIC_BASE as u64 | (1 << 11));
        unsafe { map_quantum_apic() };
        // SAFETY: Guest scheduling has not begun and monitor IF is still clear.
        unsafe {
            idt::install(
                VECTOR,
                quantum_interrupt,
                quantum_spurious,
                quantum_unhandled,
            );
            asm!("out dx, al", in("dx") 0x21u16, in("al") 0xffu8, options(nostack));
            asm!("out dx, al", in("dx") 0xa1u16, in("al") 0xffu8, options(nostack));
        }
        write_apic(INITIAL_COUNT, 0);
        for offset in [0x330, 0x340, 0x350, 0x360, 0x370] {
            write_apic(offset, 1 << 16);
        }
        write_apic(0xf0, 0x100 | SPURIOUS as u32);
        write_apic(0x80, 0);
        write_apic(0x320, VECTOR as u32);
        write_apic(0x3e0, 0x3);
        Self { before: 0 }
    }

    fn verify_local_delivery(&self, tsc_khz: u64) {
        let before = QUANTUM_ACKS.load(Ordering::Relaxed);
        let start = clock::timestamp();
        let deadline_ticks = tsc_khz.checked_mul(250).expect("valid preflight TSC");
        write_apic(INITIAL_COUNT, QUANTUM_COUNT);
        // SAFETY: The host IDT and timer vector are installed and no guest is running.
        unsafe { asm!("stgi", "sti", "nop", options(nostack)) };
        for _ in 0..20_000_000 {
            if QUANTUM_ACKS.load(Ordering::Relaxed) != before
                || clock::timestamp().wrapping_sub(start) >= deadline_ticks
            {
                break;
            }
            core::hint::spin_loop();
        }
        unsafe { asm!("cli", options(nostack)) };
        write_apic(INITIAL_COUNT, 0);
        assert_ne!(
            QUANTUM_ACKS.load(Ordering::Relaxed),
            before,
            "host APIC timer did not fire"
        );
    }

    pub(super) fn arm(&mut self) {
        self.before = QUANTUM_ACKS.load(Ordering::Relaxed);
        write_apic(INITIAL_COUNT, QUANTUM_COUNT);
        // SAFETY: GIF prevents host delivery during VM entry while host IF remains set for SVM.
        unsafe { asm!("clgi", "sti", "nop", options(nostack)) };
    }

    pub(super) fn finish(&self, exit_code: u64) -> bool {
        write_apic(INITIAL_COUNT, 0);
        // SAFETY: The VM entry wrapper and scheduler have finished the state save.
        unsafe { asm!("stgi", "nop", options(nostack)) };
        let exited_for_timer = exit_code == INTR_EXIT;
        let acknowledged = !exited_for_timer
            || (0..ACK_LIMIT).any(|_| {
                core::hint::spin_loop();
                QUANTUM_ACKS.load(Ordering::Relaxed) != self.before
            });
        unsafe { asm!("cli", options(nostack)) };
        assert!(acknowledged, "unacknowledged host timer interrupt");
        exited_for_timer
    }

    pub(super) fn wait_idle(&self) {
        let before = QUANTUM_ACKS.load(Ordering::Relaxed);
        write_apic(INITIAL_COUNT, QUANTUM_COUNT);
        while QUANTUM_ACKS.load(Ordering::Relaxed) == before {
            // SAFETY: No guest is running and the initialized LAPIC owns the wake IRQ.
            unsafe { asm!("stgi", "sti", "hlt", "cli", options(nostack)) };
        }
        write_apic(INITIAL_COUNT, 0);
    }
}
