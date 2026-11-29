#[path = "firmware_fwcfg/e820.rs"]
mod e820;
#[cfg(kani)]
#[path = "firmware_fwcfg_proof.rs"]
mod proof;
#[path = "firmware_fwcfg/rep.rs"]
mod rep;

use e820::E820;
pub(super) use rep::RepInput;

const SELECTOR: u16 = 0x510;
pub(super) const DATA: u16 = SELECTOR + 1;
const WRITE_CHANNEL: u16 = 1 << 14;
const PIO_REVISION: [u8; 4] = 1u32.to_le_bytes();

pub(super) struct FwCfg {
    selector: u16,
    offset: usize,
    e820: E820,
}

impl FwCfg {
    pub(super) fn with_guest_ram(bytes: u64) -> Self {
        Self {
            selector: 0,
            offset: 0,
            e820: E820::new(bytes),
        }
    }

    #[cfg(any(test, kani))]
    fn test_device() -> Self {
        Self::with_guest_ram(0x1000_0000)
    }

    pub(super) fn access(&mut self, port: u16, width: u8, output: Option<u32>) -> Option<u32> {
        match (port, width, output) {
            (SELECTOR, 2, Some(selector)) => {
                self.selector = selector as u16;
                self.offset = 0;
                Some(0)
            }
            (DATA, 1, None) => Some(u32::from(self.read_byte())),
            (DATA, 1, Some(_)) => Some(0),
            _ => None,
        }
    }

    pub(super) fn read_byte(&mut self) -> u8 {
        let selector = self.selector & !WRITE_CHANNEL;
        let data: &[u8] = match selector {
            0 => b"QEMU",
            1 => &PIO_REVISION,
            _ => self.e820.item(selector).unwrap_or(&[]),
        };
        let Some(byte) = data.get(self.offset).copied() else {
            return 0;
        };
        self.offset += 1;
        byte
    }
}

#[cfg(test)]
#[test]
fn selects_and_reads_pio_items_in_order() {
    let mut device = FwCfg::test_device();
    assert_eq!(device.access(DATA, 1, None), Some(u32::from(b'Q')));
    assert_eq!(device.access(DATA, 1, Some(0xff)), Some(0));
    assert_eq!(device.access(DATA, 2, None), None);
    assert_eq!(device.access(0x514, 4, Some(0xffff_ffff)), None);
    assert_eq!(device.read_byte(), b'E');
    assert_eq!(device.access(SELECTOR, 2, Some(0xfeed_0000)), Some(0));
    for byte in *b"QEMU\0" {
        assert_eq!(device.read_byte(), byte);
    }
    assert_eq!(device.access(SELECTOR, 2, Some(1)), Some(0));
    for byte in [1, 0, 0, 0, 0] {
        assert_eq!(device.read_byte(), byte);
    }
    assert_eq!(device.access(SELECTOR, 2, Some(0x8000)), Some(0));
    assert_eq!(device.read_byte(), 0);
}
