use core::num::{NonZeroU8, NonZeroU32};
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
}
