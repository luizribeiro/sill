pub const GUEST_BASE: usize = 128 * 1024 * 1024;
pub const GUEST_SIZE: usize = 256 * 1024 * 1024;
pub const GUEST_END: usize = GUEST_BASE + GUEST_SIZE;

pub const HUGE_PAGE_SIZE: usize = 2 * 1024 * 1024;

const PAGE_PRESENT: u64 = 1 << 0;
const PAGE_WRITABLE: u64 = 1 << 1;
const PAGE_USER: u64 = 1 << 2;
const PAGE_HUGE: u64 = 1 << 7;

pub fn guest_page_directory() -> [u64; 512] {
    let mut entries = [0; 512];
    let flags = PAGE_PRESENT | PAGE_WRITABLE | PAGE_USER | PAGE_HUGE;
    for (index, entry) in entries[..GUEST_SIZE / HUGE_PAGE_SIZE]
        .iter_mut()
        .enumerate()
    {
        *entry = (GUEST_BASE + index * HUGE_PAGE_SIZE) as u64 | flags;
    }
    entries
}
