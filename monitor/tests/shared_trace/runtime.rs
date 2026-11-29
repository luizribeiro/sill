#[path = "demand.rs"]
mod demand;
#[path = "../../src/svm/io.rs"]
mod io;
#[path = "../../src/svm/locked_iopm.rs"]
mod locked_iopm;
#[path = "../../src/svm/pata.rs"]
mod pata;
#[path = "replay.rs"]
mod replay;
#[path = "../../src/svm/tables.rs"]
mod tables;
#[path = "../../src/svm/vmcb.rs"]
mod vmcb;
#[path = "witness.rs"]
mod witness;

use crate::Aligned;
use vmcb::Vmcb;

const PAGE_SIZE: usize = 4096;

mod platform {
    pub fn is_qemu_tcg() -> bool {
        true
    }
}

mod exits {
    pub enum GuestExit {
        BackingLimit,
    }
}

fn exit_code(event: &str) -> u64 {
    match event {
        "Cpuid" | "RetryCpuid" => 0x72,
        "Hlt" => 0x78,
        "Interrupt" => 0x60,
        "NestedFault" => 0x400,
        "Shutdown" => 0x7f,
        "NoEntry" => u64::MAX,
        _ => unreachable!(),
    }
}
