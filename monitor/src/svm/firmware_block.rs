use core::{fmt::Write, ptr::addr_of_mut};

use crate::{serial::Serial, virtio::BlockMailbox};

use super::{
    FirmwareRole, FirmwareRom, Registers, Vmcb, clock, firmware_pci::PciConfig, guest_ram, mmio,
    mmio_decode,
};

static mut STAGING: [u8; BlockMailbox::FIRMWARE_READ_BYTES] =
    [0; BlockMailbox::FIRMWARE_READ_BYTES];

pub(super) fn poll(owner: FirmwareRole, disk: &mut BlockMailbox<'_>) {
    // SAFETY: Only this scheduler path uses STAGING and the sole firmware vCPU is stopped.
    let (ram, staging) = unsafe { (guest_ram(owner.owner(), None), &mut *addr_of_mut!(STAGING)) };
    if let Err(error) = disk.poll_firmware(ram, clock::timestamp(), staging) {
        let _ = writeln!(Serial, "SILL_STORAGE_ERROR {error:?}");
    }
}

pub(super) fn mmio(
    owner: FirmwareRole,
    rom: FirmwareRom,
    pci: &PciConfig,
    disk: &mut BlockMailbox<'_>,
    vmcb: &mut Vmcb,
    registers: &mut Registers,
) -> Option<()> {
    const GUEST_DATA: u64 = 1 << 32;
    const WRITE: u64 = 1 << 1;
    const USER: u64 = 1 << 2;
    let reason = vmcb.exit_info1();
    let guest = vmcb.exit_info2();
    if vmcb.exit_code() != 0x400
        || reason & !(WRITE | USER) != GUEST_DATA
        || !vmcb.is_long64()
        || vmcb.cpl() != 0
        || pci.block_offset(guest, 1).is_none()
    {
        return None;
    }
    // SAFETY: Only the stopped firmware vCPU can access this private RAM window.
    let ram = unsafe { guest_ram(owner.owner(), None) };
    let mut instruction = [0; 15];
    let len = mmio::fetch(vmcb, ram, Some(rom), &mut instruction);
    let access = mmio_decode::decode(&instruction[..len])?;
    if access.write != (reason & WRITE != 0) {
        return None;
    }
    let offset = pci.block_offset(guest, access.width)?;
    let write = access
        .write
        .then(|| mmio::store_value(vmcb, registers, &access));
    let value = disk.pci_access(offset, access.width, write)?;
    if !access.write {
        mmio::load_value(vmcb, registers, &access, value);
    }
    vmcb.advance(u64::from(access.length));
    Some(())
}
