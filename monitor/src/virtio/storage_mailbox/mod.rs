mod request;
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
    pending: Option<Header>,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Poll {
    Idle,
    Pending,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    Busy,
    InvalidRequest,
    TicketExhausted,
    UnexpectedState(u32),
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
        self.pending = Some(header);
        self.publish(REQUEST);
        Ok(())
    }

    pub fn poll(&mut self, _read_data: &mut [u8]) -> Result<Poll, Error> {
        match (self.state(), self.pending) {
            (IDLE, None) => Ok(Poll::Idle),
            (REQUEST, Some(_)) => Ok(Poll::Pending),
            (state, _) => Err(Error::UnexpectedState(state)),
        }
    }

    fn state(&self) -> u32 {
        u32::from_le(self.shared.state.load(Ordering::Acquire))
    }

    fn publish(&self, state: u32) {
        self.shared.state.store(state.to_le(), Ordering::Release);
    }
}

#[test]
fn creates_an_idle_controller_without_claiming_the_wire_slot() {
    let shared = MailboxMemory::new();
    let mut transport = Mailbox::new(&shared);
    assert_eq!(transport.poll(&mut []), Ok(Poll::Idle));
    assert_eq!(shared.header().ticket, 0);
    assert_eq!(size_of_val(&shared), wire::MAILBOX_SIZE);
    assert_eq!(wire::MAILBOX_SIZE, wire::CONTROL_SIZE + PAYLOAD_SIZE);
}
