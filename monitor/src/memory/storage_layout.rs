use core::ops::Range;

use super::{GUEST_SIZE, GuestRole, STORAGE_MAILBOX_SIZE};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MailboxLayout {
    Single,
    Pair,
}

impl MailboxLayout {
    pub(crate) const fn driver_ram_end(self) -> usize {
        let count = match self {
            Self::Single => 1,
            Self::Pair => 2,
        };
        GUEST_SIZE - count * STORAGE_MAILBOX_SIZE
    }

    pub(crate) const fn range(self, role: GuestRole) -> Option<Range<usize>> {
        let end = match role {
            GuestRole::Application => GUEST_SIZE,
            GuestRole::ApplicationPeer if matches!(self, Self::Pair) => {
                Self::Single.driver_ram_end()
            }
            _ => return None,
        };
        Some(end - STORAGE_MAILBOX_SIZE..end)
    }
}
