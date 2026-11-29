#![allow(dead_code, unexpected_cfgs)]

#[path = "../src/svm/tables/firmware_rom.rs"]
mod firmware_rom;
#[path = "../src/memory.rs"]
mod memory;

const PAGE_SIZE: usize = 4096;
