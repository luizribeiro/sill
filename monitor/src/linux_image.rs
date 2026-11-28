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
        command_size: usize,
    ) -> Result<Self, &'static str> {
        if kernel.len() < MIN_HEADER_END
            || kernel[0x1fe..0x200] != [0x55, 0xaa]
            || &kernel[0x202..0x206] != b"HdrS"
            || read::<2>(kernel, 0x206) < 0x020c
            || read::<2>(kernel, 0x236) & 1 == 0
            || kernel[0x211] & 1 == 0
        {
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
        let declared_size = read::<4>(kernel, 0x1f4) * 16;
        if declared_size == 0 || payload.len() < declared_size {
            return Err("truncated Linux protected-mode payload");
        }
        let entry = if kernel[0x234] == 0 {
            ONE_MIB
        } else {
            let entry = read::<8>(kernel, 0x258);
            let alignment = read::<4>(kernel, 0x230);
            if entry < ONE_MIB || !alignment.is_power_of_two() || entry % alignment != 0 {
                return Err("invalid Linux preferred load address");
            }
            entry
        };
        let kernel_span = core::cmp::max(payload.len(), read::<4>(kernel, 0x260));
        let initrd_limit = core::cmp::min(ram_size, read::<4>(kernel, 0x22c) + 1);
        let initrd = initrd_limit
            .checked_sub(initrd_size)
            .filter(|_| initrd_size > 0)
            .ok_or("initramfs does not fit in guest RAM")?
            & !(PAGE_SIZE - 1);
        if entry
            .checked_add(kernel_span)
            .is_none_or(|end| end > initrd)
        {
            return Err("Linux kernel overlaps initramfs");
        }
        if command_size > read::<4>(kernel, 0x238) + 1 {
            return Err("Linux command line exceeds kernel limit");
        }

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
