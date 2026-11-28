use super::*;

#[test]
fn rejects_malformed_requests() {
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
            request::header(request, payload, 1),
            Err(Error::InvalidRequest)
        );
    }
    assert_eq!(request::header(read_sector(0), None, 1).unwrap().ticket, 1);
}
