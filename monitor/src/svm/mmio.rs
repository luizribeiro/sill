use crate::virtio::MMIO_PAGE_SIZE;

use super::{Registers, Vmcb, mmio_decode, paging, tables::FirmwareRom};

const WRITE: u64 = 1 << 1;
const FETCH: u64 = 1 << 4;
const PAGE_WALK: u64 = 1 << 33;

pub(super) trait Device {
    const BASE: u64;

    fn valid_access(&self, offset: u64, access: &mmio_decode::Access) -> bool {
        if offset < 0x100 {
            access.width == 4 && offset & 3 == 0
        } else {
            !access.write
        }
    }

    fn read(&self, offset: u64) -> u32;
    fn write(&mut self, offset: u64, value: u32);
}

pub(super) fn handle<D: Device>(
    vmcb: &mut Vmcb,
    registers: &mut Registers,
    ram: &[u8],
    device: &mut D,
) -> Option<()> {
    handle_in(vmcb, registers, ram, None, device)
}

pub(super) fn handle_in<D: Device>(
    vmcb: &mut Vmcb,
    registers: &mut Registers,
    ram: &[u8],
    firmware: Option<FirmwareRom>,
    device: &mut D,
) -> Option<()> {
    let reason = vmcb.exit_info1();
    let offset = vmcb.exit_info2().checked_sub(D::BASE)?;
    if offset >= MMIO_PAGE_SIZE || reason & (FETCH | PAGE_WALK) != 0 {
        return None;
    }

    let mut bytes = [0; 15];
    let length = fetch(vmcb, ram, firmware, &mut bytes);
    let access = mmio_decode::decode(&bytes[..length])?;
    if access.write != (reason & WRITE != 0) || offset + u64::from(access.width) > MMIO_PAGE_SIZE {
        return None;
    }
    if !device.valid_access(offset, &access) {
        return None;
    }

    if access.write {
        device.write(offset, store_value(vmcb, registers, &access));
    } else {
        load_value(vmcb, registers, &access, device.read(offset));
    }
    vmcb.advance(u64::from(access.length));
    Some(())
}

fn byte_shift(access: &mmio_decode::Access) -> u32 {
    if access.high_byte { 8 } else { 0 }
}

fn value_mask(access: &mmio_decode::Access) -> u64 {
    (1u64 << (u32::from(access.width) * 8)) - 1
}

pub(super) fn store_value(
    vmcb: &Vmcb,
    registers: &mut Registers,
    access: &mmio_decode::Access,
) -> u32 {
    if let Some(immediate) = access.immediate {
        return u32::from(immediate);
    }
    let value = registers.read(vmcb, access.register);
    ((value >> byte_shift(access)) & value_mask(access)) as u32
}

pub(super) fn load_value(
    vmcb: &mut Vmcb,
    registers: &mut Registers,
    access: &mmio_decode::Access,
    read: u32,
) {
    let mask = value_mask(access);
    let shift = byte_shift(access);
    let read = u64::from(read) & mask;
    let result = if access.width == 4 {
        read
    } else {
        let value = registers.read(vmcb, access.register);
        (value & !(mask << shift)) | (read << shift)
    };
    registers.write(vmcb, access.register, result);
}

pub(super) fn fetch(
    vmcb: &Vmcb,
    ram: &[u8],
    firmware: Option<FirmwareRom>,
    bytes: &mut [u8],
) -> usize {
    for (index, target) in bytes.iter_mut().enumerate() {
        let address = vmcb.rip().wrapping_add(index as u64);
        let Some(value) = instruction_byte(vmcb, ram, firmware, address) else {
            return index;
        };
        *target = value;
    }
    bytes.len()
}

pub(super) fn instruction_byte(
    vmcb: &Vmcb,
    ram: &[u8],
    firmware: Option<FirmwareRom>,
    address: u64,
) -> Option<u8> {
    let five_levels = vmcb.cr4() & (1 << 12) != 0;
    if let Some(rom) = firmware {
        let physical = paging::translate_physical(vmcb.cr3(), five_levels, address, |offset| {
            rom.read_u64(ram, offset)
        })?;
        rom.read(ram, physical)
    } else {
        let physical = paging::translate(ram, vmcb.cr3(), five_levels, address)?;
        Some(ram[physical])
    }
}
