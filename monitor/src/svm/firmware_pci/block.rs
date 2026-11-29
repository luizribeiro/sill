const SIZE: u32 = 4096;
const ADDRESS_MASK: u32 = !(SIZE - 1);
const APERTURE_START: u32 = 0x8000_0000;
const APERTURE_END: u32 = 0xf000_0000;
const MEMORY: u32 = 1 << 1;
const BUS_MASTER: u32 = 1 << 2;
const CAPABILITY_LIST: u32 = 1 << 20;
const INTERRUPT_DISABLE: u32 = 1 << 10;
const IDENTITY: u32 = 0x1042_1af4;

#[derive(Default)]
pub(super) struct BlockConfig {
    command: u32,
    bar: u32,
}

impl BlockConfig {
    pub(super) fn access(&mut self, register: u32, lanes: u32, write: Option<u32>) -> u32 {
        let (field, writable, fixed) = match register {
            0 => return IDENTITY,
            4 => (
                &mut self.command,
                MEMORY | BUS_MASTER | INTERRUPT_DISABLE,
                CAPABILITY_LIST,
            ),
            8 => return 0x0180_0001,
            0x10 => (&mut self.bar, ADDRESS_MASK, 0),
            0x2c => return IDENTITY,
            _ => return 0,
        };
        if let Some(value) = write {
            let mask = writable & lanes;
            *field = (*field & !mask) | (value & mask);
        }
        *field | fixed
    }

    pub(super) fn mmio_offset(&self, guest: u64, width: u8) -> Option<u32> {
        if self.command & MEMORY == 0 || !matches!(width, 1 | 2 | 4) {
            return None;
        }
        let offset = guest.checked_sub(u64::from(self.bar_address()?))?;
        (offset.checked_add(u64::from(width))? <= u64::from(SIZE)).then_some(offset as u32)
    }

    pub(super) fn dma_enabled(&self) -> bool {
        self.command & (MEMORY | BUS_MASTER) == MEMORY | BUS_MASTER && self.bar_address().is_some()
    }

    fn bar_address(&self) -> Option<u32> {
        (APERTURE_START..APERTURE_END)
            .contains(&self.bar)
            .then_some(self.bar)
    }
}

#[cfg(any(test, kani))]
#[path = "block/contracts.rs"]
mod contracts;
