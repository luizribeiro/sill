use super::{
    lifecycle::{Lifecycle, Slots},
    storage::StartupState,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Update {
    NoGate,
    Waiting,
    Ready,
    Expired,
    Cancelled,
}

pub(super) fn advance<T>(
    peer: bool,
    gates: &mut [Option<T>; 2],
    stopped: &mut bool,
    lifecycle: Option<&mut Slots>,
    observe: impl FnOnce(&T) -> StartupState,
) -> Update {
    let pending = &mut gates[usize::from(peer)];
    let Some(gate) = pending.as_ref() else {
        return Update::NoGate;
    };
    let lifecycle = lifecycle.and_then(|slots| slots.get_mut(peer));
    if lifecycle
        .as_ref()
        .is_some_and(|slot| !slot.waiting_for_first_entry())
    {
        *pending = None;
        return Update::Cancelled;
    }
    match observe(gate) {
        StartupState::Waiting => Update::Waiting,
        StartupState::Ready => {
            *pending = None;
            Update::Ready
        }
        StartupState::Expired => {
            *pending = None;
            *stopped = true;
            if let Some(slot) = lifecycle {
                slot.storage_startup_expired();
            }
            Update::Expired
        }
    }
}

pub(super) fn entry_allowed<T>(
    peer: bool,
    stopped: bool,
    lifecycle: Option<&Slots>,
    gates: &[Option<T>; 2],
) -> bool {
    !stopped
        && gates[usize::from(peer)].is_none()
        && lifecycle.is_none_or(|slots| slots.get(peer).is_some_and(Lifecycle::runnable))
}

#[cfg(test)]
#[test]
fn expired_unmanaged_gate_stays_closed_while_its_peer_can_start() {
    let mut gates = [Some(()), Some(())];
    let mut stopped = [false; 2];
    assert_eq!(
        advance(false, &mut gates, &mut stopped[0], None, |_| {
            StartupState::Expired
        }),
        Update::Expired
    );
    assert_eq!(
        advance(true, &mut gates, &mut stopped[1], None, |_| {
            StartupState::Ready
        }),
        Update::Ready
    );
    assert!(!entry_allowed(false, stopped[0], None, &gates));
    assert!(entry_allowed(true, stopped[1], None, &gates));
}
