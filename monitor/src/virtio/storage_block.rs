use super::{
    Error,
    block::{Block, Completion},
    storage_mailbox::{self, Mailbox, MailboxMemory, Poll},
};

const BOUNCE_SIZE: usize = 4096;

pub struct BlockMailbox<'a> {
    block: Block<BOUNCE_SIZE>,
    mailbox: Mailbox<'a>,
    timeout_ticks: Option<u64>,
    submitted_at: Option<u64>,
}

impl<'a> BlockMailbox<'a> {
    pub fn new(capacity_sectors: u64, memory: &'a MailboxMemory) -> Self {
        Self {
            block: Block::new(capacity_sectors),
            mailbox: Mailbox::new(memory),
            timeout_ticks: None,
            submitted_at: None,
        }
    }

    pub fn set_timeout_ticks(&mut self, timeout_ticks: u64) {
        self.timeout_ticks = Some(timeout_ticks);
    }

    pub fn read(&self, offset: u64) -> u32 {
        self.block.read(offset)
    }

    pub fn write(&mut self, offset: u64, value: u32) {
        self.block.write(offset, value);
        if self.block.pending_id().is_none() {
            self.mailbox.cancel();
            self.submitted_at = None;
        }
    }

    pub fn interrupt_pending(&self) -> bool {
        self.block.interrupt_pending()
    }

    pub fn poll(&mut self, ram: &mut [u8], now: u64) -> Result<(), Error> {
        if self
            .submitted_at
            .zip(self.timeout_ticks)
            .is_some_and(|(submitted, timeout)| now.wrapping_sub(submitted) >= timeout)
            && let Some(id) = self.block.pending_id()
        {
            self.block.read_buffer(ram)?;
            // The driver retains the slot until it publishes the old response.
            self.mailbox.cancel();
            self.submitted_at = None;
            return self
                .block
                .complete(ram, id, Completion::IoError)
                .map(|_| ());
        }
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
        self.submitted_at = None;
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
            self.submitted_at = Some(now);
        }
        Ok(())
    }
}
