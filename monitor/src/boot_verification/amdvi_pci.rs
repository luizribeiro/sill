use core::arch::asm;

use crate::{amdvi_pci::Capability, ivrs::Ivhd};

#[path = "amdvi_pci_policy.rs"]
mod policy;

use policy::Error;

const CONFIG_ADDRESS: u16 = 0xcf8;
const CONFIG_DATA: u16 = 0xcfc;

struct ReadSession(u32);

impl ReadSession {
    /// The caller exclusively owns PCI config mechanism 1 until the session ends.
    unsafe fn open() -> Self {
        let saved: u32;
        unsafe {
            asm!("in eax, dx", in("dx") CONFIG_ADDRESS, out("eax") saved, options(nomem, nostack));
        }
        Self(saved)
    }

    fn read_word(&mut self, address: u32) -> u32 {
        let value: u32;
        // SAFETY: The caller owns the config selector and policy constructed an aligned address.
        unsafe {
            asm!("out dx, eax", in("dx") CONFIG_ADDRESS, in("eax") address, options(nomem, nostack));
            asm!("in eax, dx", in("dx") CONFIG_DATA, out("eax") value, options(nomem, nostack));
        }
        value
    }
}

impl Drop for ReadSession {
    fn drop(&mut self) {
        // SAFETY: The session retains exclusive selector access through this restoring write.
        unsafe {
            asm!("out dx, eax", in("dx") CONFIG_ADDRESS, in("eax") self.0, options(nomem, nostack));
        }
    }
}

/// Called on the boot CPU under QEMU TCG before guests can access PCI config ports.
pub(super) unsafe fn corroborate(unit: &Ivhd<'_>) -> Result<Capability, Error> {
    if unit.segment != 0 {
        return Err(Error::Segment);
    }
    // SAFETY: This early boot path owns mechanism 1 and the session restores its selector.
    let mut config = unsafe { ReadSession::open() };
    policy::corroborate(unit, |address| config.read_word(address))
}
