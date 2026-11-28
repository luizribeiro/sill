use super::{
    block::Block,
    storage_mailbox::{Mailbox, MailboxMemory},
};

const BOUNCE_SIZE: usize = 4096;

pub struct BlockMailbox<'a> {
    block: Block<BOUNCE_SIZE>,
    #[allow(dead_code)]
    mailbox: Mailbox<'a>,
}

impl<'a> BlockMailbox<'a> {
    pub fn new(capacity_sectors: u64, memory: &'a MailboxMemory) -> Self {
        Self {
            block: Block::new(capacity_sectors),
            #[allow(dead_code)]
            mailbox: Mailbox::new(memory),
        }
    }

    pub fn read(&self, offset: u64) -> u32 {
        self.block.read(offset)
    }

    pub fn write(&mut self, offset: u64, value: u32) {
        self.block.write(offset, value);
    }

    pub fn interrupt_pending(&self) -> bool {
        self.block.interrupt_pending()
    }
}
