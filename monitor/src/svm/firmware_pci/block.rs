const SIZE: u32 = 4096;
const ADDRESS_MASK: u32 = !(SIZE - 1);
const APERTURE_START: u32 = 0x8000_0000;
const APERTURE_END: u32 = 0xf000_0000;
const MEMORY: u32 = 1 << 1;
const BUS_MASTER: u32 = 1 << 2;
const CAPABILITY_LIST: u32 = 1 << 20;
const INTERRUPT_DISABLE: u32 = 1 << 10;
const IDENTITY: u32 = 0x1042_1af4;

#[path = "../../virtio/pci_layout.rs"]
mod layout;

use layout::{COMMON, COMMON_BYTES, DEVICE, DEVICE_BYTES, ISR, NOTIFY, NOTIFY_STRIDE};

pub(super) const SELECT: u32 = 0x8000_1000;

#[derive(Default)]
pub(super) struct BlockConfig {
    command: u32,
    bar: u32,
    config_bar: u32,
    config_offset: u32,
    config_length: u32,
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
            0x34 => return 0x40,
            0x40 => return header(0x50, 16, 1),
            0x48 => return COMMON,
            0x4c => return COMMON_BYTES,
            0x50 => return header(0x64, 20, 2),
            0x58 => return NOTIFY,
            0x5c | 0x60 => return NOTIFY_STRIDE,
            0x64 => return header(0x74, 16, 3),
            0x6c => return ISR,
            0x70 => return 1,
            0x74 => return header(0x84, 16, 4),
            0x7c => return DEVICE,
            0x80 => return DEVICE_BYTES,
            0x84 => return header(0, 20, 5),
            0x88 => (&mut self.config_bar, 0xff, 0),
            0x8c => (&mut self.config_offset, u32::MAX, 0),
            0x90 => (&mut self.config_length, u32::MAX, 0),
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

    pub(super) fn indirect_offset(&self, width: u8) -> Option<u32> {
        let offset = self.config_offset;
        let width = u32::from(width);
        if self.config_bar != 0
            || !matches!(width, 1 | 2 | 4)
            || width != self.config_length
            || !offset.is_multiple_of(width)
        {
            return None;
        }
        let end = offset.checked_add(width)?;
        [
            (COMMON, COMMON_BYTES),
            (NOTIFY, NOTIFY_STRIDE),
            (ISR, 1),
            (DEVICE, DEVICE_BYTES),
        ]
        .iter()
        .any(|&(base, len)| base <= offset && end <= base + len)
        .then_some(offset)
    }

    fn bar_address(&self) -> Option<u32> {
        (APERTURE_START..APERTURE_END)
            .contains(&self.bar)
            .then_some(self.bar)
    }
}

const fn header(next: u8, length: u8, kind: u8) -> u32 {
    u32::from_le_bytes([9, next, length, kind])
}

#[cfg(any(test, kani))]
#[path = "block/contracts.rs"]
mod contracts;
