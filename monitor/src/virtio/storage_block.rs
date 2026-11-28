use super::{
    Error,
    block::{Block, Completion},
    storage_mailbox::{self, Mailbox, MailboxMemory, Poll},
};

const BOUNCE_SIZE: usize = 4096;

enum Lease {
    Idle,
    InFlight(u64),
    Quarantined,
}

pub struct BlockMailbox<'a> {
    block: Block<BOUNCE_SIZE>,
    mailbox: Mailbox<'a>,
    timeout_ticks: Option<u64>,
    lease: Lease,
}

impl<'a> BlockMailbox<'a> {
    pub fn new(capacity_sectors: u64, memory: &'a MailboxMemory) -> Self {
        Self::with_read_only(capacity_sectors, memory, false)
    }

    pub fn with_read_only(
        capacity_sectors: u64,
        memory: &'a MailboxMemory,
        read_only: bool,
    ) -> Self {
        Self {
            block: Block::new(capacity_sectors, read_only),
            mailbox: Mailbox::new(memory),
            timeout_ticks: None,
            lease: Lease::Idle,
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
        }
    }

    pub fn interrupt_pending(&self) -> bool {
        self.block.interrupt_pending()
    }

    pub fn poll(&mut self, ram: &mut [u8], now: u64) -> Result<(), Error> {
        if let Lease::InFlight(submitted) = self.lease
            && self
                .timeout_ticks
                .is_some_and(|timeout| now.wrapping_sub(submitted) >= timeout)
        {
            self.block.read_buffer(ram)?;
            // The driver retains the slot until it publishes the old response.
            self.mailbox.cancel();
            self.lease = Lease::Quarantined;
            if let Some(id) = self.block.pending_id() {
                return self
                    .block
                    .complete(ram, id, Completion::IoError)
                    .map(|_| ());
            }
        }
        let completion = match self.mailbox.poll(self.block.read_buffer(ram)?) {
            Ok(Poll::Pending) => {
                if matches!(self.lease, Lease::Quarantined)
                    && let Some(dispatch) = self.block.dispatch(ram)?
                {
                    let id = dispatch.id;
                    self.block.complete(ram, id, Completion::IoError)?;
                }
                return Ok(());
            }
            Ok(Poll::Idle | Poll::Canceled) => None,
            Ok(Poll::Read(len)) => Some(Completion::BufferedRead(len)),
            Ok(Poll::Ack) => Some(Completion::Ack),
            Ok(Poll::IoError) | Err(storage_mailbox::Error::MalformedResponse) => {
                Some(Completion::IoError)
            }
            Err(_) => return Err(Error::Storage),
        };
        self.lease = Lease::Idle;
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
            self.lease = Lease::InFlight(now);
        }
        Ok(())
    }
}
