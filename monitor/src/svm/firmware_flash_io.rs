use core::ptr::addr_of_mut;

use super::{
    Aligned, FirmwareRole, FirmwareRom, Registers, Vmcb,
    firmware_flash::{Flash, State},
    guest_ram, mmio, mmio_decode,
    tables::{self, VariableWindow},
};

const TEMPLATE: &[u8] = include_bytes!(env!("SILL_GUEST_FIRMWARE_VARS"));
static mut VARIABLES: Aligned<[u8; TEMPLATE.len()]> = Aligned([0; TEMPLATE.len()]);

pub(super) struct VariableFlash {
    window: VariableWindow,
    owner: FirmwareRole,
    rom: FirmwareRom,
    state: State,
}

impl VariableFlash {
    pub(super) unsafe fn new(owner: FirmwareRole, rom: FirmwareRom) -> Self {
        // SAFETY: The sole firmware guest has not started and no other device uses this array.
        let bytes = unsafe { &mut *addr_of_mut!(VARIABLES.0) };
        let window = rom
            .variable_window(bytes.as_ptr() as usize, bytes.len())
            .expect("invalid firmware variable bank");
        bytes.copy_from_slice(TEMPLATE);
        let state = Flash::new(bytes)
            .expect("invalid firmware flash geometry")
            .into_state();
        Self {
            window,
            owner,
            rom,
            state,
        }
    }

    pub(super) fn publish_array(&self) {
        tables::set_firmware_variable_pages(self.window, self.state.array_visible());
    }

    pub(super) fn handle(&mut self, vmcb: &mut Vmcb, regs: &mut Registers) -> Option<()> {
        const GUEST_DATA_ACCESS: u64 = 1 << 32;
        const PRESENT: u64 = 1;
        const WRITE: u64 = 1 << 1;
        const USER: u64 = 1 << 2;

        let reason = vmcb.exit_info1();
        if vmcb.exit_code() != 0x400
            || reason & !(PRESENT | WRITE | USER) != GUEST_DATA_ACCESS
            || !vmcb.is_long64()
            || vmcb.cpl() != 0
        {
            return None;
        }
        let guest = vmcb.exit_info2() as usize;
        let present = reason & PRESENT != 0;
        let writing = reason & WRITE != 0;
        let Some(offset) = self.window.offset(guest) else {
            if !(present && writing && self.rom.contains_high_code_byte(guest)) {
                return None;
            }
            let access = self.decode_access(vmcb)?;
            if !access.write || access.width != 1 {
                return None;
            }
            vmcb.advance(u64::from(access.length));
            return Some(());
        };
        let array_visible = self.state.array_visible();
        if present != array_visible || (array_visible && !writing) {
            return None;
        }

        let access = self.decode_access(vmcb)?;
        if access.width != 1 || access.write != writing {
            return None;
        }
        // SAFETY: The VM has stopped. No private array reference survives this exit.
        let bytes = unsafe { &mut *addr_of_mut!(VARIABLES.0) };
        let mut flash = Flash::resume(bytes, self.state).expect("invalid firmware flash geometry");
        if writing {
            flash.write(offset, mmio::store_value(vmcb, regs, &access) as u8)?;
        } else {
            let value = flash.read(offset)?;
            mmio::load_value(vmcb, regs, &access, u32::from(value));
        }
        self.state = flash.into_state();
        if self.state.array_visible() != array_visible {
            self.publish_array();
        }
        vmcb.advance(u64::from(access.length));
        Some(())
    }

    fn decode_access(&self, vmcb: &Vmcb) -> Option<mmio_decode::Access> {
        // SAFETY: The scheduler owns this firmware guest's RAM while its sole vCPU is stopped.
        let ram = unsafe { guest_ram(self.owner.owner(), None) };
        let mut instruction = [0; 15];
        let length = mmio::fetch(vmcb, ram, Some(self.rom), &mut instruction);
        mmio_decode::decode(&instruction[..length])
    }
}
