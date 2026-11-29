use core::num::NonZeroU32;

use crate::memory::GuestRole;

#[derive(Clone, Copy)]
pub(super) struct FirmwareRole(GuestRole);

impl FirmwareRole {
    pub(super) const fn new(role: GuestRole) -> Option<Self> {
        match role {
            GuestRole::Single | GuestRole::Application => Some(Self(role)),
            GuestRole::Driver | GuestRole::ApplicationPeer => None,
        }
    }

    pub(super) const fn owner(self) -> GuestRole {
        self.0
    }

    pub(super) fn owns(self, candidate: GuestRole) -> bool {
        self.0 == candidate
    }

    pub(super) fn admitted(self, roles: &[GuestRole]) -> bool {
        match roles {
            [GuestRole::Single] => self.owns(GuestRole::Single),
            [GuestRole::Driver, GuestRole::Application] => self.owns(GuestRole::Application),
            _ => false,
        }
    }

    pub(super) fn asid(self) -> NonZeroU32 {
        NonZeroU32::new(self.0.slot() as u32 + 1).expect("firmware role ASID")
    }
}

#[cfg(any(test, kani))]
const ROLES: [GuestRole; 4] = [
    GuestRole::Single,
    GuestRole::Driver,
    GuestRole::Application,
    GuestRole::ApplicationPeer,
];

#[cfg(any(test, kani))]
fn verify(owner: GuestRole, candidate: GuestRole) {
    let selected = FirmwareRole::new(owner);
    let expected = matches!(owner, GuestRole::Single | GuestRole::Application);
    assert_eq!(selected.is_some(), expected);
    if let Some(selected) = selected {
        assert_eq!(selected.owns(candidate), owner == candidate);
        assert_eq!(selected.owner(), owner);
        assert_eq!(
            selected.admitted(&[candidate]),
            owner == GuestRole::Single && owner == candidate
        );
        assert_eq!(
            selected.admitted(&[GuestRole::Driver, candidate]),
            owner == GuestRole::Application && owner == candidate,
        );
        assert!(!selected.admitted(&[GuestRole::Application, GuestRole::Driver]));
        let expected_asid = if owner == GuestRole::Single { 1 } else { 2 };
        assert_eq!(selected.asid().get(), expected_asid);
    }
}

#[cfg(test)]
#[test]
fn firmware_routing_uses_exact_roles_even_when_slot_zero_is_shared() {
    for owner in ROLES {
        for candidate in ROLES {
            verify(owner, candidate);
        }
    }
}

#[cfg(kani)]
#[kani::proof]
fn exact_firmware_role_admission_routing_and_asid() {
    let owner = kani::any::<u8>() & 3;
    let candidate = kani::any::<u8>() & 3;
    verify(ROLES[usize::from(owner)], ROLES[usize::from(candidate)]);
}
