use crate::virtio::{BlockMailbox, MailboxMemory};

const DESC: usize = 0x100;
const AVAIL: usize = 0x200;
const USED: usize = 0x300;
const HEADER: usize = 0x400;
pub(super) const DATA: usize = 0x1000;
pub(super) const STATUS: usize = 0x3000;
pub(super) const FIRMWARE_STATUS: usize = DATA + BlockMailbox::FIRMWARE_READ_BYTES + 1024;

pub(super) struct Guest<'a> {
    pub block: BlockMailbox<'a>,
    pub ram: Vec<u8>,
    status: usize,
}

impl<'a> Guest<'a> {
    pub fn new(memory: &'a MailboxMemory) -> Self {
        let mut guest = Self {
            block: BlockMailbox::new(8, memory),
            ram: vec![0; 0x4000],
            status: STATUS,
        };
        guest.initialize();
        guest
    }

    pub fn firmware(memory: &'a MailboxMemory, sectors: u64) -> Self {
        let mut guest = Self {
            block: BlockMailbox::for_firmware_read_only(sectors, memory),
            ram: vec![0; FIRMWARE_STATUS + 1],
            status: FIRMWARE_STATUS,
        };
        guest.initialize();
        guest
    }

    pub fn initialize(&mut self) {
        self.ram[AVAIL..HEADER].fill(0);
        for (register, value) in [
            (0x070, 3),
            (0x024, 1),
            (0x020, 1),
            (0x024, 0),
            (0x020, 1 << 9),
            (0x070, 11),
            (0x038, 8),
            (0x080, DESC as u32),
            (0x090, AVAIL as u32),
            (0x0a0, USED as u32),
            (0x044, 1),
            (0x070, 15),
        ] {
            self.block.write(register, value);
        }
        assert_eq!(self.block.read(0x070), 15);
    }

    pub fn request(&mut self, op: u32, sector: u64, len: usize) {
        self.ram[HEADER..HEADER + 4].copy_from_slice(&op.to_le_bytes());
        self.ram[HEADER + 8..HEADER + 16].copy_from_slice(&sector.to_le_bytes());
        self.descriptor(0, HEADER, 16, false, Some(1));
        let last = if op == 4 {
            1
        } else {
            self.descriptor(1, DATA, len, op == 0, Some(2));
            2
        };
        self.ram[self.status] = 0xff;
        self.descriptor(last, self.status, 1, true, None);
        let available = self.ring_index(AVAIL);
        let entry = AVAIL + 4 + usize::from(available % 8) * 2;
        self.ram[entry..entry + 2].fill(0);
        self.ram[AVAIL + 2..AVAIL + 4].copy_from_slice(&(available + 1).to_le_bytes());
        self.block.write(0x050, 0);
    }

    pub fn used(&self) -> u16 {
        self.ring_index(USED)
    }

    pub fn change_data_address(&mut self, address: u64) {
        let descriptor = DESC + 16;
        self.ram[descriptor..descriptor + 8].copy_from_slice(&address.to_le_bytes());
    }

    pub fn last_used_length(&self) -> u32 {
        let entry = USED + 4 + usize::from((self.used() - 1) % 8) * 8;
        u32::from_le_bytes(self.ram[entry + 4..entry + 8].try_into().unwrap())
    }

    fn ring_index(&self, ring: usize) -> u16 {
        u16::from_le_bytes(self.ram[ring + 2..ring + 4].try_into().unwrap())
    }

    fn descriptor(
        &mut self,
        index: usize,
        address: usize,
        len: usize,
        write: bool,
        next: Option<u16>,
    ) {
        let at = DESC + index * 16;
        self.ram[at..at + 8].copy_from_slice(&(address as u64).to_le_bytes());
        self.ram[at + 8..at + 12].copy_from_slice(&(len as u32).to_le_bytes());
        let flags = u16::from(next.is_some()) | u16::from(write) << 1;
        self.ram[at + 12..at + 14].copy_from_slice(&flags.to_le_bytes());
        self.ram[at + 14..at + 16].copy_from_slice(&next.unwrap_or_default().to_le_bytes());
    }
}
