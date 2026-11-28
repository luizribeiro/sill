mod errors;
mod geometry;
mod io;
mod lifecycle;
mod scatter;

use super::super::block_request::{HEADER_SIZE, SECTOR_SIZE};
use super::{Block, FLUSH_FEATURE, LIMIT_FEATURES, SEGMENT_SIZE};

const DESCRIPTOR: usize = 0x100;
const AVAIL: usize = 0x200;
const USED: usize = 0x300;
const HEADER: usize = 0x1000;
const DATA: usize = 0x2000;
const STATUS: usize = 0x7000;
const RAM_SIZE: usize = 0x8000;
const BOUNCE: usize = 2 * SEGMENT_SIZE;

struct Guest {
    block: Block<BOUNCE>,
    ram: Vec<u8>,
}

impl Guest {
    fn new(capacity: u64, flush: bool) -> Self {
        let mut guest = Self {
            block: Block::new(capacity),
            ram: vec![0; RAM_SIZE],
        };
        guest.initialize(flush);
        guest
    }

    fn initialize(&mut self, flush: bool) {
        self.block.write(0x070, 3);
        self.block.write(0x024, 1);
        self.block.write(0x020, 1);
        self.block.write(0x024, 0);
        let features = LIMIT_FEATURES | if flush { FLUSH_FEATURE } else { 0 };
        self.block.write(0x020, features as u32);
        self.block.write(0x070, 11);
        self.block.write(0x038, 8);
        self.block.write(0x080, DESCRIPTOR as u32);
        self.block.write(0x090, AVAIL as u32);
        self.block.write(0x0a0, USED as u32);
        self.block.write(0x044, 1);
        self.block.write(0x070, 15);
        assert_eq!(self.block.read(0x070), 15);
    }

    fn header(&mut self, command: u32, sector: u64) {
        self.ram[HEADER..HEADER + 4].copy_from_slice(&command.to_le_bytes());
        self.ram[HEADER + 8..HEADER + 16].copy_from_slice(&sector.to_le_bytes());
    }

    fn descriptor(&mut self, index: u16, at: usize, len: usize, write: bool, next: Option<u16>) {
        let offset = DESCRIPTOR + usize::from(index) * 16;
        let flags = (u16::from(write) << 1) | u16::from(next.is_some());
        self.ram[offset..offset + 8].copy_from_slice(&(at as u64).to_le_bytes());
        self.ram[offset + 8..offset + 12].copy_from_slice(&(len as u32).to_le_bytes());
        self.ram[offset + 12..offset + 14].copy_from_slice(&flags.to_le_bytes());
        self.ram[offset + 14..offset + 16].copy_from_slice(&next.unwrap_or(0).to_le_bytes());
    }

    fn publish(&mut self, head: u16) {
        let available = u16::from_le_bytes(self.ram[AVAIL + 2..AVAIL + 4].try_into().unwrap());
        let entry = AVAIL + 4 + usize::from(available % 8) * 2;
        self.ram[entry..entry + 2].copy_from_slice(&head.to_le_bytes());
        self.ram[AVAIL + 2..AVAIL + 4].copy_from_slice(&available.wrapping_add(1).to_le_bytes());
    }

    fn request(&mut self, command: u32, sector: u64, data: Option<(usize, bool)>) {
        self.header(command, sector);
        self.descriptor(0, HEADER, HEADER_SIZE, false, Some(1));
        let status = if let Some((len, writable)) = data {
            self.descriptor(1, DATA, len, writable, Some(2));
            2
        } else {
            1
        };
        self.ram[STATUS] = 0xff;
        self.descriptor(status, STATUS, 1, true, None);
        self.publish(0);
    }

    fn used(&self, entry: usize) -> (u16, u32, u32) {
        let offset = USED + 4 + entry * 8;
        (
            u16::from_le_bytes(self.ram[USED + 2..USED + 4].try_into().unwrap()),
            u32::from_le_bytes(self.ram[offset..offset + 4].try_into().unwrap()),
            u32::from_le_bytes(self.ram[offset + 4..offset + 8].try_into().unwrap()),
        )
    }
}
