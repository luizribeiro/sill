use core::num::{NonZeroU8, NonZeroU32};

use crate::memory::FRAME_SCRUB_BATCH;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Owner {
    Application,
    Peer,
}

impl Owner {
    pub(super) const ALL: [Self; 2] = [Self::Application, Self::Peer];

    pub(super) const fn slot(self) -> usize {
        self as usize
    }

    fn key(self) -> Option<NonZeroU8> {
        NonZeroU8::new(self as u8 + 1)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum AllocationError {
    Retired,
    Limit,
}

type Link = Option<NonZeroU32>;

#[derive(Clone, Copy)]
struct Frame {
    owner: Option<NonZeroU8>,
    next: Link,
}

#[derive(Clone, Copy)]
struct Lease {
    first: Link,
    pages: usize,
    retired: bool,
}

pub(super) struct Pool<const N: usize> {
    frames: [Frame; N],
    leases: [Lease; Owner::ALL.len()],
    free: Link,
    issued: usize,
    limit: usize,
}

impl<const N: usize> Pool<N> {
    pub(super) const fn new() -> Self {
        assert!(N > 0 && N < u32::MAX as usize);
        Self {
            frames: [Frame {
                owner: None,
                next: None,
            }; N],
            leases: [Lease {
                first: None,
                pages: 0,
                retired: false,
            }; Owner::ALL.len()],
            free: None,
            issued: 0,
            limit: 0,
        }
    }

    pub(super) fn set_limit(&mut self, limit: usize) {
        assert!(self.limit == 0 && (1..=N).contains(&limit));
        self.limit = limit;
    }

    pub(super) fn allocate(&mut self, owner: Owner) -> Result<usize, AllocationError> {
        let lease = &mut self.leases[owner.slot()];
        if lease.retired {
            return Err(AllocationError::Retired);
        }
        if lease.pages == self.limit || (self.free.is_none() && self.issued == N) {
            return Err(AllocationError::Limit);
        }

        let index = if let Some(recycled) = self.free {
            let index = frame_index(recycled);
            self.free = self.frames[index].next;
            index
        } else {
            let index = self.issued;
            self.issued += 1;
            index
        };
        self.frames[index] = Frame {
            owner: owner.key(),
            next: lease.first,
        };
        lease.first = NonZeroU32::new(index as u32 + 1);
        lease.pages += 1;
        Ok(index)
    }

    pub(super) fn owns_live(&self, owner: Owner, index: usize) -> bool {
        !self.leases[owner.slot()].retired
            && self
                .frames
                .get(index)
                .is_some_and(|frame| frame.owner == owner.key())
    }

    pub(super) fn resident(&self, owner: Owner) -> usize {
        let lease = self.leases[owner.slot()];
        if lease.retired { 0 } else { lease.pages }
    }

    pub(super) fn retire(&mut self, owner: Owner) -> Option<usize> {
        let lease = &mut self.leases[owner.slot()];
        if core::mem::replace(&mut lease.retired, true) {
            return None;
        }
        Some(lease.pages)
    }

    pub(super) fn reclaim(
        &mut self,
        owner: Owner,
        flush_observed: bool,
        mut zero: impl FnMut(usize),
    ) -> (usize, usize) {
        let lease = &mut self.leases[owner.slot()];
        if !lease.retired || !flush_observed {
            return (0, lease.pages);
        }

        let before = lease.pages;
        for _ in 0..FRAME_SCRUB_BATCH {
            let Some(id) = lease.first else {
                break;
            };
            let index = frame_index(id);
            zero(index);
            lease.first = self.frames[index].next;
            self.frames[index] = Frame {
                owner: None,
                next: self.free,
            };
            self.free = Some(id);
            lease.pages -= 1;
        }
        (before - lease.pages, lease.pages)
    }
}

fn frame_index(link: NonZeroU32) -> usize {
    link.get() as usize - 1
}

#[cfg(test)]
#[path = "pool_tests.rs"]
mod tests;
