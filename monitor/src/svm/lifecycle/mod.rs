#[cfg(any(kani, test))]
mod entry_failure_contract;
mod slots;
mod state;
mod wire;

#[cfg(kani)]
mod proofs;

use self::state::{Event, Failure, State, StopReason};
use self::wire::{Access, Command, REPLACEMENT_ID, VM_ID};
pub(super) use slots::Slots;

const ABI_VERSION: u32 = 1;
const ACCEPTED: u32 = 1;
const INVALID_COMMAND: u32 = 2;
const INVALID_STATE: u32 = 3;

pub(super) struct Lifecycle {
    state: State,
    reply: u32,
    id: u8,
}

impl Lifecycle {
    pub(super) const fn new() -> Self {
        Self {
            state: State::Empty,
            reply: ABI_VERSION,
            id: VM_ID,
        }
    }

    pub(super) const fn replacement() -> Self {
        Self {
            id: REPLACEMENT_ID,
            ..Self::new()
        }
    }

    pub(super) fn wants_replacement(
        &self,
        driver: bool,
        port: u16,
        width: u8,
        input: bool,
        word: u32,
    ) -> bool {
        self.id == VM_ID
            && matches!(self.state, State::Stopped(_) | State::Failed(_))
            && wire::decode(driver, port, width, input, word)
                == Some(Access::Command(Command::Create))
    }

    pub(super) fn runnable(&self) -> bool {
        self.state.runnable()
    }

    pub(super) fn prepare_failed(&mut self) {
        self.state.apply(Event::PrepareFailed);
    }

    pub(super) fn storage_startup_expired(&mut self) {
        self.state.apply(Event::StorageStartupExpired);
    }

    pub(super) fn waiting_for_first_entry(&self) -> bool {
        matches!(self.state, State::Empty | State::Starting)
    }

    pub(super) fn record_entry(&mut self, valid: bool) {
        self.state.apply(if valid {
            Event::Entered
        } else {
            Event::EntryFailed
        });
    }

    pub(super) fn record_exit(&mut self, shutdown: bool) {
        self.state.apply(if shutdown {
            Event::GuestShutdown
        } else {
            Event::GuestFailed
        });
    }

    pub(super) fn access(
        &mut self,
        driver: bool,
        port: u16,
        width: u8,
        input: bool,
        word: u32,
    ) -> Option<u32> {
        Some(match wire::decode(driver, port, width, input, word)? {
            Access::ReadReply => self.reply,
            Access::ReadStatus => self.status(),
            Access::Command(command) => {
                let (result, id) = match command {
                    Command::Create if self.state.apply(Event::Create) => (ACCEPTED, self.id),
                    Command::Stop(id) if id == self.id && self.state.apply(Event::Stop) => {
                        (ACCEPTED, id)
                    }
                    Command::Invalid => (INVALID_COMMAND, 0),
                    _ => (INVALID_STATE, 0),
                };
                self.reply = ABI_VERSION | (result << 8) | (u32::from(id) << 16);
                0
            }
        })
    }

    fn status(&self) -> u32 {
        let (state, id, reason) = match self.state {
            State::Empty => (0, 0, 0),
            State::Starting => (1, self.id, 0),
            State::Running => (2, self.id, 0),
            State::Stopped(StopReason::Operator) => (3, self.id, 1),
            State::Stopped(StopReason::GuestShutdown) => (3, self.id, 2),
            State::Failed(Failure::Prepare) => (4, 0, 1),
            State::Failed(Failure::Entry) => (4, self.id, 2),
            State::Failed(Failure::GuestExit) => (4, self.id, 3),
            State::Failed(Failure::StorageStartup) => (4, self.id, 4),
        };
        ABI_VERSION | (state << 8) | (u32::from(id) << 16) | (reason << 24)
    }
}

#[cfg(test)]
#[test]
fn register_transactions_report_the_slot_state_and_keep_the_same_id() {
    let mut lifecycle = Lifecycle::new();
    let command = wire::COMMAND_PORT;
    let status = wire::STATUS_PORT;
    let read = |device: &mut Lifecycle, port| device.access(true, port, 4, true, 0).unwrap();
    assert_eq!(read(&mut lifecycle, status), 1);
    assert_eq!(lifecycle.access(false, command, 4, false, 1), None);
    assert_eq!(lifecycle.access(true, command, 4, false, 0x0101), Some(0));
    assert_eq!(read(&mut lifecycle, command), 0x0201);
    assert_eq!(read(&mut lifecycle, status), 1);

    assert_eq!(lifecycle.access(true, command, 4, false, 1), Some(0));
    assert_eq!(read(&mut lifecycle, command), 0x0001_0101);
    assert_eq!(read(&mut lifecycle, status), 0x0001_0101);
    assert!(lifecycle.state.apply(Event::Entered));
    assert_eq!(read(&mut lifecycle, status), 0x0001_0201);
    assert_eq!(lifecycle.access(false, command, 4, false, 0x0102), None);
    assert_eq!(read(&mut lifecycle, command), 0x0001_0101);
    assert_eq!(lifecycle.access(true, command, 4, false, 1), Some(0));
    assert_eq!(read(&mut lifecycle, command), 0x0301);
    assert_eq!(read(&mut lifecycle, status), 0x0001_0201);

    assert_eq!(lifecycle.access(true, command, 4, false, 0x0102), Some(0));
    assert_eq!(read(&mut lifecycle, command), 0x0001_0101);
    assert_eq!(read(&mut lifecycle, status), 0x0101_0301);
    assert_eq!(lifecycle.access(true, command, 4, false, 1), Some(0));
    assert_eq!(read(&mut lifecycle, command), 0x0301);
    assert_eq!(read(&mut lifecycle, status), 0x0101_0301);

    let mut failed = Lifecycle::new();
    assert!(failed.state.apply(Event::PrepareFailed));
    assert_eq!(read(&mut failed, status), 0x0100_0401);
}

#[cfg(test)]
#[test]
fn a_replacement_uses_its_own_stop_id() {
    let mut initial = Lifecycle::new();
    let port = wire::COMMAND_PORT;
    assert!(!initial.wants_replacement(true, port, 4, false, 1));
    initial.access(true, port, 4, false, 1).unwrap();
    initial.access(true, port, 4, false, 0x0102).unwrap();
    assert!(initial.wants_replacement(true, port, 4, false, 1));
    assert!(!initial.wants_replacement(false, port, 4, false, 1));
    assert!(!initial.wants_replacement(true, port, 4, true, 1));

    let mut replacement = Lifecycle::replacement();
    replacement.access(true, port, 4, false, 1).unwrap();
    replacement.access(true, port, 4, false, 0x0102).unwrap();
    assert!(replacement.runnable());
    replacement.access(true, port, 4, false, 0x0202).unwrap();
    assert!(!replacement.runnable());
    assert!(!replacement.wants_replacement(true, port, 4, false, 1));
}
