const INDEX: u16 = 0x70;
const DATA: u16 = 0x71;

pub(super) struct Rtc {
    index: u8,
}

impl Rtc {
    pub(super) const fn unavailable() -> Self {
        Self { index: 0 }
    }

    pub(super) fn read(&self, port: u16) -> Option<u8> {
        match port {
            INDEX => Some(self.index),
            // Status A reports no update in progress. Status D reports invalid time.
            DATA => Some(match self.index & 0x7f {
                0x0a..=0x0d => 0,
                _ => u8::MAX,
            }),
            _ => None,
        }
    }

    pub(super) fn write(&mut self, port: u16, value: u8) -> bool {
        match port {
            INDEX => self.index = value,
            DATA => {}
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
#[test]
fn locked_rtc_reports_no_update_or_valid_time_and_owns_its_index() {
    let mut guest = Rtc::unavailable();
    let peer = Rtc::unavailable();
    for index in 0..=u8::MAX {
        assert!(guest.write(INDEX, index));
        assert_eq!(guest.read(INDEX), Some(index));
        let status = matches!(index & 0x7f, 0x0a..=0x0d);
        let expected = if status { 0 } else { u8::MAX };
        assert_eq!(guest.read(DATA), Some(expected));
        assert!(guest.write(DATA, !expected));
        assert_eq!(guest.read(DATA), Some(expected));
        assert_eq!(peer.read(INDEX), Some(0));
        assert_eq!(peer.read(DATA), Some(u8::MAX));
    }
    assert!(!guest.write(0x72, 0x0a));
    assert_eq!(guest.read(0x72), None);
}
