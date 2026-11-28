use crate::virtio::MMIO_PAGE_SIZE;

use super::{Registers, Vmcb, mmio_decode, paging};

const WRITE: u64 = 1 << 1;
const FETCH: u64 = 1 << 4;
const PAGE_WALK: u64 = 1 << 33;

pub(super) trait Device {
    const BASE: u64;

    fn valid_access(&self, offset: u64, access: &mmio_decode::Access) -> bool {
        !access.write || offset < 0x100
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
    let reason = vmcb.exit_info1();
    let offset = vmcb.exit_info2().checked_sub(D::BASE)?;
    if offset >= MMIO_PAGE_SIZE || reason & (FETCH | PAGE_WALK) != 0 {
        return None;
    }

    let mut bytes = [0; 15];
    let length = fetch(vmcb, ram, &mut bytes);
    let access = mmio_decode::decode(&bytes[..length])?;
    if access.write != (reason & WRITE != 0) || offset + u64::from(access.width) > MMIO_PAGE_SIZE {
        return None;
    }
    if offset < 0x100 && (access.width != 4 || offset & 3 != 0) {
        return None;
    }

    if !device.valid_access(offset, &access) {
        return None;
    }

    let value = registers.read(vmcb, access.register);
    let bits = u32::from(access.width) * 8;
    let mask = (1u64 << bits) - 1;
    let shift = if access.high_byte { 8 } else { 0 };
    if access.write {
        device.write(offset, ((value >> shift) & mask) as u32);
    } else {
        let read = u64::from(device.read(offset)) & mask;
        let result = if access.width == 4 {
            read
        } else {
            (value & !(mask << shift)) | (read << shift)
        };
        registers.write(vmcb, access.register, result);
    }
    vmcb.advance(u64::from(access.length));
    Some(())
}

fn fetch(vmcb: &Vmcb, ram: &[u8], bytes: &mut [u8]) -> usize {
    for (index, target) in bytes.iter_mut().enumerate() {
        let address = vmcb.rip().wrapping_add(index as u64);
        let Some(physical) =
            paging::translate(ram, vmcb.cr3(), vmcb.cr4() & (1 << 12) != 0, address)
        else {
            return index;
        };
        *target = ram[physical];
    }
    bytes.len()
}
