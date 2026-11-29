#![allow(dead_code, unused_imports)]

mod virtio {
    include!("../src/virtio/mod.rs");

    use split::Queue;

    const RAM_SIZE: usize = 80;
    const AVAILABLE: usize = 32;
    const USED: usize = 40;

    fn two_entry_queue() -> Queue {
        let mut queue = Queue::default();
        queue.size = 2;
        queue.available = AVAILABLE as u64;
        queue.used = USED as u64;
        queue.ready = true;
        queue
    }

    #[kani::proof]
    #[kani::unwind(5)]
    fn completion_writes_exactly_the_selected_used_entry_and_index() {
        let mut queue = two_entry_queue();
        let mut ram: [u8; RAM_SIZE] = kani::any();
        let head: u16 = kani::any();
        let len: u32 = kani::any();
        let second_entry: bool = kani::any();
        if second_entry {
            queue.complete(&mut ram, 0, 0).unwrap();
        }

        let before = ram;
        let irq = queue.complete(&mut ram, head, len).unwrap();
        assert_eq!(irq, before[AVAILABLE] & 1 == 0);

        let entry = USED + 4 + usize::from(second_entry) * 8;
        let index = u16::from(second_entry) + 1;
        let byte: usize = kani::any();
        kani::assume(byte < RAM_SIZE);
        let expected = if (USED + 2..USED + 4).contains(&byte) {
            index.to_le_bytes()[byte - USED - 2]
        } else if (entry..entry + 4).contains(&byte) {
            u32::from(head).to_le_bytes()[byte - entry]
        } else if (entry + 4..entry + 8).contains(&byte) {
            len.to_le_bytes()[byte - entry - 4]
        } else {
            before[byte]
        };
        assert_eq!(ram[byte], expected);
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn a_two_descriptor_receive_copies_only_to_its_ordered_buffers() {
        let queue = two_entry_queue();
        let mut ram: [u8; RAM_SIZE] = kani::any();
        let backward = kani::any::<bool>();
        let (first, second) = if backward {
            (72usize, 64usize)
        } else {
            (64, 72)
        };
        let len_a: usize = kani::any_where(|&len| len <= 4);
        let len_b: usize = kani::any_where(|&len| len <= 4);
        ram[..8].copy_from_slice(&(first as u64).to_le_bytes());
        ram[8..12].copy_from_slice(&(len_a as u32).to_le_bytes());
        ram[12..16].copy_from_slice(&[3, 0, 1, 0]);
        ram[16..24].copy_from_slice(&(second as u64).to_le_bytes());
        ram[24..28].copy_from_slice(&(len_b as u32).to_le_bytes());
        ram[28..30].copy_from_slice(&[2, 0]);
        ram[AVAILABLE + 2..AVAILABLE + 6].copy_from_slice(&[1, 0, 0, 0]);
        let mut expected = ram;

        let chain = queue.next_chain(&ram, Some(true)).unwrap().unwrap();
        let source: [u8; 8] = kani::any();
        chain
            .copy_in(&mut ram, &source[..len_a + len_b], 0)
            .unwrap();
        expected[first..first + len_a].copy_from_slice(&source[..len_a]);
        expected[second..second + len_b].copy_from_slice(&source[len_a..len_a + len_b]);

        let byte: usize = kani::any();
        kani::assume(byte < RAM_SIZE);
        assert_eq!(ram[byte], expected[byte]);
    }
}
