pub struct IoExit {
    pub port: u16,
    pub width: u8,
    pub input: bool,
}

impl IoExit {
    pub fn decode(info: u64) -> Option<Self> {
        let width = ((info >> 4) & 7) as u8;
        if info & (1 << 2) != 0 || !matches!(width, 1 | 2 | 4) {
            return None;
        }
        Some(Self {
            port: (info >> 16) as u16,
            width,
            input: info & 1 != 0,
        })
    }

    pub fn input_register(&self, previous: u64, value: u32) -> u64 {
        match self.width {
            1 => (previous & !0xff) | u64::from(value as u8),
            2 => (previous & !0xffff) | u64::from(value as u16),
            _ => u64::from(value),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::IoExit;

    #[test]
    fn preserves_the_upper_register_for_narrow_port_reads() {
        for (width, expected) in [(1, 0xfeed_0078), (2, 0xfeed_5678), (4, 0x1234_5678)] {
            let io = IoExit::decode(0x03f8_0001 | (width << 4)).unwrap();
            assert_eq!(io.port, 0x3f8);
            assert!(io.input);
            assert_eq!(io.input_register(0xfeed_0000, 0x1234_5678), expected);
        }
    }

    #[test]
    fn rejects_string_io_and_invalid_sizes() {
        assert!(IoExit::decode(0x03f8_0014).is_none());
        assert!(IoExit::decode(0x03f8_0030).is_none());
    }
}
