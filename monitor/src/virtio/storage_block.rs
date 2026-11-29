use super::{
    Error,
    block::{Block, Completion},
    storage_mailbox::{self, Mailbox, MailboxMemory, PAYLOAD_SIZE, Poll},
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
    pub const FIRMWARE_READ_BYTES: usize = PAYLOAD_SIZE;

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

    pub fn for_firmware_read_only(capacity_sectors: u64, memory: &'a MailboxMemory) -> Self {
        Self {
            block: Block::with_large_read_limit(capacity_sectors, PAYLOAD_SIZE),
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

    pub fn pci_access(&mut self, offset: u32, width: u8, write: Option<u32>) -> Option<u32> {
        let result = self.block.pci_access(offset, width, write)?;
        if self.block.pending_id().is_none() {
            self.mailbox.cancel();
        }
        Some(result)
    }

    pub fn poll(&mut self, ram: &mut [u8], now: u64) -> Result<(), Error> {
        self.poll_with_buffer(ram, now, None)
    }

    /// The caller lends one monitor-private staging buffer only while this vCPU is stopped.
    pub fn poll_firmware(
        &mut self,
        ram: &mut [u8],
        now: u64,
        staging: &mut [u8; PAYLOAD_SIZE],
    ) -> Result<(), Error> {
        self.poll_with_buffer(ram, now, Some(staging))
    }

    fn poll_with_buffer(
        &mut self,
        ram: &mut [u8],
        now: u64,
        mut staging: Option<&mut [u8; PAYLOAD_SIZE]>,
    ) -> Result<(), Error> {
        if staging.is_some() != self.block.needs_external_buffer() {
            return Err(Error::Storage);
        }
        self.block.check_pending_ram(ram)?;
        if let Lease::InFlight(submitted) = self.lease
            && self
                .timeout_ticks
                .is_some_and(|timeout| now.wrapping_sub(submitted) >= timeout)
        {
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
        let output = match &mut staging {
            Some(staging) => &mut staging[..],
            None => self.block.read_buffer(),
        };
        let completion = match self.mailbox.poll(output) {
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
            Ok(Poll::Read(len)) => Some(match staging {
                Some(staging) => staging
                    .get(..len)
                    .map_or(Completion::IoError, Completion::Read),
                None => Completion::BufferedRead(len),
            }),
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
