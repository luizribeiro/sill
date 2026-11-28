use super::*;

#[test]
fn prevents_ticket_wrap() {
    let shared = MailboxMemory::new();
    let mut transport = Mailbox::new(&shared);
    transport.last_ticket = u64::MAX;
    assert_eq!(
        transport.submit(Request::Flush, None),
        Err(Error::TicketExhausted)
    );
    assert_eq!(transport.poll(&mut []), Ok(Poll::Idle));
    assert_eq!(shared.header().ticket, 0);
}
