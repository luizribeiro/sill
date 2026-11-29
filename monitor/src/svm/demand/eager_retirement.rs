use crate::memory::{GUEST_SIZE, GuestRam, GuestRole, scrub_prefix};

use super::{
    PAGE_SIZE,
    revocation::{DriverFlush, Revocation},
};

const BASE: usize = GuestRam::for_role(GuestRole::Application).base;
const PAGES: usize = GUEST_SIZE / PAGE_SIZE;

enum Phase {
    Live,
    Pending(Revocation),
    Scrubbing(usize),
    Scrubbed,
    Taken,
}

pub(crate) struct EagerRetirement(Phase);
pub(crate) struct ScrubbedAppRam(());

impl EagerRetirement {
    pub(crate) const fn new() -> Self {
        Self(Phase::Live)
    }

    pub(crate) fn detached(&mut self) {
        if matches!(self.0, Phase::Live) {
            self.0 = Phase::Pending(Revocation::Pending);
        }
    }

    pub(crate) fn request(&self, role: GuestRole) -> Option<DriverFlush> {
        match &self.0 {
            Phase::Pending(revocation) => revocation.request(role),
            _ => None,
        }
    }

    pub(crate) fn observe(&mut self, request: Option<DriverFlush>, exit: u64) -> bool {
        if let Phase::Pending(revocation) = &mut self.0
            && revocation.observe(request, exit)
        {
            self.0 = Phase::Scrubbing(0);
            return true;
        }
        false
    }

    pub(crate) fn scrub(&mut self, mut clear: impl FnMut(usize)) -> Option<usize> {
        let Phase::Scrubbing(cursor) = &mut self.0 else {
            return None;
        };
        let completed = scrub_prefix(cursor, PAGES, |index| clear(BASE + index * PAGE_SIZE));
        if completed.is_some() {
            self.0 = Phase::Scrubbed;
        }
        completed
    }

    pub(crate) fn take(&mut self) -> Option<ScrubbedAppRam> {
        if !matches!(self.0, Phase::Scrubbed) {
            return None;
        }
        self.0 = Phase::Taken;
        Some(ScrubbedAppRam(()))
    }
}

#[cfg(test)]
#[test]
fn requires_driver_execution_and_a_full_scrub_before_the_single_handoff() {
    use crate::memory::FRAME_SCRUB_BATCH;

    let mut state = EagerRetirement::new();
    assert!(state.request(GuestRole::Driver).is_none());
    assert_eq!(state.scrub(|_| panic!("live App memory")), None);
    state.detached();
    assert!(state.request(GuestRole::Application).is_none());
    assert!(!state.observe(None, 0x78));
    assert!(!state.observe(state.request(GuestRole::Driver), 0x60));
    assert_eq!(state.scrub(|_| panic!("unconfirmed flush")), None);
    assert!(state.observe(state.request(GuestRole::Driver), 0x78));

    let mut index = 0;
    while index < PAGES {
        assert!(state.take().is_none());
        let end = (index + FRAME_SCRUB_BATCH).min(PAGES);
        let complete = state.scrub(|address| {
            assert_eq!(address, BASE + index * PAGE_SIZE);
            assert!(index < end);
            index += 1;
        });
        assert_eq!(index, end);
        assert_eq!(complete, (end == PAGES).then_some(PAGES));
    }
    assert!(state.take().is_some());
    state.detached();
    assert!(state.take().is_none());
    assert_eq!(state.scrub(|_| panic!("released App memory")), None);
}
