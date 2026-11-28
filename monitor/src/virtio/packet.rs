use super::{Error, HEADER_SIZE, MAX_PACKET_SIZE, Net, RX, TX, USED_INTERRUPT};

impl Net {
    pub fn take_tx(&mut self, ram: &mut [u8], packet: &mut [u8]) -> Result<Option<usize>, Error> {
        if !self.active() {
            return Ok(None);
        }
        let Some(chain) = self.accept(self.queues[TX].next_chain(ram, Some(false)))? else {
            return Ok(None);
        };
        let Some(size) = chain.len.checked_sub(HEADER_SIZE) else {
            return self.accept(Err(Error::Descriptor));
        };
        if size == 0 || size > MAX_PACKET_SIZE {
            return self.accept(Err(Error::Descriptor));
        }
        let packet = packet.get_mut(..size).ok_or(Error::PacketSize)?;
        self.accept(chain.copy_out(ram, HEADER_SIZE, packet))?;
        let completion = self.queues[TX].complete(ram, chain.head, 0);
        if self.accept(completion)? {
            self.interrupt |= USED_INTERRUPT;
        }
        Ok(Some(size))
    }

    pub fn put_rx(&mut self, ram: &mut [u8], packet: &[u8]) -> Result<bool, Error> {
        if packet.is_empty() || packet.len() > MAX_PACKET_SIZE {
            return Err(Error::PacketSize);
        }
        if !self.active() {
            return Ok(false);
        }
        let Some(chain) = self.accept(self.queues[RX].next_chain(ram, Some(true)))? else {
            return Ok(false);
        };
        let len = HEADER_SIZE + packet.len();
        if chain.len < len {
            return self.accept(Err(Error::Descriptor));
        }
        let mut header = [0; HEADER_SIZE];
        header[10] = 1;
        self.accept(chain.copy_in(ram, &header, 0))?;
        self.accept(chain.copy_in(ram, packet, HEADER_SIZE))?;
        let completion = self.queues[RX].complete(ram, chain.head, len as u32);
        if self.accept(completion)? {
            self.interrupt |= USED_INTERRUPT;
        }
        Ok(true)
    }
}
