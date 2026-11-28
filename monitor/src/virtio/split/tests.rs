use super::{Error, Queue};

#[test]
fn mixed_chains_copy_only_in_the_allowed_direction() {
    let mut ram = [0; 4096];
    let queue = Queue {
        size: 8,
        descriptor: 0x100,
        available: 0x200,
        used: 0x300,
        ready: true,
        ..Queue::default()
    };
    ram[0x100..0x108].copy_from_slice(&0x800u64.to_le_bytes());
    ram[0x108..0x10c].copy_from_slice(&2u32.to_le_bytes());
    ram[0x10c..0x110].copy_from_slice(&[1, 0, 1, 0]);
    ram[0x110..0x118].copy_from_slice(&0x810u64.to_le_bytes());
    ram[0x118..0x11c].copy_from_slice(&2u32.to_le_bytes());
    ram[0x11c..0x11e].copy_from_slice(&2u16.to_le_bytes());
    ram[0x202..0x204].copy_from_slice(&1u16.to_le_bytes());
    ram[0x800..0x802].copy_from_slice(b"rd");
    assert!(matches!(
        queue.next_chain(&ram, Some(false)),
        Err(Error::Descriptor)
    ));
    assert!(matches!(
        queue.next_chain(&ram, Some(true)),
        Err(Error::Descriptor)
    ));

    let chain = queue.next_chain(&ram, None).unwrap().unwrap();
    assert_eq!((chain.readable_len(), chain.writable_len()), (2, 2));
    let mut read = [0; 2];
    assert_eq!(chain.copy_out(&ram, 1, &mut read), Err(Error::Descriptor));
    assert_eq!(read, [0, 0]);
    chain.copy_out(&ram, 0, &mut read).unwrap();
    assert_eq!(&read, b"rd");
    assert_eq!(chain.copy_in(&mut ram, b"wr!", 0), Err(Error::Descriptor));
    assert_eq!(&ram[0x810..0x812], &[0, 0]);
    chain.copy_in(&mut ram, b"wr", 0).unwrap();
    assert_eq!(&ram[0x800..0x802], b"rd");
    assert_eq!(&ram[0x810..0x813], &[b'w', b'r', 0]);

    ram[0x10c] = 3;
    ram[0x11c] = 0;
    assert!(matches!(
        queue.next_chain(&ram, None),
        Err(Error::Descriptor)
    ));
}
