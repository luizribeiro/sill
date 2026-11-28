use super::{
    ScratchFile, Volume,
    mailbox_operation::{MAX_PAYLOAD, execute},
};

#[test]
fn executes_legal_io_and_preserves_payload_on_error() {
    let (scratch, file) = ScratchFile::create(MAX_PAYLOAD as u64 + 2);
    let mut volume = Volume::new(file, 1, MAX_PAYLOAD as u64).unwrap();
    let mut payload = [0xa5; MAX_PAYLOAD];
    let mut bounce = [0; MAX_PAYLOAD];
    let mut run = |op, offset, len, volume: &mut Volume, payload: &mut [u8; MAX_PAYLOAD]| {
        // SAFETY: The buffers are separate and the payload contains MAX_PAYLOAD bytes.
        unsafe { execute(volume, op, offset, len, payload.as_mut_ptr(), &mut bounce) }
    };
    assert!(run(1, 0, MAX_PAYLOAD, &mut volume, &mut payload));
    assert!(run(4, 0, 0, &mut volume, &mut payload));
    let mut whole = Volume::new(scratch.reopen(), 0, MAX_PAYLOAD as u64 + 2).unwrap();
    let right_neighbor = MAX_PAYLOAD as u64 + 1;
    for offset in [0, right_neighbor] {
        let mut neighbor = [0xff];
        whole.read(offset, &mut neighbor).unwrap();
        assert_eq!(neighbor, [0]);
    }
    drop(whole);
    for (op, offset, len) in [
        (1, 0, MAX_PAYLOAD + 1),
        (1, 1, MAX_PAYLOAD),
        (0, u64::MAX, 1),
        (4, 0, 1),
        (4, 1, 0),
        (99, 0, 0),
    ] {
        assert!(!run(op, offset, len, &mut volume, &mut payload));
    }
    drop(volume);
    let mut volume = Volume::new(scratch.reopen(), 1, MAX_PAYLOAD as u64).unwrap();
    payload.fill(0);
    assert!(run(0, 0, MAX_PAYLOAD, &mut volume, &mut payload));
    assert_eq!(payload, [0xa5; MAX_PAYLOAD]);
    scratch.reopen().set_len(2).unwrap();
    payload.fill(0xcc);
    assert!(!run(0, 0, MAX_PAYLOAD, &mut volume, &mut payload));
    assert_eq!(payload, [0xcc; MAX_PAYLOAD]);
    // SAFETY: The payload has at least four bytes and does not alias bounce.
    assert!(!unsafe { execute(&mut volume, 1, 0, 5, payload.as_mut_ptr(), &mut bounce[..4]) });
}
