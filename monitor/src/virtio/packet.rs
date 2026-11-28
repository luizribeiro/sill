use super::{Error, HEADER_SIZE, MAX_PACKET_SIZE, Net, RX, TX};

impl Net {
    pub fn take_tx(&mut self, ram: &mut [u8], packet: &mut [u8]) -> Result<Option<usize>, Error> {
        let transport = &mut self.transport;
        if !transport.active() {
            return Ok(None);
        }
        let Some(chain) = transport.accept(transport.queue(TX).next_chain(ram, Some(false)))?
        else {
            return Ok(None);
        };
        let Some(size) = chain.len.checked_sub(HEADER_SIZE) else {
            return transport.accept(Err(Error::Descriptor));
        };
        if size == 0 || size > MAX_PACKET_SIZE {
            return transport.accept(Err(Error::Descriptor));
        }
        let packet = packet.get_mut(..size).ok_or(Error::PacketSize)?;
        transport.accept(chain.copy_out(ram, HEADER_SIZE, packet))?;
        transport.complete(TX, ram, chain.head, 0)?;
        Ok(Some(size))
    }

    pub fn put_rx(&mut self, ram: &mut [u8], packet: &[u8]) -> Result<bool, Error> {
        if packet.is_empty() || packet.len() > MAX_PACKET_SIZE {
            return Err(Error::PacketSize);
        }
        let transport = &mut self.transport;
        if !transport.active() {
            return Ok(false);
        }
        let Some(chain) = transport.accept(transport.queue(RX).next_chain(ram, Some(true)))? else {
            return Ok(false);
        };
        let len = HEADER_SIZE + packet.len();
        if chain.len < len {
            return transport.accept(Err(Error::Descriptor));
        }
        let mut header = [0; HEADER_SIZE];
        header[10] = 1;
        transport.accept(chain.copy_in(ram, &header, 0))?;
        transport.accept(chain.copy_in(ram, packet, HEADER_SIZE))?;
        transport.complete(RX, ram, chain.head, len as u32)?;
        Ok(true)
    }
}
