mod rejected;

use super::*;

const DATA_LEN: usize = 512;

fn read_sector(offset: u64) -> Request {
    Request::Read {
        offset,
        len: DATA_LEN,
    }
}
