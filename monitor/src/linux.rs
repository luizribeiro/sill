use core::{fmt, fmt::Write, slice};

use crate::{
    boot_options::DiskSmoke,
    memory::{BootRamLayout, GUEST_SIZE, GuestRam, GuestRole, storage_layout::MailboxLayout},
};

#[path = "linux_image.rs"]
mod image;
#[path = "linux/managed.rs"]
pub(crate) mod managed;

pub const GDT: usize = 0x5000;
pub const BOOT_PARAMS: usize = 0x7000;
pub const STACK: usize = 0x9000;

const CMDLINE: usize = 0x20000;
const COMMAND: &str = "console=ttyS0,115200 rdinit=/init nokaslr acpi=off noapic nolapic nosmp clocksource=tsc tsc=reliable earlycon=uart8250,io,0x3f8,115200 quiet";
const E820_COUNT: usize = 0x1e8;
const E820_TABLE: usize = 0x2d0;

pub type BootWrite = fn(usize, &[u8]) -> Result<(), &'static str>;

fn boot_command(
    role: GuestRole,
    guest_serial: bool,
    tsc_khz: Option<u64>,
    linux_smp: bool,
) -> Result<CommandLine, &'static str> {
    let role_option = match role {
        GuestRole::Single => "",
        GuestRole::Driver => " sill.role=driver",
        GuestRole::Application | GuestRole::ApplicationPeer => " sill.role=application",
    };
    let mut command = CommandLine::new();
    let base = if linux_smp {
        "console=ttyS0,115200 rdinit=/init nokaslr nox2apic maxcpus=2 tsc=reliable clocksource=tsc earlycon=uart8250,io,0x3f8,115200 loglevel=8 apic=debug"
    } else {
        COMMAND
    };
    write!(command, "{base}{role_option}").map_err(|_| "Linux command line overflow")?;
    if guest_serial {
        write!(command, " sill.serial").map_err(|_| "Linux command line overflow")?;
    }
    if let Some(khz) = tsc_khz {
        write!(command, " tsc_early_khz={khz}").map_err(|_| "Linux command line overflow")?;
    }
    Ok(command)
}

