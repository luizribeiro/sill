use core::{fmt, fmt::Write, slice};

use crate::{
    boot_options::DiskSmoke,
    memory::{GUEST_SIZE, GuestRam, GuestRole},
};

#[path = "linux_image.rs"]
mod image;

pub const GDT: usize = 0x5000;
pub const BOOT_PARAMS: usize = 0x7000;
pub const STACK: usize = 0x9000;

const CMDLINE: usize = 0x20000;
const COMMAND: &str = "console=ttyS0,115200 rdinit=/init nokaslr acpi=off noapic nolapic nosmp clocksource=tsc tsc=reliable earlycon=uart8250,io,0x3f8,115200 quiet";
const E820_COUNT: usize = 0x1e8;
const E820_TABLE: usize = 0x2d0;

pub fn load(
    kernel: &[u8],
    initrd: &[u8],
    role: GuestRole,
    tsc_khz: Option<u64>,
    networking: bool,
    storage_mailbox: bool,
    storage_read_only: bool,
    disk_smoke: Option<&DiskSmoke<'_>>,
) -> Result<u64, &'static str> {
    let role_option = match role {
        GuestRole::Single => "",
        GuestRole::Driver => " sill.role=driver",
        GuestRole::Application => " sill.role=application",
    };
    let mut command = CommandLine::new();
    write!(command, "{COMMAND}{role_option}").map_err(|_| "Linux command line overflow")?;
    if let Some(khz) = tsc_khz {
        write!(command, " tsc_early_khz={khz}").map_err(|_| "Linux command line overflow")?;
    }
    if networking {
        let irq = crate::svm::network::virtual_irq(role);
        let mmio = crate::virtio::NET_MMIO_BASE;
        write!(
            command,
            " sill.network=1 virtio_mmio.device=4K@{mmio:#x}:{irq}"
        )
        .map_err(|_| "Linux command line overflow")?;
        if role == GuestRole::Driver {
            write!(command, " pci=conf1").map_err(|_| "Linux command line overflow")?;
        }
    }
    let layout = role.boot_ram_layout(storage_mailbox);
    let usable_ram = layout.high.end;
    if storage_mailbox {
        write!(command, " sill.block=1").map_err(|_| "Linux command line overflow")?;
    }
    if storage_read_only {
        write!(command, " sill.block.ro=1").map_err(|_| "Linux command line overflow")?;
    }
    if let Some(smoke) = disk_smoke {
        write!(
            command,
            " sill.block.disk=1 sill.block.phase={} sill.block.nonce={}",
            smoke.phase, smoke.nonce,
        )
        .map_err(|_| "Linux command line overflow")?;
    }
    if usable_ram != GUEST_SIZE {
        write!(command, " sill.storage_mailbox={usable_ram:#x}")
            .map_err(|_| "Linux command line overflow")?;
    }
    let image = image::LinuxImage::parse(kernel, initrd.len(), usable_ram, command.len + 1)?;
    // SAFETY: This range is reserved for the guest in the monitor's linker layout.
    let ram =
        unsafe { slice::from_raw_parts_mut(GuestRam::for_role(role).base as *mut u8, GUEST_SIZE) };
    ram.fill(0);
    copy_to(ram, image.entry, image.payload);
    copy_to(ram, image.initrd, initrd);
    copy_to(ram, CMDLINE, &command.bytes[..command.len]);

    let params = &mut ram[BOOT_PARAMS..BOOT_PARAMS + 4096];
    copy_to(params, image::BOOT_HEADER, image.header);
    params[0x210] = 0xff;
    write_u32(params, 0x214, image.entry as u32);
    write_u32(params, 0x218, image.initrd as u32);
    write_u32(params, 0x21c, initrd.len() as u32);
    write_u32(params, 0x228, CMDLINE as u32);
    params[E820_COUNT] = 3;
    e820_entry(
        params,
        0,
        layout.low.start as u64,
        layout.low.len() as u64,
        1,
    );
    e820_entry(
        params,
        1,
        layout.low.end as u64,
        (layout.high.start - layout.low.end) as u64,
        2,
    );
    e820_entry(
        params,
        2,
        layout.high.start as u64,
        layout.high.len() as u64,
        1,
    );
    if usable_ram != GUEST_SIZE {
        e820_entry(
            params,
            3,
            usable_ram as u64,
            (GUEST_SIZE - usable_ram) as u64,
            2,
        );
        params[E820_COUNT] += 1;
    }

    copy_to(ram, GDT + 16, &0x00cf9b000000ffffu64.to_le_bytes());
    copy_to(ram, GDT + 24, &0x00cf93000000ffffu64.to_le_bytes());
    Ok(image.entry as u64)
}

struct CommandLine {
    bytes: [u8; 512],
    len: usize,
}

impl CommandLine {
    const fn new() -> Self {
        Self {
            bytes: [0; 512],
            len: 0,
        }
    }
}

impl Write for CommandLine {
    fn write_str(&mut self, value: &str) -> fmt::Result {
        let end = self.len + value.len();
        self.bytes
            .get_mut(self.len..end)
            .ok_or(fmt::Error)?
            .copy_from_slice(value.as_bytes());
        self.len = end;
        Ok(())
    }
}

fn copy_to(target: &mut [u8], offset: usize, data: &[u8]) {
    target[offset..offset + data.len()].copy_from_slice(data);
}

fn write_u32(target: &mut [u8], offset: usize, value: u32) {
    copy_to(target, offset, &value.to_le_bytes());
}

fn e820_entry(params: &mut [u8], index: usize, start: u64, size: u64, kind: u32) {
    let offset = E820_TABLE + index * 20;
    copy_to(params, offset, &start.to_le_bytes());
    copy_to(params, offset + 8, &size.to_le_bytes());
    write_u32(params, offset + 16, kind);
}
