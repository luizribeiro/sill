#[cfg(any(kani, test, feature = "firmware-image"))]
use super::PAGE_SIZE;

#[cfg(kani)]
#[path = "firmware_proof.rs"]
mod proof;

pub(super) const ROM_TOP: usize = 1 << 32;
pub(super) const ROM_MAX: usize = 4 << 20;
const LEGACY_TOP: usize = 1 << 20;
const LEGACY_MAX: usize = 128 << 10;
const READ_EXECUTE: u64 = 5;

#[derive(Clone, Copy)]
pub(crate) struct FirmwareRom {
    host: usize,
    size: usize,
    backing: Option<&'static [u8]>,
}

impl FirmwareRom {
    #[cfg(any(kani, test, feature = "firmware-image"))]
    pub(super) fn new(host: usize, size: usize) -> Option<Self> {
        (host >= PAGE_SIZE
            && host.is_multiple_of(PAGE_SIZE)
            && (PAGE_SIZE..=ROM_MAX).contains(&size)
            && size.is_multiple_of(PAGE_SIZE)
            && host
                .checked_add(size)
                .is_some_and(|end| end <= crate::memory::GUEST_BASE))
        .then_some(Self {
            host,
            size,
            backing: None,
        })
    }

    pub(crate) fn embedded() -> Option<Self> {
        #[cfg(feature = "firmware-image")]
        {
            const BYTES: &[u8] = include_bytes!(env!("SILL_GUEST_FIRMWARE"));
            static ROM: super::Aligned<[u8; BYTES.len()]> =
                super::Aligned(*include_bytes!(env!("SILL_GUEST_FIRMWARE")));
            let mut rom =
                Self::new(ROM.0.as_ptr() as usize, ROM.0.len()).expect("invalid firmware ROM");
            rom.backing = Some(&ROM.0);
            Some(rom)
        }
        #[cfg(not(feature = "firmware-image"))]
        {
            None
        }
    }

    #[cfg(any(test, kani, feature = "firmware-vars"))]
    pub(crate) fn variable_window(self, host: usize, bytes: usize) -> Option<VariableWindow> {
        let code = ROM_TOP - self.size;
        let guest = code.checked_sub(bytes)?;
        let end = host.checked_add(bytes)?;
        (guest >= ROM_TOP - ROM_MAX
            && bytes != 0
            && bytes.is_multiple_of(PAGE_SIZE)
            && host >= PAGE_SIZE
            && host.is_multiple_of(PAGE_SIZE)
            && end <= crate::memory::GUEST_BASE
            && (end <= self.host || host >= self.host + self.size))
            .then_some(VariableWindow { guest, host, bytes })
    }

    pub(super) fn page(self, guest: usize) -> Option<u64> {
        Some((self.host + self.offset(guest)?) as u64 | READ_EXECUTE)
    }

    pub(crate) fn read(self, ram: &[u8], guest: usize) -> Option<u8> {
        if let Some(offset) = self.offset(guest) {
            self.backing?.get(offset).copied()
        } else {
            ram.get(guest).copied()
        }
    }

    pub(crate) fn read_u64(self, ram: &[u8], guest: usize) -> Option<u64> {
        let mut bytes = [0; 8];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = self.read(ram, guest.checked_add(index)?)?;
        }
        Some(u64::from_le_bytes(bytes))
    }

    pub(crate) fn contains(self, guest: usize) -> bool {
        self.offset(guest).is_some()
    }

    #[cfg(any(test, kani, feature = "firmware-vars"))]
    pub(crate) fn contains_high_code_byte(self, guest: usize) -> bool {
        self.high_range().contains(&guest)
    }

    fn high_range(self) -> core::ops::Range<usize> {
        ROM_TOP - self.size..ROM_TOP
    }

    fn offset(self, guest: usize) -> Option<usize> {
        let high = self.high_range();
        let low = LEGACY_TOP - self.size.min(LEGACY_MAX)..LEGACY_TOP;
        if high.contains(&guest) {
            Some(guest - high.start)
        } else if low.contains(&guest) {
            Some(self.size - (LEGACY_TOP - guest))
        } else {
            None
        }
    }
}

#[cfg(any(test, kani, feature = "firmware-vars"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VariableWindow {
    guest: usize,
    host: usize,
    bytes: usize,
}

#[cfg(any(test, kani, feature = "firmware-vars"))]
impl VariableWindow {
    pub(crate) fn guest(self) -> usize {
        self.guest
    }

    pub(crate) fn host(self) -> usize {
        self.host
    }

    pub(crate) fn bytes(self) -> usize {
        self.bytes
    }

    pub(crate) fn offset(self, address: usize) -> Option<usize> {
        address
            .checked_sub(self.guest)
            .filter(|offset| *offset < self.bytes)
    }
}

#[cfg(test)]
#[test]
fn resolves_firmware_aliases_before_eager_ram() {
    static IMAGE: [u8; PAGE_SIZE] = [0x87; PAGE_SIZE];
    let mut rom = FirmwareRom::new(PAGE_SIZE, IMAGE.len()).unwrap();
    rom.backing = Some(&IMAGE);
    let ram = std::vec![0x34; LEGACY_TOP];
    let legacy_alias = LEGACY_TOP - PAGE_SIZE;
    assert!(!rom.contains(legacy_alias - 1));
    assert!(rom.contains(legacy_alias));
    assert!(rom.contains(ROM_TOP - 1));
    assert!(rom.contains_high_code_byte(ROM_TOP - PAGE_SIZE));
    assert!(rom.contains_high_code_byte(ROM_TOP - 1));
    assert!(!rom.contains_high_code_byte(ROM_TOP));
    assert!(!rom.contains_high_code_byte(legacy_alias));
    assert!(!rom.contains_high_code_byte(ROM_TOP - PAGE_SIZE - 1));
    assert_eq!(rom.read(&ram, legacy_alias - 1), Some(0x34));
    assert_eq!(rom.read(&ram, legacy_alias), Some(0x87));
    assert_eq!(rom.read(&ram, ROM_TOP - PAGE_SIZE), Some(0x87));
    assert_eq!(rom.read(&ram, ROM_TOP - PAGE_SIZE - 1), None);
    assert_eq!(rom.read(&ram, ROM_TOP), None);
    assert_eq!(rom.read(&ram, LEGACY_TOP), None);
    assert_eq!(
        rom.read_u64(&ram, legacy_alias - 4),
        Some(u64::from_le_bytes([
            0x34, 0x34, 0x34, 0x34, 0x87, 0x87, 0x87, 0x87
        ]))
    );
    assert_eq!(rom.read_u64(&ram, ROM_TOP - 4), None);
}
