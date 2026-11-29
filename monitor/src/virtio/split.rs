mod chain;
#[cfg(kani)]
mod layout_proofs;
#[cfg(test)]
mod tests;

use super::{
    Error,
    dma::{Span, read_u16},
};
pub(super) use chain::Chain;

pub(super) const MAX_QUEUE_SIZE: u32 = 64;

#[derive(Clone, Copy, Default)]
pub(super) struct Queue {
    pub(super) size: u32,
    pub(super) descriptor: u64,
    pub(super) available: u64,
    pub(super) used: u64,
    pub(super) ready: bool,
    next: u16,
}

#[derive(Clone, Copy)]
struct Ring {
    descriptor: Span,
    available: Span,
    used: Span,
}

impl Queue {
    pub(super) fn reset_cursor(&mut self) {
        self.next = 0;
    }

    pub(super) fn next_chain(
        &self,
        ram: &[u8],
        writable: Option<bool>,
    ) -> Result<Option<Chain>, Error> {
        if !self.ready {
            return Ok(None);
        }
        let ring = self.ring(ram.len())?;
        let available = read_u16(ram, ring.available.start + 2)?.wrapping_sub(self.next);
        if available == 0 {
            return Ok(None);
        }
        if u32::from(available) > self.size {
            return Err(Error::Queue);
        }
        let slot = usize::from(self.next) % self.size as usize;
        let head = read_u16(ram, ring.available.start + 4 + slot * 2)?;
        Chain::read(ram, ring, self.size as usize, head, writable).map(Some)
    }

    pub(super) fn complete(&mut self, ram: &mut [u8], head: u16, len: u32) -> Result<bool, Error> {
        let ring = self.ring(ram.len())?;
        let interrupt = read_u16(ram, ring.available.start)? & 1 == 0;
        let slot = usize::from(self.next) % self.size as usize;
        let entry = ring.used.start + 4 + slot * 8;
        ram[entry..entry + 4].copy_from_slice(&u32::from(head).to_le_bytes());
        ram[entry + 4..entry + 8].copy_from_slice(&len.to_le_bytes());
        self.next = self.next.wrapping_add(1);
        ram[ring.used.start + 2..ring.used.start + 4].copy_from_slice(&self.next.to_le_bytes());
        Ok(interrupt)
    }

    fn ring(&self, ram_size: usize) -> Result<Ring, Error> {
        let size = self.size as usize;
        if self.size > MAX_QUEUE_SIZE
            || !size.is_power_of_two()
            || self.descriptor % 16 != 0
            || self.available % 2 != 0
            || self.used % 4 != 0
        {
            return Err(Error::Queue);
        }
        let descriptor = Span::checked(self.descriptor, size * 16, ram_size)?;
        let available = Span::checked(self.available, 4 + size * 2, ram_size)?;
        let used = Span::checked(self.used, 4 + size * 8, ram_size)?;
        if descriptor.overlaps(available) || descriptor.overlaps(used) || available.overlaps(used) {
            return Err(Error::Queue);
        }
        Ok(Ring {
            descriptor,
            available,
            used,
        })
    }
}