pub fn load(
    kernel: &[u8],
    initrd: &[u8],
    role: GuestRole,
    tsc_khz: Option<u64>,
    network_guests: Option<usize>,
    storage_mailbox: Option<MailboxLayout>,
    storage_read_only: bool,
    storage_ready: bool,
    storage_select: bool,
    storage_manual: bool,
    configured_disk_bytes: Option<u64>,
    persistent_store: bool,
    storage_restore: bool,
    guest_serial: bool,
    disk_smoke: Option<&DiskSmoke<'_>>,
    linux_smp: bool,
    sparse_write: Option<BootWrite>,
) -> Result<u64, &'static str> {
    let mut command = boot_command(role, guest_serial, tsc_khz, linux_smp)?;
    if let Some(network_guests) = network_guests {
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
        if role == GuestRole::ApplicationPeer
            || (role == GuestRole::Driver && network_guests == crate::memory::MAX_GUESTS)
        {
            write!(command, " sill.net.peer").map_err(|_| "Linux command line overflow")?;
        }
    }
    let mut layout = role.boot_ram_layout(storage_mailbox.is_some());
    layout.high.end = role.ram_size_with_mailboxes(storage_mailbox);
    let usable_ram = layout.high.end;
    if storage_mailbox.is_some() {
        write!(command, " sill.block=1").map_err(|_| "Linux command line overflow")?;
    }
    if storage_mailbox == Some(MailboxLayout::Pair) {
        write!(command, " sill.block.pair=1").map_err(|_| "Linux command line overflow")?;
    }
    if storage_manual {
        write!(command, " sill.block.manual=1").map_err(|_| "Linux command line overflow")?;
    }
    if (storage_manual || storage_mailbox == Some(MailboxLayout::Pair))
        && role.is_application()
        && network_guests.is_some()
    {
        let base = crate::svm::storage::MMIO_BASE;
        let irq = crate::svm::storage::IRQ;
        write!(command, " virtio_mmio.device=4K@{base:#x}:{irq}")
            .map_err(|_| "Linux command line overflow")?;
    }
    if storage_read_only {
        write!(command, " sill.block.ro=1").map_err(|_| "Linux command line overflow")?;
    }
    if storage_ready {
        write!(command, " sill.block.ready=1").map_err(|_| "Linux command line overflow")?;
    }
    if storage_select {
        write!(command, " sill.block.select=1").map_err(|_| "Linux command line overflow")?;
        if let Some(bytes) = configured_disk_bytes {
            write!(command, " sill.block.bytes={bytes}")
                .map_err(|_| "Linux command line overflow")?;
        }
    }
    if persistent_store {
        write!(command, " sill.block.store=1").map_err(|_| "Linux command line overflow")?;
    }
    if storage_restore && role == GuestRole::Driver {
        write!(command, " sill.block.restore=1").map_err(|_| "Linux command line overflow")?;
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
    let command_bytes = &command.bytes[..command.len];
    if let Some(write) = sparse_write {
        write_boot_image(&image, initrd, command_bytes, &layout, write)?;
        write(STACK - 1, &[0])?;
    } else {
        // SAFETY: This range is reserved for the guest in the monitor's linker layout.
        let ram = unsafe {
            slice::from_raw_parts_mut(GuestRam::for_role(role).base as *mut u8, GUEST_SIZE)
        };
        ram.fill(0);
        write_boot_image(&image, initrd, command_bytes, &layout, |gpa, data| {
            let end = gpa
                .checked_add(data.len())
                .ok_or("Linux boot write overflows")?;
            ram.get_mut(gpa..end)
                .ok_or("Linux boot write exceeds guest RAM")?
                .copy_from_slice(data);
            Ok(())
        })?;
        #[cfg(feature = "linux-smp-fixture")]
        if linux_smp {
            const GPA: usize = 0xe0000;
            const BLOB: &[u8; 4096] = include_bytes!(env!("SILL_LINUX_SMP_ACPI"));
            assert!(role == GuestRole::Application);
            assert!(layout.low.end <= GPA && GPA + BLOB.len() <= layout.high.start);
            copy_to(ram, GPA, BLOB);
            copy_to(ram, BOOT_PARAMS + 0x70, &(GPA as u64).to_le_bytes());
        }
    }
    Ok(image.entry as u64)
}

fn write_boot_image(
    image: &image::LinuxImage<'_>,
    initrd: &[u8],
    command: &[u8],
    layout: &BootRamLayout,
    mut write: impl FnMut(usize, &[u8]) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    write(image.entry, image.payload)?;
    write(image.initrd, initrd)?;
    write(CMDLINE, command)?;
    write(CMDLINE + command.len(), &[0])?;

    let usable_ram = layout.high.end;
    let mut params = [0; 4096];
    copy_to(&mut params, image::BOOT_HEADER, image.header);
    params[0x210] = 0xff;
    write_u32(&mut params, 0x214, image.entry as u32);
    write_u32(&mut params, 0x218, image.initrd as u32);
    write_u32(&mut params, 0x21c, initrd.len() as u32);
    write_u32(&mut params, 0x228, CMDLINE as u32);
    params[E820_COUNT] = 3;
    e820_entry(
        &mut params,
        0,
        layout.low.start as u64,
        layout.low.len() as u64,
        1,
    );
    e820_entry(
        &mut params,
        1,
        layout.low.end as u64,
        (layout.high.start - layout.low.end) as u64,
        2,
    );
    e820_entry(
        &mut params,
        2,
        layout.high.start as u64,
        layout.high.len() as u64,
        1,
    );
    if usable_ram != GUEST_SIZE {
        e820_entry(
            &mut params,
            3,
            usable_ram as u64,
            (GUEST_SIZE - usable_ram) as u64,
            2,
        );
        params[E820_COUNT] += 1;
    }

    write(BOOT_PARAMS, &params)?;
    write(GDT + 16, &0x00cf9b000000ffffu64.to_le_bytes())?;
    write(GDT + 24, &0x00cf93000000ffffu64.to_le_bytes())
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
