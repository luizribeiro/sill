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
    writable: u64,
    write_len: usize,
    count: usize,
}

impl Chain {
    pub(in crate::virtio) fn readable_len(&self) -> usize {
        self.len - self.write_len
    }

    pub(in crate::virtio) fn writable_len(&self) -> usize {
        self.write_len
    }

    pub(super) fn read(
        ram: &[u8],
        ring: Ring,
        size: usize,
        head: u16,
        direction: Option<bool>,
    ) -> Result<Self, Error> {
        let mut chain = Self {
            head,
            len: 0,
            spans: [Span::default(); MAX_QUEUE_SIZE as usize],
            writable: 0,
            write_len: 0,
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
            let writable = flags & WRITE != 0;
            let span = Span::checked(address, len, ram.len())?;
            if flags & !(NEXT | WRITE) != 0
                || direction.is_some_and(|expected| expected != writable)
                || (!writable && chain.writable != 0)
                || [ring.descriptor, ring.available, ring.used]
                    .iter()
                    .any(|&metadata| span.overlaps(metadata))
            {
                return Err(Error::Descriptor);
            }
            chain.len = chain.len.checked_add(len).ok_or(Error::Descriptor)?;
            chain.spans[chain.count] = span;
            if writable {
                chain.writable |= 1 << chain.count;
                chain.write_len += len;
            }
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
        self.check_size(false, offset, data.len())?;
        for chunk in self.chunks(false, offset, data.len()) {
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
        self.check_size(true, offset, data.len())?;
        for chunk in self.chunks(true, offset, data.len()) {
            let (source, remaining) = data.split_at(chunk.len());
            ram[chunk].copy_from_slice(source);
            data = remaining;
        }
        Ok(())
    }

    pub(in crate::virtio) fn zero_writable(
        &self,
        ram: &mut [u8],
        length: usize,
    ) -> Result<(), Error> {
        self.check_size(true, 0, length)?;
        for chunk in self.chunks(true, 0, length) {
            ram[chunk].fill(0);
        }
        Ok(())
    }

    fn check_size(&self, writable: bool, offset: usize, length: usize) -> Result<(), Error> {
        let capacity = if writable {
            self.writable_len()
        } else {
            self.readable_len()
        };
        if offset.checked_add(length).is_none_or(|end| end > capacity) {
            return Err(Error::Descriptor);
        }
        Ok(())
    }

    fn chunks(
        &self,
        writable: bool,
        mut offset: usize,
        mut remaining: usize,
    ) -> impl Iterator<Item = Range<usize>> + '_ {
        self.spans[..self.count]
            .iter()
            .enumerate()
            .filter_map(move |(index, span)| {
                if (self.writable & (1 << index) != 0) != writable {
                    return None;
                }
                let skip = offset.min(span.len());
                offset -= skip;
                let len = (span.len() - skip).min(remaining);
                remaining -= len;
                let start = span.start + skip;
                (len != 0).then_some(start..start + len)
            })
    }
}
