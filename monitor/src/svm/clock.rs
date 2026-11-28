use core::arch::{asm, x86_64::_rdtsc};

use super::{Registers, Vmcb};

const PIT_HZ: u64 = 1_193_182;
const SAMPLE_COUNTDOWN: u16 = 11_932;
const SPEAKER: u16 = 0x61;

pub fn calibrate_tsc_khz() -> u64 {
    let speaker = input(SPEAKER);
    output(SPEAKER, speaker & !3);
    output(0x43, 0xb0);
    let [low, high] = SAMPLE_COUNTDOWN.to_le_bytes();
    output(0x42, low);
    output(0x42, high);

    let start = timestamp();
    output(SPEAKER, (speaker & !2) | 1);
    let mut completed = false;
    for _ in 0..1_000_000 {
        if input(SPEAKER) & 0x20 != 0 {
            completed = true;
            break;
        }
    }
    let elapsed = timestamp().wrapping_sub(start);
    output(SPEAKER, speaker);
    assert!(completed, "PIT calibration timed out");
    let khz = elapsed * PIT_HZ / u64::from(SAMPLE_COUNTDOWN) / 1000;
    assert!(khz > 0, "PIT calibration returned a zero TSC rate");
    khz
}

pub fn timestamp() -> u64 {
    // SAFETY: The SVM target CPU provides the TSC.
    unsafe { _rdtsc() }
}

pub(super) fn emulate_tsc(vmcb: &mut Vmcb, registers: &mut Registers) {
    let value = timestamp();
    vmcb.set_rax(u64::from(value as u32));
    registers.rdx = value >> 32;
    if vmcb.exit_code() == 0x87 {
        registers.rcx = 0;
        vmcb.advance(3);
    } else {
        vmcb.advance(2);
    }
}

fn input(port: u16) -> u8 {
    let value: u8;
    // SAFETY: The monitor owns PIT channel two before either guest runs.
    unsafe { asm!("in al, dx", in("dx") port, out("al") value, options(nomem, nostack)) };
    value
}

fn output(port: u16, value: u8) {
    // SAFETY: The monitor owns PIT channel two before either guest runs.
    unsafe { asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack)) };
}
