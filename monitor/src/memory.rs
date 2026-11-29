use core::ops::Range;

#[path = "memory/storage_layout.rs"]
pub(crate) mod storage_layout;

pub const GUEST_BASE: usize = 128 * 1024 * 1024;
pub const GUEST_SIZE: usize = 256 * 1024 * 1024;
pub const GUEST_END: usize = GUEST_BASE + GUEST_SIZE;
#[cfg(test)]
pub const DUAL_GUEST_END: usize = GUEST_END + GUEST_SIZE;
pub const MAX_GUESTS: usize = 3;
pub const STORAGE_MAILBOX_SIZE: usize = 0x11000;
pub const STORAGE_MAILBOX_GPA: usize = storage_layout::MailboxLayout::Single.driver_ram_end();

pub const HUGE_PAGE_SIZE: usize = 2 * 1024 * 1024;
pub(crate) const FRAME_SCRUB_BATCH: usize = 32;

const PAGE_PRESENT: u64 = 1 << 0;
const PAGE_WRITABLE: u64 = 1 << 1;
const PAGE_USER: u64 = 1 << 2;
const PAGE_HUGE: u64 = 1 << 7;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuestRole {
    Single,
    Driver,
    Application,
    ApplicationPeer,
}

pub struct BootRamLayout {
    pub low: Range<usize>,
    pub high: Range<usize>,
}

impl GuestRole {
    pub(crate) fn ram_size_with_mailboxes(
        self,
        layout: Option<storage_layout::MailboxLayout>,
    ) -> usize {
        if self == Self::Driver
            && let Some(layout) = layout
        {
            return layout.driver_ram_end();
        }
        GUEST_SIZE
    }

    pub const fn is_application(self) -> bool {
        matches!(self, Self::Application | Self::ApplicationPeer)
    }

    pub const fn boot_ram_layout(self, storage_mailbox: bool) -> BootRamLayout {
        BootRamLayout {
            low: 0..0x9f000,
            high: 0x100000..self.boot_ram_size(storage_mailbox),
        }
    }

    pub const fn boot_ram_size(self, storage_mailbox: bool) -> usize {
        if storage_mailbox && matches!(self, Self::Driver) {
            STORAGE_MAILBOX_GPA
        } else {
            GUEST_SIZE
        }
    }

    pub const fn slot(self) -> usize {
        match self {
            Self::Single | Self::Driver => 0,
            Self::Application => 1,
            Self::ApplicationPeer => 2,
        }
    }
}

#[derive(Clone, Copy)]
pub struct GuestRam {
    pub base: usize,
}

impl GuestRam {
    pub const fn for_role(role: GuestRole) -> Self {
        Self {
            base: GUEST_BASE + role.slot() * GUEST_SIZE,
        }
    }
}

pub fn guest_page_directory(ram: GuestRam) -> [u64; 512] {
    let mut entries = [0; 512];
    let flags = PAGE_PRESENT | PAGE_WRITABLE | PAGE_USER | PAGE_HUGE;
    for (index, entry) in entries[..GUEST_SIZE / HUGE_PAGE_SIZE]
        .iter_mut()
        .enumerate()
    {
        *entry = (ram.base + index * HUGE_PAGE_SIZE) as u64 | flags;
    }
    entries
}

pub(crate) fn scrub_prefix(
    cursor: &mut usize,
    total: usize,
    mut clear: impl FnMut(usize),
) -> Option<usize> {
    if *cursor >= total {
        return None;
    }
    let end = *cursor + (total - *cursor).min(FRAME_SCRUB_BATCH);
    while *cursor < end {
        clear(*cursor);
        *cursor += 1;
    }
    (end == total).then_some(end)
}
