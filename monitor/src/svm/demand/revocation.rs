use crate::memory::GuestRole;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Revocation {
    Dormant,
    Pending,
    Observed,
}

pub(crate) struct DriverFlush(());

impl Revocation {
    pub(crate) fn detached(&mut self) {
        if *self == Self::Dormant {
            *self = Self::Pending;
        }
    }

    pub(crate) fn request(&self, role: GuestRole) -> Option<DriverFlush> {
        (*self == Self::Pending && role == GuestRole::Driver).then_some(DriverFlush(()))
    }

    pub(crate) fn observe(&mut self, request: Option<DriverFlush>, exit: u64) -> bool {
        // These instruction intercepts demonstrate guest execution.
        if *self == Self::Pending && request.is_some() && matches!(exit, 0x72 | 0x78) {
            *self = Self::Observed;
            return true;
        }
        false
    }
}

#[cfg(test)]
#[test]
fn only_a_subsequent_driver_instruction_exit_completes_revocation() {
    let mut state = Revocation::Dormant;
    assert!(state.request(GuestRole::Driver).is_none());
    state.detached();
    assert!(!state.observe(state.request(GuestRole::Application), 0x78));
    assert!(!state.observe(None, 0x72));
    for exit in [0x60, 0x400, 0x7f, u64::MAX] {
        assert!(!state.observe(state.request(GuestRole::Driver), exit));
    }
    assert_eq!(state, Revocation::Pending);
    assert!(state.observe(state.request(GuestRole::Driver), 0x78));
    assert_eq!(state, Revocation::Observed);
    state.detached();
    assert_eq!(state, Revocation::Observed);
    assert!(state.request(GuestRole::Driver).is_none());
}
