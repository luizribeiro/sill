use core::sync::atomic::Ordering;

use super::{Error, IDLE, Mailbox, Poll, REQUEST, RESPONSE, request::READ};

impl Mailbox<'_> {
    pub fn poll(&mut self, read_data: &mut [u8]) -> Result<Poll, Error> {
        match (self.state(), self.pending) {
            (IDLE, None) => Ok(Poll::Idle),
            (REQUEST, Some(_)) => Ok(Poll::Pending),
            (RESPONSE, Some(pending)) => self.receive(pending, read_data),
            (state, _) => Err(Error::UnexpectedState(state)),
        }
    }

    fn receive(&mut self, pending: super::Header, read_data: &mut [u8]) -> Result<Poll, Error> {
        let status = u32::from_le(self.shared.status.load(Ordering::Relaxed));
        let result = match (self.shared.header() == pending, status) {
            (false, _) => Err(Error::MalformedResponse),
            (true, 0) if pending.op == READ => {
                let len = pending.len as usize;
                let data = read_data.get_mut(..len).ok_or(Error::OutputTooSmall)?;
                self.shared.read_payload(data);
                Ok(Poll::Read(len))
            }
            (true, 0) => Ok(Poll::Ack),
            (true, 1) => Ok(Poll::IoError),
            _ => Err(Error::MalformedResponse),
        };
        self.pending = None;
        self.publish(IDLE);
        result
    }
}
