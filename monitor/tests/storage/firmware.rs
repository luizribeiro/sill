use super::{
    BlockMailbox, Error, MAILBOX_SIZE, MailboxMemory, backend,
    guest::{DATA, FIRMWARE_STATUS, Guest},
};
use std::ptr::NonNull;

const BYTES: usize = BlockMailbox::FIRMWARE_READ_BYTES;
const SECTORS: u64 = (BYTES / 512) as u64;
const DATA_END: usize = DATA + BYTES;

#[test]
fn maximum_firmware_read_uses_one_ticket_and_the_cached_guest_chain() {
    let memory = MailboxMemory::new();
    // SAFETY: Poll the real Driver and monitor endpoints serially for this live slot.
    let (driver, volume, mut backing) = unsafe {
        backend::connect_with_capacity(NonNull::from(&memory).cast(), MAILBOX_SIZE, BYTES as u64)
    };
    let mut driver = driver.bind_attachment(None, volume).unwrap();
    let mut guest = Guest::firmware(&memory, SECTORS);
    let expected: Vec<u8> = (0..BYTES).map(|index| (index % 251) as u8).collect();
    backing.write(0, &expected).unwrap();
    let mut staging = vec![0xff; BYTES];
    let staging: &mut [u8; BYTES] = staging.as_mut_slice().try_into().unwrap();
    assert_eq!(guest.block.read(0x108), BYTES as u32);
    assert_eq!(guest.block.read(0x10c), 1);

    guest.ram[DATA - 1..=DATA_END].fill(0xaa);
    guest.request(0, 0, BYTES);
    assert_eq!(guest.block.poll(&mut guest.ram, 0), Err(Error::Storage));
    assert!(!driver.poll());
    guest
        .block
        .poll_firmware(&mut guest.ram, 1, staging)
        .unwrap();
    assert_eq!(guest.used(), 0);
    assert!(driver.poll());
    assert!(!driver.poll());
    assert_eq!(
        guest
            .block
            .poll_firmware(&mut vec![0; FIRMWARE_STATUS + 1], 2, staging),
        Err(Error::Memory)
    );
    assert!(staging.iter().all(|&byte| byte == 0xff));

    guest
        .block
        .poll_firmware(&mut guest.ram, 2, staging)
        .unwrap();
    assert_eq!(guest.used(), 1);
    assert_eq!(guest.last_used_length(), BYTES as u32 + 1);
    assert_eq!(guest.ram[FIRMWARE_STATUS], 0);
    assert_eq!(&guest.ram[DATA..DATA_END], expected.as_slice());
    assert_eq!((guest.ram[DATA - 1], guest.ram[DATA_END]), (0xaa, 0xaa));
    assert!(!driver.poll());
}
