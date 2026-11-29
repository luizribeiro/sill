#![allow(dead_code)]

#[path = "../src/svm/console_output.rs"]
mod console_output;
#[path = "../src/svm/demand/eager_retirement.rs"]
mod eager_retirement;
#[path = "../src/svm/demand/revocation.rs"]
mod revocation;

#[path = "../src/svm/firmware_apic/base.rs"]
mod firmware_apic_base;
#[path = "../src/svm/firmware_apic/cpuid.rs"]
mod firmware_cpuid;
#[path = "../src/svm/firmware_pci.rs"]
mod firmware_pci;
#[path = "../src/svm/firmware_role.rs"]
mod firmware_role;
#[path = "../src/svm/io.rs"]
mod io;
#[path = "../src/svm/lifecycle/mod.rs"]
mod lifecycle;
#[path = "../src/svm/exits/cpuid.rs"]
mod linux_cpuid;
#[path = "../src/svm/locked_iopm.rs"]
mod locked_iopm;
#[path = "../src/memory.rs"]
mod memory;
#[path = "../src/svm/mmio_decode.rs"]
mod mmio_decode;
#[path = "../src/svm/paging.rs"]
mod paging;
#[path = "../src/svm/pata.rs"]
mod pata;
#[path = "../src/svm/pic/mod.rs"]
mod pic;
#[path = "../src/svm/legacy/rtc.rs"]
mod rtc;
#[path = "../src/serial.rs"]
mod serial;
#[path = "../src/svm/stats.rs"]
mod stats;
#[path = "../src/svm/storage_admission.rs"]
mod storage_admission;
#[path = "../src/svm/storage/startup.rs"]
mod storage_startup;
#[path = "../src/svm/tables.rs"]
mod tables;
#[path = "../src/svm/turns.rs"]
mod turns;
#[path = "../src/svm/upstream/mod.rs"]
mod upstream;

#[path = "../src/svm/quantum/idt.rs"]
mod host_idt;
#[path = "../src/svm/platform.rs"]
mod platform;

mod storage {
    pub(super) use super::storage_startup::State as StartupState;
}

const PAGE_SIZE: usize = 4096;

#[repr(C, align(4096))]
struct Aligned<T>(T);
