use super::*;

#[test]
fn publishes_full_write_and_releases_it_after_acknowledgment() {
    let shared = MailboxMemory::new();
    assert_eq!(core::mem::size_of_val(&shared), MAILBOX_SIZE);
    assert_eq!(MAILBOX_SIZE, CONTROL_SIZE + PAYLOAD_SIZE);
    let mut transport = Mailbox::new(&shared);
    let request = Request::Write {
        offset: 512,
        len: PAYLOAD_SIZE,
    };
    let input = [0xa5; PAYLOAD_SIZE];
    assert_eq!(transport.poll(&mut []), Ok(Poll::Idle));
    transport.submit(request, Some(&input)).unwrap();
    assert_eq!(transport.poll(&mut []), Ok(Poll::Pending));
    assert_eq!(transport.submit(Request::Flush, None), Err(Error::Busy));
    assert_eq!(
        published_header(&shared),
        Header {
            op: 1,
            ticket: 1,
            offset: 512,
            len: PAYLOAD_SIZE as u32,
        }
    );
    let mut received = [0; PAYLOAD_SIZE];
    shared.read_payload(&mut received);
    assert_eq!(received, input);
    respond(&shared, 0, &[]);
    assert_eq!(transport.poll(&mut []), Ok(Poll::Ack));
    assert_eq!(transport.poll(&mut []), Ok(Poll::Idle));
}

#[test]
fn consumes_a_matched_read_response() {
    let shared = MailboxMemory::new();
    let mut transport = Mailbox::new(&shared);
    let mut output = [0; DATA_LEN];
    transport.submit(read_sector(1024), None).unwrap();
    respond(&shared, 0, &[0x31; DATA_LEN]);
    assert_eq!(transport.poll(&mut output), Ok(Poll::Read(DATA_LEN)));
    assert_eq!(output, [0x31; DATA_LEN]);
}
