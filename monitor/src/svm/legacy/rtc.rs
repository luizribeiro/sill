use core::num::NonZeroU64;

#[path = "rtc/calendar.rs"]
mod calendar;
#[path = "rtc/clock.rs"]
mod clock;

const INDEX: u16 = 0x70;
const DATA: u16 = 0x71;
const KIB: u64 = 1 << 10;
const MIB: u64 = 1 << 20;

pub(super) struct Rtc {
    index: u8,
    firmware: Option<FirmwareRtc>,
}

struct FirmwareRtc {
    ram_bytes: u64,
    clock: clock::Clock,
}

impl Rtc {
    pub(super) const fn unavailable() -> Self {
        Self {
            index: 0,
            firmware: None,
        }
    }

    pub(super) fn firmware(ram_bytes: u64, rate: NonZeroU64, now: u64) -> Self {
        Self {
            index: 0,
            firmware: Some(FirmwareRtc {
                ram_bytes,
                clock: clock::Clock::new(rate, now),
            }),
        }
    }

    pub(super) fn read(&self, port: u16, now: impl FnOnce() -> u64) -> Option<u8> {
        match port {
            INDEX => Some(self.index),
            DATA => {
                let index = self.index & 0x7f;
                Some(match &self.firmware {
                    Some(firmware) => firmware
                        .clock
                        .read(index, now())
                        .or_else(|| memory_byte(firmware.ram_bytes, index))
                        .unwrap_or(0xff),
                    None if matches!(index, 0x0a..=0x0d) => 0,
                    None => 0xff,
                })
            }
            _ => None,
        }
    }

    pub(super) fn write(&mut self, port: u16, value: u8, now: impl FnOnce() -> u64) -> bool {
        match port {
            INDEX => self.index = value,
            DATA => {
                if let Some(firmware) = &mut self.firmware {
                    firmware.clock.write(self.index & 0x7f, value, now());
                }
            }
            _ => return false,
        }
        true
    }
}

fn memory_byte(bytes: u64, index: u8) -> Option<u8> {
    let (units, lane) = match index {
        0x15..=0x16 => ((bytes / KIB).min(640), index - 0x15),
        0x17..=0x18 => (bytes.saturating_sub(MIB) / KIB, index - 0x17),
        0x30..=0x31 => (bytes.saturating_sub(MIB) / KIB, index - 0x30),
        0x34..=0x35 => (bytes.saturating_sub(16 * MIB) / (64 * KIB), index - 0x34),
        0x5b..=0x5d => return Some(0),
        _ => return None,
    };
    Some((units.min(u64::from(u16::MAX)) as u16).to_le_bytes()[usize::from(lane)])
}

#[cfg(test)]
#[test]
fn locked_rtc_reports_no_update_or_valid_time_and_owns_its_index() {
    let mut guest = Rtc::unavailable();
    let peer = Rtc::unavailable();
    for index in 0..=u8::MAX {
        assert!(guest.write(INDEX, index, || 0));
        assert_eq!(guest.read(INDEX, || 0), Some(index));
        let status = matches!(index & 0x7f, 0x0a..=0x0d);
        let expected = if status { 0 } else { u8::MAX };
        assert_eq!(guest.read(DATA, || 0), Some(expected));
        assert!(guest.write(DATA, !expected, || 0));
        assert_eq!(guest.read(DATA, || 0), Some(expected));
        assert_eq!(peer.read(INDEX, || 0), Some(0));
        assert_eq!(peer.read(DATA, || 0), Some(u8::MAX));
    }
    assert!(!guest.write(0x72, 0x0a, || 0));
    assert_eq!(guest.read(0x72, || 0), None);
}

#[cfg(test)]
#[test]
fn firmware_memory_fields_are_read_only_and_match_the_guest_extent() {
    for (bytes, base, extended, high) in [
        (256 * KIB, 256u16, 0u16, 0u16),
        (20 * MIB, 640, 19 * 1024, 64),
        (256 * MIB, 640, u16::MAX, 0x0f00),
    ] {
        let mut rtc = Rtc::firmware(bytes, NonZeroU64::MIN, 0);
        for (index, expected) in [
            (0x15, base),
            (0x17, extended),
            (0x30, extended),
            (0x34, high),
        ] {
            for (lane, byte) in expected.to_le_bytes().into_iter().enumerate() {
                assert!(rtc.write(INDEX, (index + lane as u8) | 0x80, || 0));
                assert!(rtc.write(DATA, !byte, || 0));
                assert_eq!(rtc.read(DATA, || 0), Some(byte));
            }
        }
        for index in 0x5b..=0x5d {
            assert!(rtc.write(INDEX, index, || 0));
            assert_eq!(rtc.read(DATA, || 0), Some(0));
        }
        assert!(rtc.write(INDEX, 0x36, || 0));
        assert_eq!(rtc.read(DATA, || 0), Some(0xff));
    }
}
