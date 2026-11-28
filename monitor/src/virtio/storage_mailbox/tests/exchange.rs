use std::{thread, time::Instant};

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
fn observes_a_response_published_by_another_thread() {
    let payload = [0x31; DATA_LEN];
    let shared = MailboxMemory::new();
    let mut transport = Mailbox::new(&shared);
    let mut output = [0; DATA_LEN];
    const TIMEOUT: core::time::Duration = core::time::Duration::from_secs(3);
    thread::scope(|scope| {
        scope.spawn(|| {
            let started = Instant::now();
            while u32::from_le(shared.state.load(Ordering::Acquire)) == IDLE {
                assert!(started.elapsed() < TIMEOUT);
                thread::yield_now();
            }
            assert_eq!(
                published_header(&shared),
                Header {
                    op: 0,
                    ticket: 1,
                    offset: 1024,
                    len: DATA_LEN as u32,
                }
            );
            respond(&shared, 0, &payload);
        });
        transport.submit(read_sector(1024), None).unwrap();
        let started = Instant::now();
        loop {
            match transport.poll(&mut output).unwrap() {
                Poll::Pending => {
                    assert!(started.elapsed() < TIMEOUT);
                    thread::yield_now();
                }
                Poll::Read(DATA_LEN) => break,
                other => panic!("unexpected monitor state {other:?}"),
            }
        }
    });
    assert_eq!(output, payload);
}

#[test]
fn handles_flush_and_io_error_without_touching_output() {
    let shared = MailboxMemory::new();
    let mut transport = Mailbox::new(&shared);
    let mut output = [0xaa; DATA_LEN];
    transport.submit(Request::Flush, None).unwrap();
    assert_eq!(
        published_header(&shared),
        Header {
            op: 4,
            ticket: 1,
            offset: 0,
            len: 0
        }
    );
    respond(&shared, 0, &[]);
    assert_eq!(transport.poll(&mut output), Ok(Poll::Ack));

    transport.submit(read_sector(0), None).unwrap();
    respond(&shared, 1, &[0x43; DATA_LEN]);
    assert_eq!(transport.poll(&mut output), Ok(Poll::IoError));
    assert_eq!(output, [0xaa; DATA_LEN]);
}
