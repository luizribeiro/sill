use super::*;

#[test]
fn cancel_keeps_the_driver_lease_and_rejects_stale_response_for_next_operation() {
    let shared = MailboxMemory::new();
    let mut transport = Mailbox::new(&shared);
    let mut output = [0xaa; DATA_LEN];
    transport.submit(read_sector(512), None).unwrap();
    let old_header = published_header(&shared);
    transport.cancel();
    assert_eq!(transport.poll(&mut output), Ok(Poll::Pending));
    assert_eq!(transport.submit(Request::Flush, None), Err(Error::Busy));
    assert_eq!(published_header(&shared), old_header);

    respond(&shared, 0, &[0x44; DATA_LEN]);
    assert_eq!(transport.poll(&mut []), Ok(Poll::Canceled));
    transport.submit(read_sector(512), None).unwrap();
    assert_ne!(published_header(&shared).ticket, old_header.ticket);
    shared.write_header(old_header);
    respond(&shared, 0, &[0x45; DATA_LEN]);
    assert_eq!(transport.poll(&mut output), Err(Error::MalformedResponse));
    assert_eq!(output, [0xaa; DATA_LEN]);

    transport.submit(read_sector(512), None).unwrap();
    respond(&shared, 0, &[0x99; DATA_LEN]);
    assert_eq!(transport.poll(&mut output), Ok(Poll::Read(DATA_LEN)));
    assert_eq!(output, [0x99; DATA_LEN]);
}

#[test]
fn faults_do_not_publish_idle_while_driver_ownership_is_unknown() {
    let shared = MailboxMemory::new();
    let mut transport = Mailbox::new(&shared);
    transport.submit(Request::Flush, None).unwrap();
    shared.state.store(49u32.to_le(), Ordering::Release);
    assert_eq!(transport.poll(&mut []), Err(Error::UnexpectedState(49)));
    assert_eq!(u32::from_le(shared.state.load(Ordering::Acquire)), 49);
    assert_eq!(transport.submit(Request::Flush, None), Err(Error::Busy));
}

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
