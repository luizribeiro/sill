#![allow(dead_code, unused_imports)]

#[path = "../src/memory.rs"]
mod memory;
#[path = "shared_trace/runtime.rs"]
mod svm;

#[repr(C, align(4096))]
struct Aligned<T>(T);

mod linux {
    pub const GDT: usize = 0x5000;
    pub const STACK: usize = 0x9000;
    pub type BootWrite = fn(usize, &[u8]) -> Result<(), &'static str>;
}

mod serial {
    pub struct Serial;

    impl core::fmt::Write for Serial {
        fn write_str(&mut self, _: &str) -> core::fmt::Result {
            Ok(())
        }
    }
}
