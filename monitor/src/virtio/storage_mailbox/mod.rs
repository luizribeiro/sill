mod request;
mod tests;
mod wire;

use super::block_request::Request;
use wire::{Header, PAYLOAD_SIZE};

#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    InvalidRequest,
}

#[test]
fn starts_with_the_expected_idle_wire_layout() {
    let shared = wire::MailboxMemory::new();
    assert_eq!(size_of_val(&shared), wire::MAILBOX_SIZE);
    let state = shared.state.load(core::sync::atomic::Ordering::Acquire);
    assert_eq!(state, wire::IDLE);
}
