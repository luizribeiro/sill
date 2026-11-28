pub const BOOT_HEADER: usize = 0x1f1;
const MIN_HEADER_END: usize = 0x264;
const ONE_MIB: usize = 0x100000;
const PAGE_SIZE: usize = 4096;

#[derive(Debug)]
pub struct LinuxImage<'a> {
    pub header: &'a [u8],
    pub payload: &'a [u8],
    pub entry: usize,
    pub initrd: usize,
}

impl<'a> LinuxImage<'a> {
    pub fn parse(
        kernel: &'a [u8],
        initrd_size: usize,
        ram_size: usize,
        _command_size: usize,
    ) -> Result<Self, &'static str> {
        if kernel.len() < MIN_HEADER_END {
            return Err("expected a modern x86-64 Linux bzImage");
        }

        let header_end = 0x202 + kernel[0x201] as usize;
        let setup = if kernel[0x1f1] == 0 { 4 } else { kernel[0x1f1] };
        let payload_offset = (setup as usize + 1) * 512;
        if !(MIN_HEADER_END..=payload_offset).contains(&header_end)
            || payload_offset >= kernel.len()
        {
            return Err("invalid Linux setup header or missing payload");
        }

        let payload = &kernel[payload_offset..];
        let entry = if kernel[0x234] == 0 {
            ONE_MIB
        } else {
            read::<8>(kernel, 0x258)
        };
        let initrd_limit = core::cmp::min(ram_size, read::<4>(kernel, 0x22c) + 1);
        let initrd = initrd_limit
            .checked_sub(initrd_size)
            .filter(|_| initrd_size > 0)
            .ok_or("initramfs does not fit in guest RAM")?
            & !(PAGE_SIZE - 1);
        Ok(Self {
            header: &kernel[BOOT_HEADER..header_end],
            payload,
            entry,
            initrd,
        })
    }
}

fn read<const N: usize>(image: &[u8], offset: usize) -> usize {
    let mut bytes = [0; 8];
    bytes[..N].copy_from_slice(&image[offset..offset + N]);
    u64::from_le_bytes(bytes) as usize
}
