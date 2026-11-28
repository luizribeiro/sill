use super::*;

#[test]
fn rejects_malformed_requests_before_publication() {
    let shared = MailboxMemory::new();
    let mut transport = Mailbox::new(&shared);
    let data = [0x10; DATA_LEN];
    for (request, payload) in [
        (Request::Flush, Some(&data[..])),
        (read_sector(0), Some(&data[..])),
        (read_sector(1), None),
        (read_sector(u64::MAX - 511), None),
        (
            Request::Read {
                offset: 0,
                len: PAYLOAD_SIZE + DATA_LEN,
            },
            None,
        ),
        (Request::Read { offset: 0, len: 1 }, None),
        (
            Request::Write {
                offset: 0,
                len: DATA_LEN,
            },
            None,
        ),
        (
            Request::Write {
                offset: 0,
                len: DATA_LEN,
            },
            Some(&data[..8]),
        ),
    ] {
        assert_eq!(
            transport.submit(request, payload),
            Err(Error::InvalidRequest)
        );
        assert_eq!(transport.poll(&mut []), Ok(Poll::Idle));
        assert_eq!(shared.header().ticket, 0);
    }
    transport.submit(read_sector(0), None).unwrap();
    assert_eq!(published_header(&shared).ticket, 1);
}

#[test]
fn allows_retry_after_insufficient_output_without_releasing_slot() {
    let shared = MailboxMemory::new();
    let mut transport = Mailbox::new(&shared);
    let mut output = [0xaa; DATA_LEN + 1];
    transport.submit(read_sector(0), None).unwrap();
    respond(&shared, 0, &[0x89; DATA_LEN]);
    assert_eq!(transport.poll(&mut output[..8]), Err(Error::OutputTooSmall));
    assert_eq!(transport.submit(Request::Flush, None), Err(Error::Busy));
    assert_eq!(output, [0xaa; DATA_LEN + 1]);

    assert_eq!(transport.poll(&mut output), Ok(Poll::Read(DATA_LEN)));
    assert_eq!(output[..DATA_LEN], [0x89; DATA_LEN]);
    assert_eq!(output[DATA_LEN], 0xaa);
}

#[test]
fn rejects_corrupt_response_geometry_or_status_without_copying() {
    let shared = MailboxMemory::new();
    let mut transport = Mailbox::new(&shared);
    let mut output = [0xaa; DATA_LEN];
    transport.submit(read_sector(0), None).unwrap();
    let header = published_header(&shared);
    shared.write_header(Header {
        len: DATA_LEN as u32 - 1,
        ..header
    });
    respond(&shared, 0, &[0x33; DATA_LEN]);
    assert_eq!(transport.poll(&mut output), Err(Error::MalformedResponse));
    assert_eq!(output, [0xaa; DATA_LEN]);
    assert_eq!(transport.poll(&mut []), Ok(Poll::Idle));

    transport.submit(read_sector(0), None).unwrap();
    respond(&shared, 17, &[0x33; DATA_LEN]);
    assert_eq!(transport.poll(&mut output), Err(Error::MalformedResponse));
    assert_eq!(output, [0xaa; DATA_LEN]);
    assert_eq!(transport.poll(&mut []), Ok(Poll::Idle));
}
