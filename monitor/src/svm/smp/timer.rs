#[derive(Clone, Copy)]
pub(super) struct Timer {
    initial: u32,
    config: u32,
    deadline: Option<u64>,
}

impl Timer {
    pub(super) const fn new() -> Self {
        Self {
            initial: 0,
            config: 0,
            deadline: None,
        }
    }

    pub(super) fn read(&self, reg: u64, now: u64) -> Option<u32> {
        Some(match reg {
            0x380 => self.initial,
            0x390 => self.remaining(now),
            0x3e0 => self.config,
            _ => return None,
        })
    }

    pub(super) fn write(&mut self, reg: u64, value: u32, now: u64) -> bool {
        match reg {
            0x380 => {
                self.initial = value;
                self.start(now, value);
            }
            0x3e0 => {
                let remaining = self.remaining(now);
                self.config = value & 0xb;
                self.start(now, remaining);
            }
            _ => return false,
        }
        true
    }

    pub(super) fn poll(&mut self, now: u64, lvt: u32) -> Option<u8> {
        let deadline = self.deadline?;
        if now < deadline {
            return None;
        }
        let period = u64::from(self.initial) * self.divisor();
        self.deadline = if lvt & (1 << 17) != 0 && period != 0 {
            Some(now.saturating_add(period - (now - deadline) % period))
        } else {
            None
        };
        (lvt & (1 << 16) == 0).then_some(lvt as u8)
    }

    fn divisor(&self) -> u64 {
        let encoding = (self.config & 3) | ((self.config & 8) >> 1);
        1 << ((encoding + 1) % 8)
    }

    fn start(&mut self, now: u64, count: u32) {
        self.deadline = (count != 0).then(|| now.saturating_add(u64::from(count) * self.divisor()));
    }

    fn remaining(&self, now: u64) -> u32 {
        self.deadline.map_or(0, |deadline| {
            deadline.saturating_sub(now).div_ceil(self.divisor()) as u32
        })
    }
}

#[cfg(test)]
#[test]
fn counts_down_expires_reloads_and_honors_mask() {
    let mut timer = Timer::new();
    assert_eq!(timer.read(0x390, 100), Some(0));
    assert!(timer.write(0x380, 12, 100));
    assert_eq!(timer.read(0x390, 119), Some(3));
    assert_eq!(timer.poll(123, 0x40), None);
    assert_eq!(timer.poll(124, 0x40), Some(0x40));
    assert_eq!(timer.poll(200, 0x40), None);
    assert!(timer.write(0x3e0, 0xb, 250));
    assert_eq!(timer.read(0x3e0, 250), Some(0xb));
    assert!(timer.write(0x380, 12, 250));
    assert_eq!(timer.poll(286, 0x30041), None);
    assert_eq!(timer.read(0x390, 286), Some(12));
    assert_eq!(timer.poll(298, 0x20041), Some(0x41));
    assert!(timer.write(0x380, 0, 300));
    assert_eq!(timer.poll(400, 0x20041), None);
}
