mod request;
#[cfg(test)]
mod tests;
mod wire;

use core::sync::atomic::Ordering;

use super::block_request::Request;
use wire::{Header, IDLE, REQUEST};

use wire::{MailboxMemory, PAYLOAD_SIZE};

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
    InvalidRequest,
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
