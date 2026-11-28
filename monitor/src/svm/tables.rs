use core::ptr::{addr_of, addr_of_mut, write_volatile};

use crate::memory;

use super::{Aligned, PAGE_SIZE};

const DEVICE_PORTS: &[(u16, u16)] = &[
    (0x20, 0x21),
    (0x40, 0x43),
    (0x61, 0x61),
    (0x70, 0x71),
    (0x80, 0x80),
    (0xa0, 0xa1),
    (0x3f8, 0x3ff),
];
const GUEST_MSRS: &[u32] = &[
    0x174, 0x175, 0x176, 0x277, 0xc0000080, 0xc0000081, 0xc0000082, 0xc0000083, 0xc0000084,
    0xc0000100, 0xc0000101, 0xc0000102,
];

static mut IOPM: Aligned<[u8; 3 * PAGE_SIZE]> = Aligned([0; 3 * PAGE_SIZE]);
static mut MSRPM: Aligned<[u8; 2 * PAGE_SIZE]> = Aligned([0; 2 * PAGE_SIZE]);
static mut NPT_ROOT: Aligned<[u64; 512]> = Aligned([0; 512]);
static mut NPT_PDPT: Aligned<[u64; 512]> = Aligned([0; 512]);
static mut NPT_PD: Aligned<[u64; 512]> = Aligned([0; 512]);

pub struct TableAddresses {
    pub io: u64,
    pub msrs: u64,
    pub nested: u64,
}

pub fn initialize() -> TableAddresses {
    // SAFETY: These statics belong to the monitor's single CPU before the guest starts.
    unsafe {
        let io = &mut *addr_of_mut!(IOPM.0);
        io.fill(0xff);
        for &(first, last) in DEVICE_PORTS {
            for port in usize::from(first)..=usize::from(last) {
                io[port / 8] &= !(1 << (port % 8));
            }
        }

        let msrs = &mut *addr_of_mut!(MSRPM.0);
        msrs.fill(0xff);
        for &msr in GUEST_MSRS {
            let bit = match msr {
                0..=0x1fff => msr * 2,
                0xc0000000..=0xc0001fff => 0x4000 + (msr - 0xc0000000) * 2,
                _ => panic!("unsupported guest MSR {msr:#x}"),
            } as usize;
            msrs[bit / 8] &= !(3 << (bit % 8));
        }

        write_volatile(addr_of_mut!(NPT_ROOT.0[0]), addr_of!(NPT_PDPT) as u64 | 7);
        write_volatile(addr_of_mut!(NPT_PDPT.0[0]), addr_of!(NPT_PD) as u64 | 7);
        let map = &mut *addr_of_mut!(NPT_PD.0);
        *map = memory::guest_page_directory();
    }
    TableAddresses {
        io: addr_of!(IOPM) as u64,
        msrs: addr_of!(MSRPM) as u64,
        nested: addr_of!(NPT_ROOT) as u64,
    }
}
