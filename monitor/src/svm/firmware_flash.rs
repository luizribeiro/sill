#[cfg(test)]
#[path = "firmware_flash/tests.rs"]
mod tests;

const SECTOR_BYTES: usize = 4096;
const READY: u8 = 0x80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Array,
    Status,
}

pub(super) struct Flash<'a> {
    array: &'a mut [u8],
    mode: Mode,
    status: u8,
}

impl<'a> Flash<'a> {
    pub(super) fn new(array: &'a mut [u8]) -> Option<Self> {
        let sectors = (array.len() / SECTOR_BYTES).checked_sub(1)?;
        if !array.len().is_multiple_of(SECTOR_BYTES) {
            return None;
        }
        u16::try_from(sectors).ok()?;
        Some(Self {
            array,
            mode: Mode::Array,
            status: READY,
        })
    }

    pub(super) fn array_visible(&self) -> bool {
        self.mode == Mode::Array
    }

    pub(super) fn read(&self, offset: usize) -> Option<u8> {
        let array = *self.array.get(offset)?;
        Some(match self.mode {
            Mode::Array => array,
            Mode::Status => self.status,
        })
    }

    pub(super) fn write(&mut self, offset: usize, value: u8) -> Option<()> {
        self.array.get(offset)?;
        self.mode = match value {
            0xff => Mode::Array,
            0x50 => {
                self.status = 0;
                Mode::Array
            }
            0x70 => Mode::Status,
            _ => return None,
        };
        Some(())
    }
}
