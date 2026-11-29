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

#[test]
fn firmware_reset_and_timeout_drain_without_writing_the_next_chain() {
    for reset in [false, true] {
        let memory = MailboxMemory::new();
        // SAFETY: The tests serialize one monitor and one Driver endpoint.
        let (driver, volume, mut backing) = unsafe {
            backend::connect_with_capacity(
                NonNull::from(&memory).cast(),
                MAILBOX_SIZE,
                2 * BYTES as u64,
            )
        };
        let mut driver = driver.bind_attachment(None, volume).unwrap();
        let mut guest = Guest::firmware(&memory, 2 * SECTORS);
        guest.block.set_timeout_ticks(8);
        let old_data = vec![0x5a; BYTES];
        let new_data = vec![0xa5; BYTES];
        backing.write(0, &old_data).unwrap();
        backing.write(BYTES as u64, &new_data).unwrap();
        let mut staging = vec![0xff; BYTES];
        let staging: &mut [u8; BYTES] = staging.as_mut_slice().try_into().unwrap();

        guest.ram[DATA..DATA_END].fill(0x77);
        guest.ram[DATA_END] = 0x98;
        guest.request(0, 0, BYTES);
        guest
            .block
            .poll_firmware(&mut guest.ram, 0, staging)
            .unwrap();
        let used = if reset {
            guest.block.write(0x070, 0);
            guest.initialize();
            0
        } else {
            guest
                .block
                .poll_firmware(&mut guest.ram, 8, staging)
                .unwrap();
            assert_eq!(guest.ram[FIRMWARE_STATUS], 1);
            assert_eq!(guest.last_used_length(), BYTES as u32 + 1);
            assert!(guest.ram[DATA..DATA_END].iter().all(|&byte| byte == 0));
            assert_eq!(guest.ram[DATA_END], 0x98);
            1
        };
        assert_eq!(guest.used(), used);

        guest.ram[DATA..DATA_END].fill(0x33);
        guest.request(0, SECTORS, BYTES);
        assert!(driver.poll());
        guest
            .block
            .poll_firmware(&mut guest.ram, 9, staging)
            .unwrap();
        assert_eq!(guest.used(), used);
        assert_eq!(guest.ram[FIRMWARE_STATUS], 0xff);
        assert!(guest.ram[DATA..DATA_END].iter().all(|&byte| byte == 0x33));
        assert!(staging.iter().all(|&byte| byte == 0xff));

        assert!(driver.poll());
        guest
            .block
            .poll_firmware(&mut guest.ram, 10, staging)
            .unwrap();
        assert_eq!(guest.used(), used + 1);
        assert_eq!(guest.ram[FIRMWARE_STATUS], 0);
        assert_eq!(&guest.ram[DATA..DATA_END], new_data.as_slice());
        assert!(!driver.poll());
    }
}

#[test]
fn firmware_ceiling_does_not_expand_the_legacy_or_write_paths() {
    let memory = MailboxMemory::new();
    let mut staging = vec![0xff; BYTES];
    let staging: &mut [u8; BYTES] = staging.as_mut_slice().try_into().unwrap();
    let mut legacy = Guest::new(&memory);
    assert_eq!(legacy.block.read(0x108), 4096);
    assert_eq!(legacy.block.read(0x10c), 1);
    assert_eq!(
        legacy.block.poll_firmware(&mut legacy.ram, 0, staging),
        Err(Error::Storage)
    );
    for (command, bytes, expected) in [(1, BYTES, Ok(())), (0, BYTES + 512, Err(Error::Descriptor))]
    {
        let mut guest = Guest::firmware(&memory, 2 * SECTORS);
        guest.request(command, 0, bytes);
        assert_eq!(
            guest.block.poll_firmware(&mut guest.ram, 0, staging),
            expected
        );
        assert_eq!(guest.used(), u16::from(command == 1));
        assert_eq!(
            guest.ram[FIRMWARE_STATUS],
            if command == 1 { 1 } else { 0xff }
        );
        assert!(staging.iter().all(|&byte| byte == 0xff));
    }
}
