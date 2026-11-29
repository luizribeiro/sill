#[path = "firmware_pci/block.rs"]
mod block;
#[cfg(kani)]
#[path = "firmware_pci_proof.rs"]
mod proof;

const CONFIG_ADDRESS: u16 = 0xcf8;
const CONFIG_DATA: u16 = 0xcfc;
const ENABLE: u32 = 1 << 31;
const REGISTER: u32 = 0xfc;
const PIIX_ISA: u32 = ENABLE | 0x800;
const PIIX4_PM: u32 = ENABLE | 0xb00;
const PM_BASE_MASK: u32 = 0xffc0;
const PM_BASE: u32 = 0xb000;
const PM_TIMER_OFFSET: u16 = 8;

#[derive(Default)]
pub(super) struct PciConfig {
    address: u32,
    pm: PowerManagement,
    isa: Option<u32>,
    block: Option<block::BlockConfig>,
}

impl PciConfig {
    pub(super) fn new(isa_serial: bool) -> Self {
        Self {
            isa: isa_serial.then_some(0),
            ..Self::default()
        }
    }

    pub(super) fn enable_block(&mut self) {
        self.block = Some(block::BlockConfig::default());
    }

    pub(super) fn block_offset(&self, guest: u64, width: u8) -> Option<u32> {
        self.block.as_ref()?.mmio_offset(guest, width)
    }

    pub(super) fn block_dma_enabled(&self) -> bool {
        self.block
            .as_ref()
            .is_some_and(block::BlockConfig::dma_enabled)
    }

    pub(super) fn block_configuration_offset(&self, port: u16, width: u8) -> Option<u32> {
        if port != CONFIG_DATA || self.address != block::SELECT | 0x94 {
            return None;
        }
        self.block.as_ref()?.indirect_offset(width)
    }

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
        let shift = lane * 8;
        let register = self.address & REGISTER;
        let value = match self.address & !REGISTER {
            ENABLE => match register {
                0 => 0x1237_8086,
                8 => 0x0600_0002,
                _ => 0,
            },
            PIIX_ISA if let Some(command) = &mut self.isa => match register {
                0 => 0x7000_8086,
                4 => {
                    if let Some(value) = write {
                        let writable = (mask << shift) & 7;
                        *command = (*command & !writable) | ((value << shift) & writable);
                    }
                    *command
                }
                8 => 0x0601_0000,
                0xc => 0x0080_0000,
                _ => 0,
            },
            PIIX4_PM => self
                .pm
                .access(register, mask << shift, write.map(|value| value << shift)),
            block::SELECT if let Some(block) = &mut self.block => {
                block.access(register, mask << shift, write.map(|value| value << shift))
            }
            _ => u32::MAX,
        };
        Some((value >> shift) & mask)
    }

    pub(super) fn pm_timer_port(&self) -> Option<u16> {
        (self.pm.base == PM_BASE && self.pm.decode != 0).then_some(PM_BASE as u16 + PM_TIMER_OFFSET)
    }
}

#[derive(Default)]
struct PowerManagement {
    command: u32,
    base: u32,
    decode: u32,
}

impl PowerManagement {
    fn access(&mut self, register: u32, lanes: u32, write: Option<u32>) -> u32 {
        let (field, writable, fixed) = match register {
            0 => return 0x7113_8086,
            4 => (&mut self.command, 1, 0),
            8 => return 0x0680_0003,
            0x40 => (&mut self.base, PM_BASE_MASK, 1),
            0x80 => (&mut self.decode, 1, 0),
            _ => return 0,
        };
        if let Some(value) = write {
            let mask = writable & lanes;
            *field = (*field & !mask) | (value & mask);
        }
        *field | fixed
    }
}

#[cfg(test)]
#[test]
fn exposes_the_read_only_440fx_host_bridge_without_aliases() {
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

#[cfg(test)]
#[test]
fn configures_only_the_admitted_pm_timer_aperture() {
    let mut pci = PciConfig::default();
    assert_eq!(pci.pm_timer_port(), None);
    pci.access(0xcf8, 4, Some(0x8000_0b00));
    assert_eq!(pci.access(0xcfc, 4, None), Some(0x7113_8086));
    pci.access(0xcf8, 4, Some(0x8000_0b04));
    pci.access(0xcfc, 1, Some(0xff));
    assert_eq!(pci.access(0xcfc, 4, None), Some(1));
    pci.access(0xcf8, 4, Some(0x8000_0b40));
    assert_eq!(pci.access(0xcfc, 4, None), Some(1));
    pci.access(0xcfc, 4, Some(0xffff_b03f));
    assert_eq!(pci.access(0xcfc, 4, None), Some(0xb001));
    assert_eq!(pci.pm_timer_port(), None);
    pci.access(0xcf8, 4, Some(0x8000_0b80));
    pci.access(0xcfd, 1, Some(1));
    assert_eq!(pci.pm_timer_port(), None);
    pci.access(0xcfc, 1, Some(0xff));
    assert_eq!(pci.access(0xcfc, 4, None), Some(1));
    assert_eq!(pci.pm_timer_port(), Some(0xb008));
    pci.access(0xcf8, 4, Some(0x8000_0b40));
    pci.access(0xcfd, 1, Some(0x0c));
    assert_eq!(pci.access(0xcfc, 4, None), Some(0xc01));
    assert_eq!(pci.pm_timer_port(), None);
}

#[cfg(test)]
#[test]
fn adds_the_isa_bridge_only_for_the_firmware_serial_profile() {
    let mut absent = PciConfig::new(false);
    absent.access(0xcf8, 4, Some(0x8000_0800));
    assert_eq!(absent.access(0xcfc, 4, None), Some(u32::MAX));

    let mut bridge = PciConfig::new(true);
    bridge.access(0xcf8, 4, Some(0x8000_0800));
    bridge.access(0xcfc, 4, Some(u32::MAX));
    assert_eq!(bridge.access(0xcfc, 4, None), Some(0x7000_8086));
    bridge.access(0xcf8, 4, Some(0x8000_0804));
    bridge.access(0xcfd, 1, Some(0xff));
    assert_eq!(bridge.access(0xcfc, 4, None), Some(0));
    bridge.access(0xcfc, 1, Some(0xff));
    assert_eq!(bridge.access(0xcfc, 4, None), Some(7));
    bridge.access(0xcf8, 4, Some(0x8000_0808));
    assert_eq!(bridge.access(0xcfe, 2, None), Some(0x0601));
    bridge.access(0xcf8, 4, Some(0x8000_080c));
    assert_eq!(bridge.access(0xcfe, 1, None), Some(0x80));
    bridge.access(0xcf8, 4, Some(0x8000_0b00));
    assert_eq!(bridge.access(0xcfc, 4, None), Some(0x7113_8086));
}
