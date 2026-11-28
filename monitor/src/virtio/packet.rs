use super::{Error, HEADER_SIZE, MAX_PACKET_SIZE, Net, RX, TX, USED_INTERRUPT};

impl Net {
    pub fn take_tx(&mut self, ram: &mut [u8], packet: &mut [u8]) -> Result<Option<usize>, Error> {
        if !self.active() {
            return Ok(None);
        }
        let Some(chain) = self.accept(self.queues[TX].next_chain(ram, false))? else {
            return Ok(None);
        };
        let Some(size) = chain.len.checked_sub(HEADER_SIZE) else {
            return self.accept(Err(Error::Descriptor));
        };
        if size == 0 || size > MAX_PACKET_SIZE {
            return self.accept(Err(Error::Descriptor));
        }
        let packet = packet.get_mut(..size).ok_or(Error::PacketSize)?;
        chain.copy_out(ram, HEADER_SIZE, packet);
        let completion = self.queues[TX].complete(ram, chain.head, 0);
        if self.accept(completion)? {
            self.interrupt |= USED_INTERRUPT;
        }
        Ok(Some(size))
    }
}
