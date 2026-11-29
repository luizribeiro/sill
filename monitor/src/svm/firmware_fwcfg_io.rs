use crate::memory::GUEST_SIZE;

use super::{
    FirmwareRole, FirmwareRom, Registers, Vmcb,
    exits::GuestExit,
    firmware_fwcfg::{DATA, FwCfg, RepInput},
    guest_ram,
    io::IoExit,
    mmio, paging,
};

const IO_EXIT: u64 = 0x7b;
const IO_KIND_AND_WIDTH: u64 = 0x7d;
const REP_INPUT_BYTE: u64 = 0x1d;
const REP_INSB: [u8; 2] = [0xf3, 0x6c];
const UNSUPPORTED_CR4: u64 = (1 << 12) | (1 << 21) | (1 << 22) | (1 << 24);

pub(super) struct FirmwareConfig {
    device: FwCfg,
    owner: FirmwareRole,
    rom: FirmwareRom,
}

impl FirmwareConfig {
    pub(super) fn new(owner: FirmwareRole, rom: FirmwareRom) -> Self {
        Self {
            device: FwCfg::with_guest_ram(GUEST_SIZE as u64),
            owner,
            rom,
        }
    }

    pub(super) fn handle(
        &mut self,
        vmcb: &mut Vmcb,
        regs: &mut Registers,
    ) -> Result<bool, GuestExit> {
        if vmcb.exit_code() != IO_EXIT {
            return Ok(false);
        }
        let info = vmcb.exit_info1();
        if let Some(io) = IoExit::decode(info)
            && let Some(value) =
                self.device
                    .access(io.port, io.width, (!io.input).then(|| vmcb.rax() as u32))
        {
            vmcb.finish_io(io, value);
            return Ok(true);
        }
        // TCG can leave IOIO address-size bits clear. Decode the instruction bytes below.
        if (info >> 16) as u16 != DATA || info & IO_KIND_AND_WIDTH != REP_INPUT_BYTE {
            return Ok(false);
        }
        self.repeat_input(vmcb, regs)
            .ok_or(GuestExit::UnsupportedIo)?;
        Ok(true)
    }

    fn repeat_input(&mut self, vmcb: &mut Vmcb, regs: &mut Registers) -> Option<()> {
        if !vmcb.is_long64()
            || vmcb.cpl() != 0
            || vmcb.cr4() & UNSUPPORTED_CR4 != 0
            || regs.rdx as u16 != DATA
            || vmcb.rip().checked_add(2)? != vmcb.exit_info2()
        {
            return None;
        }
        // SAFETY: Only the stopped firmware vCPU can access this private eager RAM window.
        let ram = unsafe { guest_ram(self.owner.owner(), None) };
        let rom = self.rom;
        for (offset, byte) in REP_INSB.into_iter().enumerate() {
            if mmio::instruction_byte(vmcb, ram, Some(rom), vmcb.rip() + offset as u64)? != byte {
                return None;
            }
        }
        let mut rep = RepInput {
            address: regs.rdi,
            remaining: regs.rcx,
        };
        let result = rep.write_chunk(
            &mut self.device,
            ram,
            vmcb.direction_flag(),
            |ram, address| {
                let mapping = paging::translate_physical_write(
                    vmcb.cr3(),
                    address,
                    vmcb.nx_enabled(),
                    |entry| rom.read_u64(ram, entry),
                )?;
                mapping.commit(ram, |offset| rom.contains(offset))
            },
        );
        regs.rdi = rep.address;
        regs.rcx = rep.remaining;
        if result? {
            vmcb.set_rip(vmcb.exit_info2());
        }
        Some(())
    }
}
