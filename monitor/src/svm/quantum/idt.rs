use core::{arch::asm, ptr::addr_of_mut};

static mut IDT: [u128; 256] = [0; 256];

#[repr(C, packed)]
struct IdtPointer {
    limit: u16,
    base: u64,
}

fn interrupt_gate(address: u64) -> u128 {
    let address = u128::from(address);
    (address & 0xffff) | (8 << 16) | (0x8e00 << 32) | ((address & !0xffff) << 32)
}

/// The caller must own the single monitor CPU and keep interrupts disabled.
pub(super) unsafe fn install(
    timer_vector: usize,
    timer: unsafe extern "C" fn(),
    spurious: unsafe extern "C" fn(),
    unhandled: unsafe extern "C" fn(),
) {
    // SAFETY: The monitor exclusively owns this table with IF clear.
    unsafe {
        let idt = &mut *addr_of_mut!(IDT);
        idt.fill(interrupt_gate(unhandled as usize as u64));
        idt[timer_vector] = interrupt_gate(timer as usize as u64);
        idt[255] = interrupt_gate(spurious as usize as u64);
        let pointer = IdtPointer {
            limit: (size_of::<[u128; 256]>() - 1) as u16,
            base: idt.as_ptr() as u64,
        };
        asm!("lidt [{}]", in(reg) &pointer, options(readonly, nostack, preserves_flags));
    }
}

#[cfg(test)]
#[test]
fn encodes_a_present_ring_zero_interrupt_gate() {
    let gate = interrupt_gate(0x1234_5678_9abc_def0);
    assert_eq!(
        gate.to_le_bytes(),
        [
            0xf0, 0xde, 8, 0, 0, 0x8e, 0xbc, 0x9a, 0x78, 0x56, 0x34, 0x12, 0, 0, 0, 0,
        ]
    );
}
