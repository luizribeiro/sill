use core::ops::Range;

#[cfg(test)]
#[path = "firmware_flash/tests.rs"]
mod tests;

#[cfg(kani)]
#[path = "firmware_flash/proof.rs"]
mod proof;

const SECTOR_BYTES: usize = 4096;
const READY: u8 = 0x80;
const ERASE_ERROR: u8 = 0x20;
const PROGRAM_ERROR: u8 = 0x10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Array,
    Status,
    Query,
    Program(usize),
    Erase(usize),
}

pub(super) struct Flash<'a> {
    array: &'a mut [u8],
    last_sector: u16,
    state: State,
}

#[derive(Clone, Copy)]
pub(super) struct State {
    mode: Mode,
    status: u8,
}

impl State {
    pub(super) fn array_visible(self) -> bool {
        self.mode == Mode::Array
    }
}

impl<'a> Flash<'a> {
    pub(super) fn new(array: &'a mut [u8]) -> Option<Self> {
        Self::resume(
            array,
            State {
                mode: Mode::Array,
                status: READY,
            },
        )
    }

    pub(super) fn resume(array: &'a mut [u8], state: State) -> Option<Self> {
        let sectors = (array.len() / SECTOR_BYTES).checked_sub(1)?;
        if !array.len().is_multiple_of(SECTOR_BYTES) {
            return None;
        }
        Some(Self {
            array,
            last_sector: u16::try_from(sectors).ok()?,
            state,
        })
    }

    pub(super) fn into_state(self) -> State {
        self.state
    }

    #[cfg(test)]
    fn array_visible(&self) -> bool {
        self.state.array_visible()
    }

    pub(super) fn read(&self, offset: usize) -> Option<u8> {
        let array = *self.array.get(offset)?;
        Some(match self.state.mode {
            Mode::Array => array,
            Mode::Query => self.query(offset),
            Mode::Status | Mode::Program(_) | Mode::Erase(_) => self.state.status,
        })
    }

    pub(super) fn write(&mut self, offset: usize, value: u8) -> Option<()> {
        let old = *self.array.get(offset)?;
        self.state.mode = match self.state.mode {
            Mode::Program(address) => {
                if address == offset {
                    self.array[offset] = old & value;
                    if self.array[offset] != value {
                        self.state.status |= PROGRAM_ERROR;
                    }
                } else {
                    self.state.status |= PROGRAM_ERROR;
                }
                self.state.status |= READY;
                Mode::Status
            }
            Mode::Erase(_) if value == 0xff => Mode::Array,
            Mode::Erase(sector) => {
                let span = sector_span(offset);
                if value == 0xd0 && span.start == sector {
                    self.array[span].fill(0xff);
                } else {
                    self.state.status |= ERASE_ERROR;
                }
                self.state.status |= READY;
                Mode::Status
            }
            _ => match value {
                0xff => Mode::Array,
                0x50 => {
                    self.state.status = 0;
                    Mode::Array
                }
                0x70 => Mode::Status,
                0x98 => Mode::Query,
                0x10 | 0x40 => Mode::Program(offset),
                0x20 => Mode::Erase(sector_span(offset).start),
                _ => return None,
            },
        };
        Some(())
    }

    fn query(&self, offset: usize) -> u8 {
        let [sectors_low, sectors_high] = self.last_sector.to_le_bytes();
        match offset & 0xff {
            0x10 => b'Q',
            0x11 => b'R',
            0x12 => b'Y',
            0x13 => 1,
            // Match the size code reported by QEMU for non-power-of-two firmware banks.
            0x27 => self.array.len().trailing_zeros() as u8,
            0x2c => 1,
            0x2d => sectors_low,
            0x2e => sectors_high,
            0x2f => (SECTOR_BYTES / 256) as u8,
            _ => 0,
        }
    }
}

fn sector_span(offset: usize) -> Range<usize> {
    let start = offset / SECTOR_BYTES * SECTOR_BYTES;
    start..start + SECTOR_BYTES
}
