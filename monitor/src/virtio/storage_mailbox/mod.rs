mod request;
mod response;
#[cfg(test)]
mod tests;
mod wire;

use core::sync::atomic::Ordering;

use super::block_request::Request;
use wire::{Header, IDLE, REQUEST, RESPONSE};

#[cfg(test)]
pub use wire::CONTROL_SIZE;
pub use wire::{MAILBOX_SIZE, MailboxMemory, PAYLOAD_SIZE};

pub struct Mailbox<'a> {
    shared: &'a MailboxMemory,
    last_ticket: u64,
    pending: Option<Pending>,
}

#[derive(Clone, Copy)]
struct Pending {
    header: Header,
    canceled: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Poll {
    Idle,
    Pending,
    Read(usize),
    Ack,
    IoError,
    Canceled,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    Busy,
    InvalidRequest,
    TicketExhausted,
    UnexpectedState(u32),
    MalformedResponse,
    OutputTooSmall,
}

impl<'a> Mailbox<'a> {
    /// Binds the sole monitor producer to a freshly initialized mailbox.
    pub const fn new(shared: &'a MailboxMemory) -> Self {
        Self {
            shared,
            last_ticket: 0,
            pending: None,
        }
    }

    pub fn submit(&mut self, request: Request, write_data: Option<&[u8]>) -> Result<(), Error> {
        if self.pending.is_some() {
            return Err(Error::Busy);
        }
        match self.state() {
            IDLE => {}
            REQUEST | RESPONSE => return Err(Error::Busy),
            state => return Err(Error::UnexpectedState(state)),
        }
        let ticket = self
            .last_ticket
            .checked_add(1)
            .ok_or(Error::TicketExhausted)?;
        let header = request::header(request, write_data, ticket)?;
        self.shared.write_header(header);
        if let Some(data) = write_data {
            self.shared.write_payload(data);
        }
        self.last_ticket = ticket;
        self.pending = Some(Pending {
            header,
            canceled: false,
        });
        self.publish(REQUEST);
        Ok(())
    }

    pub fn cancel(&mut self) {
        // The driver owns the shared slot until it publishes a response.
        if let Some(pending) = &mut self.pending {
            pending.canceled = true;
        }
    }

    fn state(&self) -> u32 {
        u32::from_le(self.shared.state.load(Ordering::Acquire))
    }

    fn publish(&self, state: u32) {
        self.shared.state.store(state.to_le(), Ordering::Release);
    }
}
