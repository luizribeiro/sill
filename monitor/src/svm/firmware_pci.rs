#[cfg(kani)]
#[path = "firmware_pci_proof.rs"]
mod proof;

const CONFIG_ADDRESS: u16 = 0xcf8;
const CONFIG_DATA: u16 = 0xcfc;
const ENABLE: u32 = 1 << 31;
const REGISTER: u32 = 0xfc;

#[derive(Default)]
pub(super) struct PciConfig {
    address: u32,
}

impl PciConfig {
    pub(super) fn access(&mut self, port: u16, width: u8, write: Option<u32>) -> Option<u32> {
        if port == CONFIG_ADDRESS && width == 4 {
            if let Some(value) = write {
                self.address = value;
            }
            return Some(self.address);
        }

        let lane = port.checked_sub(CONFIG_DATA)?;
        let mask = match (width, lane) {
            (1, 0..=3) => 0xff,
            (2, 0 | 2) => 0xffff,
            (4, 0) => u32::MAX,
            _ => return None,
        };
        let value = if self.address & !REGISTER == ENABLE {
            match self.address & REGISTER {
                0 => 0x1237_8086,
                8 => 0x0600_0002,
                _ => 0,
            }
        } else {
            u32::MAX
        };
        Some((value >> (lane * 8)) & mask)
    }
}

#[cfg(test)]
#[test]
fn exposes_only_the_read_only_440fx_host_bridge() {
    let mut pci = PciConfig::default();
    assert_eq!(pci.access(0xcfc, 4, None), Some(u32::MAX));
    pci.access(0xcf8, 4, Some(0x8000_0000));
    assert_eq!(pci.access(0xcfc, 4, None), Some(0x1237_8086));
    assert_eq!(pci.access(0xcfe, 2, None), Some(0x1237));
    assert_eq!(pci.access(0xcff, 1, None), Some(0x12));
    assert_eq!(pci.access(0xcff, 2, None), None);
    assert_eq!(pci.access(0xcf9, 1, Some(0xff)), None);
    pci.access(0xcfc, 4, Some(0));
    assert_eq!(pci.access(0xcfc, 4, None), Some(0x1237_8086));
    pci.access(0xcf8, 4, Some(0x8000_0008));
    assert_eq!(pci.access(0xcfc, 4, None), Some(0x0600_0002));
    for absent in [
        0x8100_0000,
        0x8001_0000,
        0x8000_0800,
        0x8000_0100,
        0x8000_0001,
    ] {
        pci.access(0xcf8, 4, Some(absent));
        assert_eq!(pci.access(0xcf8, 4, None), Some(absent));
        assert_eq!(pci.access(0xcfc, 4, None), Some(u32::MAX));
    }
}
