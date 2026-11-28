use core::ops::Range;

use super::{
    super::{
        Error,
        dma::{Span, read},
    },
    MAX_QUEUE_SIZE, Ring,
};

const NEXT: u16 = 1;
const WRITE: u16 = 2;

pub(in crate::virtio) struct Chain {
    pub(in crate::virtio) head: u16,
    pub(in crate::virtio) len: usize,
    spans: [Span; MAX_QUEUE_SIZE as usize],
    count: usize,
}

impl Chain {
    pub(super) fn read(
        ram: &[u8],
        ring: Ring,
        size: usize,
        head: u16,
        writable: bool,
    ) -> Result<Self, Error> {
        let mut chain = Self {
            head,
            len: 0,
            spans: [Span::default(); MAX_QUEUE_SIZE as usize],
            count: 0,
        };
        let mut index = head as usize;
        let mut visited = 0u64;
        while index < size && visited & (1 << index) == 0 {
            visited |= 1 << index;
            let descriptor = ring.descriptor.start + index * 16;
            let address = u64::from_le_bytes(read(ram, descriptor)?);
            let len = u32::from_le_bytes(read(ram, descriptor + 8)?) as usize;
            let flags = u16::from_le_bytes(read(ram, descriptor + 12)?);
            let span = Span::checked(address, len, ram.len())?;
            if flags & !(NEXT | WRITE) != 0
                || (flags & WRITE != 0) != writable
                || [ring.descriptor, ring.available, ring.used]
                    .iter()
                    .any(|&metadata| span.overlaps(metadata))
            {
                return Err(Error::Descriptor);
            }
            chain.len = chain.len.checked_add(len).ok_or(Error::Descriptor)?;
            chain.spans[chain.count] = span;
            chain.count += 1;
            if flags & NEXT == 0 {
                return Ok(chain);
            }
            index = u16::from_le_bytes(read(ram, descriptor + 14)?) as usize;
        }
        Err(Error::Descriptor)
    }

    pub(in crate::virtio) fn copy_out(
        &self,
        ram: &[u8],
        offset: usize,
        mut data: &mut [u8],
    ) -> Result<(), Error> {
        self.check_size(offset, data.len())?;
        for chunk in self.chunks(offset, data.len()) {
            let (destination, remaining) = data.split_at_mut(chunk.len());
            destination.copy_from_slice(&ram[chunk]);
            data = remaining;
        }
        Ok(())
    }

    pub(in crate::virtio) fn copy_in(
        &self,
        ram: &mut [u8],
        mut data: &[u8],
        offset: usize,
    ) -> Result<(), Error> {
        self.check_size(offset, data.len())?;
        for chunk in self.chunks(offset, data.len()) {
            let (source, remaining) = data.split_at(chunk.len());
            ram[chunk].copy_from_slice(source);
            data = remaining;
        }
        Ok(())
    }

    fn check_size(&self, offset: usize, length: usize) -> Result<(), Error> {
        let capacity = self.len;
        if offset.checked_add(length).is_none_or(|end| end > capacity) {
            return Err(Error::Descriptor);
        }
        Ok(())
    }

    fn chunks(
        &self,
        mut offset: usize,
        mut remaining: usize,
    ) -> impl Iterator<Item = Range<usize>> + '_ {
        self.spans[..self.count].iter().filter_map(move |span| {
            let skip = offset.min(span.len());
            offset -= skip;
            let len = (span.len() - skip).min(remaining);
            remaining -= len;
            let start = span.start + skip;
            (len != 0).then_some(start..start + len)
        })
    }
}
