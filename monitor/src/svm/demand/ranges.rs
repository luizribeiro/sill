use crate::memory::BootRamLayout;

pub(crate) const PAGE_SIZE: u64 = 4096;

pub(crate) fn contains(layout: &BootRamLayout, start: u64, end: u64) -> bool {
    start <= end
        && [&layout.low, &layout.high]
            .iter()
            .any(|range| start >= range.start as u64 && end <= range.end as u64)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Chunk {
    pub page_index: usize,
    pub page_offset: usize,
    pub len: usize,
}

pub struct Chunks {
    cursor: u64,
    end: u64,
}

impl Chunks {
    pub fn new(layout: &BootRamLayout, start: u64, len: u64) -> Option<Self> {
        let end = start.checked_add(len)?;
        contains(layout, start, end).then_some(Self { cursor: start, end })
    }
}

impl Iterator for Chunks {
    type Item = Chunk;

    fn next(&mut self) -> Option<Self::Item> {
        if self.cursor == self.end {
            return None;
        }
        let offset = self.cursor % PAGE_SIZE;
        let len = (self.end - self.cursor).min(PAGE_SIZE - offset);
        let chunk = Chunk {
            page_index: (self.cursor / PAGE_SIZE) as usize,
            page_offset: offset as usize,
            len: len as usize,
        };
        self.cursor += len;
        Some(chunk)
    }
}
