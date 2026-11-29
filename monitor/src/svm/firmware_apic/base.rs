pub(super) const ADDRESS: u64 = 0xfee0_0000;
const BSP: u64 = 1 << 8;
const ENABLE: u64 = 1 << 11;

pub(super) struct ApicBase {
    enabled: bool,
}

impl ApicBase {
    pub(super) const fn reset() -> Self {
        Self { enabled: true }
    }

    pub(super) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(super) fn read(&self) -> u64 {
        ADDRESS | BSP | if self.enabled { ENABLE } else { 0 }
    }

    pub(super) fn write(&mut self, value: u64) -> bool {
        if value & !(BSP | ENABLE) != ADDRESS {
            return false;
        }
        self.enabled = value & ENABLE != 0;
        true
    }
}

#[cfg(test)]
#[test]
fn preserves_the_base_and_bsp_while_enabling_and_disabling() {
    let mut base = ApicBase::reset();
    assert_eq!(base.read(), 0xfee0_0900);
    assert!(base.write(0xfee0_0100));
    assert!(!base.enabled());
    assert!(!base.write(0xfee0_0d00));
    assert!(!base.write(0xfec0_0900));
    assert!(!base.write(0x1_fee0_0900));
    assert_eq!(base.read(), 0xfee0_0100);
    assert!(base.write(0xfee0_0800));
    assert!(base.enabled());
    assert_eq!(base.read(), 0xfee0_0900);
}
