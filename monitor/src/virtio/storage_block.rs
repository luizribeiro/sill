use super::{
    Error,
    block::{Block, Completion},
    storage_mailbox::{self, Mailbox, MailboxMemory, Poll},
};

const BOUNCE_SIZE: usize = 4096;

pub struct BlockMailbox<'a> {
    block: Block<BOUNCE_SIZE>,
    mailbox: Mailbox<'a>,
}

impl<'a> BlockMailbox<'a> {
    pub fn new(capacity_sectors: u64, memory: &'a MailboxMemory) -> Self {
        Self {
            block: Block::new(capacity_sectors),
            mailbox: Mailbox::new(memory),
        }
    }

    pub fn read(&self, offset: u64) -> u32 {
        self.block.read(offset)
    }

    pub fn write(&mut self, offset: u64, value: u32) {
        self.block.write(offset, value);
        if self.block.pending_id().is_none() {
            self.mailbox.cancel();
        }
    }

    pub fn interrupt_pending(&self) -> bool {
        self.block.interrupt_pending()
    }

    pub fn poll(&mut self, ram: &mut [u8]) -> Result<(), Error> {
        let completion = match self.mailbox.poll(self.block.read_buffer(ram)?) {
            Ok(Poll::Pending) => return Ok(()),
            Ok(Poll::Idle | Poll::Canceled) => None,
            Ok(Poll::Read(len)) => Some(Completion::BufferedRead(len)),
            Ok(Poll::Ack) => Some(Completion::Ack),
            Ok(Poll::IoError) | Err(storage_mailbox::Error::MalformedResponse) => {
                Some(Completion::IoError)
            }
            Err(_) => return Err(Error::Storage),
        };
        if let (Some(id), Some(completion)) = (self.block.pending_id(), completion) {
            self.block.complete(ram, id, completion)?;
        }

        if let Some(dispatch) = self.block.dispatch(ram)? {
            let id = dispatch.id;
            if self
                .mailbox
                .submit(dispatch.request, dispatch.write_data)
                .is_err()
            {
                self.block.complete(ram, id, Completion::IoError)?;
                return Err(Error::Storage);
            }
        }
        Ok(())
    }
}
