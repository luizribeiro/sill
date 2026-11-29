const RESET: [u32; 10] = [
    0,
    0,
    u32::MAX,
    0xff,
    1 << 16,
    1 << 16,
    1 << 16,
    1 << 16,
    1 << 16,
    1 << 16,
];

#[derive(Clone, Copy)]
pub(super) struct LocalConfig([u32; 10]);

impl LocalConfig {
    pub(super) const fn new() -> Self {
        Self(RESET)
    }

    pub(super) fn read(&self, offset: u64) -> Option<u32> {
        let (index, _) = register(offset)?;
        Some(self.0[index])
    }

    pub(super) fn write(&mut self, offset: u64, value: u32) -> bool {
        let Some((index, mask)) = register(offset) else {
            return false;
        };
        self.0[index] = (value & mask) | (RESET[index] & !mask);
        true
    }

    pub(super) fn task_priority(&self) -> u32 {
        self.0[0]
    }

    pub(super) fn logical_id(&self) -> u32 {
        self.0[1] >> 24
    }

    pub(super) fn enabled(&self) -> bool {
        self.0[3] & (1 << 8) != 0
    }

    pub(super) fn timer(&self) -> u32 {
        self.0[4]
    }
}

fn register(offset: u64) -> Option<(usize, u32)> {
    Some(match offset {
        0x80 => (0, 0xff),
        0xd0 => (1, 0xff00_0000),
        0xe0 => (2, 0xf000_0000),
        0xf0 => (3, 0x1ff),
        0x320 => (4, 0x0003_00ff),
        0x330 => (5, 0x0001_07ff),
        0x340 => (6, 0x0001_07ff),
        0x350 => (7, 0x0001_a7ff),
        0x360 => (8, 0x0001_a7ff),
        0x370 => (9, 0x0001_00ff),
        _ => return None,
    })
}

#[cfg(test)]
#[test]
fn local_register_reads_and_writes_preserve_fixed_bits() {
    let mut local = LocalConfig::new();
    assert_eq!(local.timer(), 1 << 16);
    assert!(local.write(0x320, (1 << 18) | (1 << 17) | 0x40));
    assert_eq!(local.timer(), (1 << 17) | 0x40);
    assert!(!local.enabled());
    assert!(local.write(0xf0, u32::MAX));
    assert_eq!(local.read(0xf0), Some(0x1ff));
    assert!(local.enabled());
    assert!(local.write(0x80, 0xabcdef));
    assert_eq!(local.task_priority(), 0xef);
    assert!(local.write(0xd0, 0x12345678));
    assert_eq!(local.logical_id(), 0x12);
    assert!(local.write(0xe0, 0));
    assert_eq!(local.read(0xe0), Some(0x0fff_ffff));
    assert!(!local.write(0x81, 0));
    assert_eq!(local.read(0x81), None);
}
