use super::{Error, Queue};

#[test]
fn rejects_oversized_copies_before_touching_memory() {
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
    ram[0x11c..0x11e].copy_from_slice(&0u16.to_le_bytes());
    ram[0x202..0x204].copy_from_slice(&1u16.to_le_bytes());
    ram[0x800..0x802].copy_from_slice(b"rd");
    let chain = queue.next_chain(&ram, false).unwrap().unwrap();
    let mut read = [0; 4];
    assert_eq!(chain.copy_out(&ram, 1, &mut read), Err(Error::Descriptor));
    assert_eq!(read, [0; 4]);
    chain.copy_out(&ram, 0, &mut read).unwrap();
    assert_eq!(read, [b'r', b'd', 0, 0]);

    ram[0x10c] = 3;
    ram[0x11c] = 2;
    let writable = queue.next_chain(&ram, true).unwrap().unwrap();
    assert_eq!(
        writable.copy_in(&mut ram, b"excess", 0),
        Err(Error::Descriptor)
    );
    assert_eq!(&ram[0x800..0x802], b"rd");
    assert_eq!(&ram[0x810..0x812], &[0, 0]);
}
