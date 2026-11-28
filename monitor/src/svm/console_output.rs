const CAPACITY: usize = 1024;
const POLL_BUDGET: usize = 32;

pub(super) struct ConsoleOutput {
    bytes: [u8; CAPACITY],
    first: usize,
    len: usize,
}

impl ConsoleOutput {
    pub(super) const fn new() -> Self {
        Self {
            bytes: [0; CAPACITY],
            first: 0,
            len: 0,
        }
    }

    pub(super) fn push(&mut self, byte: u8) {
        if self.len < CAPACITY {
            self.bytes[(self.first + self.len) % CAPACITY] = byte;
            self.len += 1;
        }
    }

    pub(super) fn poll(&mut self, mut try_write: impl FnMut(u8) -> bool) {
        for _ in 0..self.len.min(POLL_BUDGET) {
            if !try_write(self.bytes[self.first]) {
                break;
            }
            self.first = (self.first + 1) % CAPACITY;
            self.len -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_stalled_output_and_drains_in_order_across_wrap() {
        let mut queue = ConsoleOutput::new();
        for _ in 0..CAPACITY {
            queue.push(b'a');
        }
        queue.push(b'!');
        let mut attempts = 0;
        queue.poll(|_| {
            attempts += 1;
            false
        });
        assert_eq!(attempts, 1);
        assert_eq!(queue.len, CAPACITY);

        let mut output = Vec::new();
        let mut send = |byte| {
            output.push(byte);
            true
        };
        queue.poll(&mut send);
        assert_eq!(queue.len, CAPACITY - POLL_BUDGET);
        queue.push(b'b');
        while queue.len != 0 {
            queue.poll(&mut send);
        }
        assert_eq!(&output[..CAPACITY], &[b'a'; CAPACITY]);
        assert_eq!(&output[CAPACITY..], b"b");
    }
}
