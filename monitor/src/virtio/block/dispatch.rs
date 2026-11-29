use super::{
    super::{Error, block_request::HEADER_SIZE},
    Block, Dispatch, FLUSH_FEATURE, IO_ERROR, Pending, QUEUE, Request, RequestId, ram_identity,
    request_chain,
};

impl<const BOUNCE: usize> Block<BOUNCE> {
    pub(in crate::virtio) fn dispatch(
        &mut self,
        ram: &mut [u8],
    ) -> Result<Option<Dispatch<'_>>, Error> {
        let transport = &mut self.transport;
        if !transport.active() || self.pending.is_some() {
            return Ok(None);
        }
        let Some(chain) = transport.accept(transport.queue(QUEUE).next_chain(ram, None))? else {
            return Ok(None);
        };
        if chain.writable_len() == 0 {
            return transport.accept(Err(Error::Descriptor));
        }
        let request = match request_chain::parse(
            &chain,
            ram,
            self.capacity,
            self.transfer_limit,
            transport.negotiated(FLUSH_FEATURE),
        ) {
            Ok(request) => request,
            Err(status) => {
                self.fail(ram, &chain, status)?;
                return Ok(None);
            }
        };
        if self.read_only && matches!(request, Request::Write { .. }) {
            self.fail(ram, &chain, IO_ERROR)?;
            return Ok(None);
        }

        let next_id = self.next_id.checked_add(1).ok_or(Error::Descriptor);
        self.next_id = transport.accept(next_id)?;
        let id = RequestId(self.next_id);
        let write_data = match request {
            Request::Write { len, .. } => {
                let buffer = &mut self.bounce[..len];
                transport.accept(chain.copy_out(ram, HEADER_SIZE, buffer))?;
                Some(&*buffer)
            }
            _ => None,
        };
        self.pending = Some(Pending {
            id,
            request,
            chain,
            ram: ram_identity(ram),
        });
        Ok(Some(Dispatch {
            id,
            request,
            write_data,
        }))
    }
}
