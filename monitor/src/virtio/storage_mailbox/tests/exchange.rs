use super::*;

#[test]
fn publishes_full_write() {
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
}
