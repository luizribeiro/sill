#![allow(dead_code)]

#[path = "../src/svm/lifecycle/mod.rs"]
mod lifecycle;
#[path = "../src/svm/storage/startup.rs"]
mod startup;
#[path = "../src/svm/storage_admission.rs"]
mod storage_admission;

mod storage {
    pub(super) use super::startup::State as StartupState;
}

use lifecycle::Slots;
use storage_admission::{Update, advance, entry_allowed};

const COMMAND: u16 = 0x5e0;
const LIMIT: u64 = 2;

fn status(slots: &mut Slots, peer: bool) -> u32 {
    let port = if peer { 0x5e8 } else { 0x5e4 };
    slots.access(true, port, 4, true, 0).unwrap().0
}

fn command(slots: &mut Slots, peer: bool, operation: u32) {
    let id = u32::from(peer) + 1;
    slots.access(true, COMMAND, 4, false, (id << 8) | operation);
}

#[kani::proof]
fn a_sample_and_create_leave_the_other_slot_unchanged() {
    let peer = kani::any::<bool>();
    let managed = kani::any::<bool>();
    let created_first = kani::any::<bool>();
    let other_has_gate = kani::any::<bool>();
    let slot = usize::from(peer);
    let other = usize::from(!peer);
    let mut slots = Slots::new(true);
    let mut gates = [Some(0), Some(1)];
    if !other_has_gate {
        gates[other] = None;
    }
    if managed && kani::any::<bool>() {
        command(&mut slots, !peer, 1);
    }
    let other_before = (gates[other], status(&mut slots, !peer));
    if managed && created_first {
        command(&mut slots, peer, 1);
    }

    let start = kani::any::<u64>();
    let now = kani::any::<u64>();
    // The mailbox layout separates the addressed words before this sampling.
    let acknowledged = kani::any::<[u64; 2]>();
    let expired = now.wrapping_sub(start) >= LIMIT;
    let ready = !expired && acknowledged[slot] == startup::EPOCH;
    let mut stopped = false;
    let update = advance(
        peer,
        &mut gates,
        &mut stopped,
        managed.then_some(&mut slots),
        |&address| startup::state(start, now, LIMIT, acknowledged[address]),
    );
    assert_eq!(
        update,
        if expired {
            Update::Expired
        } else if ready {
            Update::Ready
        } else {
            Update::Waiting
        }
    );
    assert_eq!(stopped, expired);
    assert_eq!(
        entry_allowed(peer, stopped, managed.then_some(&slots), &gates),
        ready && (!managed || created_first)
    );
    if managed {
        command(&mut slots, peer, 1);
    }
    assert_eq!(
        entry_allowed(peer, stopped, managed.then_some(&slots), &gates),
        ready
    );
    assert_eq!((gates[other], status(&mut slots, !peer)), other_before);
    kani::cover!(now.wrapping_sub(start) == LIMIT && acknowledged[slot] == startup::EPOCH);
}

#[kani::proof]
fn an_operator_stop_stays_terminal_after_delayed_storage_and_create() {
    let peer = kani::any::<bool>();
    let ready_first = kani::any::<bool>();
    let mut slots = Slots::new(true);
    let mut gates = [Some(()), Some(())];
    let mut stopped = false;
    command(&mut slots, peer, 1);
    if ready_first {
        advance(peer, &mut gates, &mut stopped, Some(&mut slots), |()| {
            storage::StartupState::Ready
        });
        if kani::any::<bool>() {
            slots.get_mut(peer).unwrap().record_entry(true);
        }
    }
    let other = (gates[usize::from(!peer)], status(&mut slots, !peer));
    command(&mut slots, peer, 2);
    let terminal = status(&mut slots, peer);
    let update = advance(peer, &mut gates, &mut stopped, Some(&mut slots), |()| {
        panic!("a stopped slot must never sample its mailbox")
    });
    assert_eq!(
        update,
        if ready_first {
            Update::NoGate
        } else {
            Update::Cancelled
        }
    );
    command(&mut slots, peer, 1);
    assert!(!entry_allowed(peer, stopped, Some(&slots), &gates));
    assert_eq!(status(&mut slots, peer), terminal);
    assert_eq!(
        (gates[usize::from(!peer)], status(&mut slots, !peer)),
        other
    );
}

#[kani::proof]
fn a_guest_exit_closes_its_entry_gate_without_blocking_its_peer() {
    let peer: bool = kani::any();
    let shutdown: bool = kani::any();
    let stopped: bool = kani::any();
    let mut slots = Slots::new(true);
    let gates: [Option<()>; 2] = [None; 2];
    command(&mut slots, peer, 1);
    command(&mut slots, !peer, 1);
    slots.get_mut(peer).unwrap().record_entry(true);
    slots.get_mut(!peer).unwrap().record_entry(true);
    assert!(entry_allowed(peer, false, Some(&slots), &gates));
    assert!(entry_allowed(!peer, false, Some(&slots), &gates));
    let other = status(&mut slots, !peer);

    slots.get_mut(peer).unwrap().record_exit(shutdown);
    let id = u32::from(peer) + 1;
    let terminal = (if shutdown { 0x0200_0301 } else { 0x0300_0401 }) | (id << 16);
    assert_eq!(status(&mut slots, peer), terminal);
    assert!(!entry_allowed(peer, stopped, Some(&slots), &gates));
    command(&mut slots, peer, 1);
    assert_eq!(status(&mut slots, peer), terminal);
    command(&mut slots, peer, 2);
    assert_eq!(status(&mut slots, peer), terminal);
    assert!(!entry_allowed(peer, stopped, Some(&slots), &gates));
    assert_eq!(status(&mut slots, !peer), other);
    assert!(entry_allowed(!peer, false, Some(&slots), &gates));
}
