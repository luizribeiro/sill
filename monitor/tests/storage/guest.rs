use crate::virtio::{BlockMailbox, MailboxMemory};

const DESC: usize = 0x100;
const AVAIL: usize = 0x200;
const USED: usize = 0x300;
const HEADER: usize = 0x400;
pub(super) const DATA: usize = 0x1000;
pub(super) const STATUS: usize = 0x3000;

pub(super) struct Guest<'a> {
    pub block: BlockMailbox<'a>,
    pub ram: Vec<u8>,
}

impl<'a> Guest<'a> {
    pub fn new(memory: &'a MailboxMemory) -> Self {
        let mut guest = Self {
            block: BlockMailbox::new(8, memory),
            ram: vec![0; 0x4000],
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
}
