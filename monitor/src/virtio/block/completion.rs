use super::{
    super::Error, Block, Chain, Completion, IO_ERROR, QUEUE, Request, RequestId, SUCCESS,
    ram_identity,
};

impl<const BOUNCE: usize> Block<BOUNCE> {
    pub(in crate::virtio) fn complete(
        &mut self,
        ram: &mut [u8],
        id: RequestId,
        completion: Completion<'_>,
    ) -> Result<bool, Error> {
        let Some(pending) = self.pending.as_ref().filter(|pending| pending.id == id) else {
            return Ok(false);
        };
        if pending.ram != ram_identity(ram) {
            return Err(Error::Memory);
        }
        let pending = self.pending.take().unwrap();
        let chain = &pending.chain;
        let completion = match completion {
            Completion::BufferedRead(len) => self
                .bounce
                .get(..len)
                .map_or(Completion::IoError, Completion::Read),
            other => other,
        };
        match (pending.request, completion) {
            (Request::Read { len, .. }, Completion::Read(data)) if data.len() == len => {
                self.transport.accept(chain.copy_in(ram, data, 0))?;
                self.finish(ram, chain, SUCCESS)?;
            }
            (Request::Write { .. } | Request::Flush, Completion::Ack) => {
                self.finish(ram, chain, SUCCESS)?;
            }
            _ => self.fail(ram, chain, IO_ERROR)?,
        }
        Ok(true)
    }

    pub(super) fn fail(&mut self, ram: &mut [u8], chain: &Chain, status: u8) -> Result<(), Error> {
        let Some(length) = chain
            .writable_len()
            .checked_sub(1)
            .filter(|&length| length <= self.transfer_limit)
        else {
            return self.transport.accept(Err(Error::Descriptor));
        };
        if let Some(payload) = self.bounce.get_mut(..length) {
            payload.fill(0);
            self.transport.accept(chain.copy_in(ram, payload, 0))?;
        } else {
            self.transport.accept(chain.zero_writable(ram, length))?;
        }
        self.finish(ram, chain, status)
    }

    fn finish(&mut self, ram: &mut [u8], chain: &Chain, status: u8) -> Result<(), Error> {
        let offset = chain.writable_len() - 1;
        self.transport
            .accept(chain.copy_in(ram, &[status], offset))?;
        self.transport
            .complete(QUEUE, ram, chain.head, chain.writable_len() as u32)
    }
}
