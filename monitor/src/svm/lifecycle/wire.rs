pub(super) const COMMAND_PORT: u16 = 0x5e0;
pub(super) const STATUS_PORT: u16 = 0x5e4;
pub(super) const VM_ID: u8 = 1;
pub(super) const REPLACEMENT_ID: u8 = 2;

const CREATE: u32 = 1;
const STOP: u32 = ((VM_ID as u32) << 8) | 2;
const STOP_REPLACEMENT: u32 = ((REPLACEMENT_ID as u32) << 8) | 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Command {
    Create,
    Stop(u8),
    Invalid,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Access {
    Command(Command),
    ReadReply,
    ReadStatus,
}

pub(super) fn decode(driver: bool, port: u16, width: u8, input: bool, word: u32) -> Option<Access> {
    if !driver || width != 4 {
        return None;
    }
    match (port, input) {
        (COMMAND_PORT, false) => Some(Access::Command(match word {
            CREATE => Command::Create,
            STOP => Command::Stop(VM_ID),
            STOP_REPLACEMENT => Command::Stop(REPLACEMENT_ID),
            _ => Command::Invalid,
        })),
        (COMMAND_PORT, true) => Some(Access::ReadReply),
        (STATUS_PORT, true) => Some(Access::ReadStatus),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_driver_dword_access_to_defined_registers() {
        assert_eq!(decode(true, 0x5e0, 4, true, 0), Some(Access::ReadReply));
        assert_eq!(decode(true, 0x5e4, 4, true, 0), Some(Access::ReadStatus));
        assert_eq!(
            decode(true, 0x5e0, 4, false, 1),
            Some(Access::Command(Command::Create))
        );
        assert_eq!(
            decode(true, 0x5e0, 4, false, 0x0102),
            Some(Access::Command(Command::Stop(VM_ID)))
        );
        assert_eq!(
            decode(true, 0x5e0, 4, false, 0x0202),
            Some(Access::Command(Command::Stop(REPLACEMENT_ID)))
        );
        for port in 0x5e0..=0x5e7 {
            for input in [false, true] {
                assert_eq!(decode(false, port, 4, input, 1), None);
                for width in [0, 1, 2, 8] {
                    assert_eq!(decode(true, port, width, input, 1), None);
                }
                if port != 0x5e0 && !(port == 0x5e4 && input) {
                    assert_eq!(decode(true, port, 4, input, 1), None);
                }
            }
        }
    }

    #[test]
    fn rejects_unsupported_commands_ids_and_reserved_bits() {
        for word in [0, 3, 0x0101, 0x0002, 0x0302, 0x0001_0001, 0x8000_0102] {
            assert_eq!(
                decode(true, COMMAND_PORT, 4, false, word),
                Some(Access::Command(Command::Invalid))
            );
        }
    }
}
