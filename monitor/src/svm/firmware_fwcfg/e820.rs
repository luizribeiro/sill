const FILE_DIRECTORY: u16 = 0x19;
const FILE_SELECTOR: u16 = 0x20;
const FILE_NAME: &[u8] = b"etc/e820";
const RECORD_BYTES: usize = 20;
const DIRECTORY_BYTES: usize = 4 + 64;

pub(super) struct E820 {
    directory: [u8; DIRECTORY_BYTES],
    ram: [u8; RECORD_BYTES],
}

impl E820 {
    pub(super) fn new(guest_ram_bytes: u64) -> Self {
        let mut directory = [0; DIRECTORY_BYTES];
        directory[..4].copy_from_slice(&1u32.to_be_bytes());
        directory[4..8].copy_from_slice(&(RECORD_BYTES as u32).to_be_bytes());
        directory[8..10].copy_from_slice(&FILE_SELECTOR.to_be_bytes());
        directory[12..12 + FILE_NAME.len()].copy_from_slice(FILE_NAME);

        // OVMF derives low memory from the contiguous envelope. The legacy
        // aliases retain their separate NPT permissions.
        let mut ram = [0; RECORD_BYTES];
        ram[8..16].copy_from_slice(&guest_ram_bytes.to_le_bytes());
        ram[16..20].copy_from_slice(&1u32.to_le_bytes());
        Self { directory, ram }
    }

    pub(super) fn item(&self, selector: u16) -> Option<&[u8]> {
        match selector {
            FILE_DIRECTORY => Some(&self.directory),
            FILE_SELECTOR => Some(&self.ram),
            _ => None,
        }
    }
}

#[cfg(test)]
#[test]
fn advertises_the_guest_ram_extent_as_a_read_only_e820_file() {
    let mut device = super::FwCfg::with_guest_ram(0x1000_0000);
    assert_eq!(device.access(0x510, 2, Some(0x19)), Some(0));
    let directory: [u8; 68] = core::array::from_fn(|_| device.read_byte());
    assert_eq!(u32::from_be_bytes(directory[..4].try_into().unwrap()), 1);
    assert_eq!(u32::from_be_bytes(directory[4..8].try_into().unwrap()), 20);
    let selector = u16::from_be_bytes(directory[8..10].try_into().unwrap());
    assert_eq!(selector, 0x20);
    assert_eq!(&directory[10..21], b"\0\0etc/e820\0");
    assert_eq!(&directory[21..], &[0; 47]);

    assert_eq!(device.access(0x510, 2, Some(u32::from(selector))), Some(0));
    for _ in 0..20 {
        assert_eq!(device.access(0x511, 1, Some(0xff)), Some(0));
    }
    let entry: [u8; 20] = core::array::from_fn(|_| device.read_byte());
    assert_eq!(u64::from_le_bytes(entry[..8].try_into().unwrap()), 0);
    assert_eq!(
        u64::from_le_bytes(entry[8..16].try_into().unwrap()),
        0x1000_0000
    );
    assert_eq!(u32::from_le_bytes(entry[16..].try_into().unwrap()), 1);
    assert_eq!(device.read_byte(), 0);
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(70)]
fn selector_serves_only_the_configured_e820_directory_and_extent() {
    let bytes: u64 = kani::any();
    let write_flag: bool = kani::any();
    let mut device = super::FwCfg::with_guest_ram(bytes);
    let write_flag = if write_flag { 0x4000 } else { 0 };
    let mut directory = [0; 68];
    directory[..21].copy_from_slice(b"\0\0\0\x01\0\0\0\x14\0\x20\0\0etc/e820\0");
    assert_eq!(device.access(0x510, 2, Some(0x19 | write_flag)), Some(0));
    for byte in directory {
        assert_eq!(device.read_byte(), byte);
    }
    assert_eq!(device.read_byte(), 0);

    let mut record = [0; 20];
    record[8..16].copy_from_slice(&bytes.to_le_bytes());
    record[16] = 1;
    assert_eq!(device.access(0x510, 2, Some(0x20 | write_flag)), Some(0));
    for byte in record {
        assert_eq!(device.access(0x511, 1, Some(kani::any())), Some(0));
        assert_eq!(device.read_byte(), byte);
    }
    assert_eq!(device.read_byte(), 0);
}
