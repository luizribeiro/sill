#[path = "multiboot2/memory_map.rs"]
mod memory_map;

#[derive(Debug, Eq, PartialEq)]
enum Error {
    MemoryMap,
}

fn read_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().unwrap())
}
