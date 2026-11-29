#[path = "../../src/svm/storage/startup.rs"]
mod startup;

use super::{Guest, MAILBOX_SIZE, Mailbox, MailboxMemory, NonNull, SECTOR, STATUS, connect};

const IMAGE: u64 = 7;
const LIMIT: u64 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Admission {
    Pending,
    Admitted,
    Expired,
}

impl Admission {
    // Models the scheduler latch. Only the pending slot calls the real gate.
    fn sample(self, start: u64, now: u64, memory: &MailboxMemory) -> Self {
        if self != Self::Pending {
            return self;
        }
        match startup::state(start, now, LIMIT, memory.acknowledged_epoch()) {
            startup::State::Waiting => Self::Pending,
            startup::State::Ready => Self::Admitted,
            startup::State::Expired => Self::Expired,
        }
    }
}

#[test]
fn the_startup_gate_admits_only_a_claim_observed_before_the_deadline() {
    for start in [0u64, u64::MAX - 1] {
        for elapsed in 0..=LIMIT + 1 {
            for claim_first in [false, true] {
                let now = start.wrapping_add(elapsed);
                let memory = MailboxMemory::new();
                memory.offer_attachment(startup::EPOCH, IMAGE, 1024, false);
                let (mut driver, volume) = connect(&memory);
                if claim_first {
                    driver.claim_attachment(Some(IMAGE), &volume).unwrap();
                }
                let first = Admission::Pending.sample(start, now, &memory);
                let terminal = if elapsed < LIMIT {
                    Admission::Admitted
                } else {
                    Admission::Expired
                };
                let expected = if !claim_first && elapsed < LIMIT {
                    Admission::Pending
                } else {
                    terminal
                };
                assert_eq!(
                    first, expected,
                    "elapsed={elapsed} claim_first={claim_first}"
                );

                if !claim_first {
                    driver.claim_attachment(Some(IMAGE), &volume).unwrap();
                }
                assert_eq!(memory.acknowledged_epoch(), startup::EPOCH);
                let latched = first.sample(start, now, &memory);
                assert_eq!(latched, terminal);
                assert_eq!(
                    latched.sample(start, start.wrapping_add(LIMIT + 1), &memory),
                    terminal
                );
            }
        }
    }
}

#[test]
fn a_replacement_cannot_take_over_the_claim_or_answer_an_old_request() {
    let memory = MailboxMemory::new();
    memory.offer_attachment(startup::EPOCH, IMAGE, 1024, false);
    let (mut driver, mut volume) = connect(&memory);
    driver.claim_attachment(Some(IMAGE), &volume).unwrap();
    assert_eq!(
        Admission::Pending.sample(0, LIMIT - 1, &memory),
        Admission::Admitted
    );
    let mut guest = Guest::new(&memory);
    guest.block.set_timeout_ticks(LIMIT);
    guest.request(0, 0, SECTOR);
    guest.block.poll(&mut guest.ram, 10).unwrap();
    drop(driver);

    // SAFETY: The original endpoint has exited and the mapping still lives.
    let mut replacement =
        unsafe { Mailbox::from_mapping(NonNull::from(&memory).cast(), MAILBOX_SIZE).unwrap() };
    assert!(replacement.claim_attachment(Some(IMAGE), &volume).is_err());
    assert_eq!(memory.acknowledged_epoch(), startup::EPOCH);
    assert!(!replacement.poll(&mut volume));
    guest.block.poll(&mut guest.ram, 10 + LIMIT - 1).unwrap();
    assert_eq!(guest.used(), 0);
    guest.block.poll(&mut guest.ram, 10 + LIMIT).unwrap();
    assert_eq!((guest.used(), guest.ram[STATUS]), (1, 1));
    assert!(!replacement.poll(&mut volume));
}

#[test]
fn acknowledgement_survives_service_exit_before_admission() {
    let memory = MailboxMemory::new();
    memory.offer_attachment(startup::EPOCH, IMAGE, 1024, false);
    let (mut driver, volume) = connect(&memory);
    driver.claim_attachment(Some(IMAGE), &volume).unwrap();
    drop(driver);
    assert_eq!(
        Admission::Pending.sample(0, LIMIT - 1, &memory),
        Admission::Admitted
    );
}
