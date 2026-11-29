use crate::{
    INITRD, KERNEL,
    memory::{BootRamLayout, GuestRole},
    svm::demand::eager_retirement::ScrubbedAppRam,
};

use super::{CommandLine, boot_command, image::LinuxImage, write_boot_image};

const COPY_BUDGET: usize = 128 * 1024;

pub(crate) struct Preparation {
    image: LinuxImage<'static>,
    command: CommandLine,
    layout: BootRamLayout,
    copied: usize,
}

impl Preparation {
    pub(crate) fn new(_ram: ScrubbedAppRam, tsc_khz: u64) -> Result<Self, &'static str> {
        let layout = GuestRole::Application.boot_ram_layout(false);
        let command = boot_command(GuestRole::Application, true, Some(tsc_khz), false)?;
        let image = LinuxImage::parse(KERNEL, INITRD.len(), layout.high.end, command.len + 1)?;
        Ok(Self {
            image,
            command,
            layout,
            copied: 0,
        })
    }

    pub(crate) fn step(&mut self, ram: &mut [u8]) -> Result<Option<u64>, &'static str> {
        let mut visited = 0;
        let limit = self.copied + COPY_BUDGET;
        write_boot_image(
            &self.image,
            INITRD,
            &self.command.bytes[..self.command.len],
            &self.layout,
            |gpa, data| {
                let after = visited + data.len();
                let first = self.copied.max(visited);
                let last = limit.min(after);
                if first < last {
                    let start = first - visited;
                    let end = last - visited;
                    ram.get_mut(gpa + start..gpa + end)
                        .ok_or("managed Application write exceeds its RAM window")?
                        .copy_from_slice(&data[start..end]);
                }
                visited = after;
                Ok(())
            },
        )?;
        self.copied = limit.min(visited);
        Ok((self.copied == visited).then_some(self.image.entry as u64))
    }
}
