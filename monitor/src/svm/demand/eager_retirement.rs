use crate::memory::{GUEST_SIZE, GuestRam, GuestRole, scrub_prefix};

use super::{
    PAGE_SIZE,
    revocation::{DriverFlush, Revocation},
};

const BASE: usize = GuestRam::for_role(GuestRole::Application).base;
const PAGES: usize = GUEST_SIZE / PAGE_SIZE;

enum Phase {
    Live,
    Reserved,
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

    pub(crate) const fn reserve_until_reboot() -> Self {
        Self(Phase::Reserved)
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

#[cfg(test)]
#[test]
fn reservation_survives_detachment_and_driver_progress() {
    let mut state = EagerRetirement::reserve_until_reboot();
    state.detached();
    for exit in [0x72, 0x78, 0x60, 0x7f, u64::MAX] {
        let request = state.request(GuestRole::Driver);
        assert!(request.is_none());
        assert!(!state.observe(request, exit));
        assert_eq!(state.scrub(|_| panic!("reserved Application RAM")), None);
        assert!(state.take().is_none());
    }
}

#[cfg(kani)]
#[kani::proof]
fn reserved_ram_stays_reserved_under_any_retirement_operation() {
    let mut state = EagerRetirement::reserve_until_reboot();
    match kani::any::<u8>() {
        0 => state.detached(),
        1 => {
            let role = match kani::any::<u8>() {
                0 => GuestRole::Driver,
                1 => GuestRole::Application,
                2 => GuestRole::ApplicationPeer,
                _ => GuestRole::Single,
            };
            assert!(state.request(role).is_none());
        }
        2 => {
            let request = if kani::any() {
                Revocation::Pending.request(GuestRole::Driver)
            } else {
                None
            };
            assert!(!state.observe(request, kani::any()));
        }
        3 => {
            let scrubbed = state.scrub(|_| panic!("reserved Application RAM"));
            assert!(scrubbed.is_none());
        }
        _ => {
            assert!(state.take().is_none());
        }
    }
    assert!(matches!(state.0, Phase::Reserved));
}
