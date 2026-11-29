#![allow(dead_code)]

mod interrupts {
    include!("../src/svm/smp/interrupts.rs");

    fn has_vector(bank: &[u32; 8], vector: u8) -> bool {
        bank[usize::from(vector / 32)] & (1 << (vector % 32)) != 0
    }

    fn assert_same_bank(actual: &[u32; 8], expected: &[u32; 8]) {
        for (actual, expected) in actual.iter().zip(expected) {
            assert_eq!(*actual, *expected);
        }
    }

    #[kani::proof]
    #[kani::unwind(17)]
    fn admits_the_highest_eligible_pending_vector_and_only_moves_that_vector() {
        let pending: [u32; 8] = kani::any();
        let in_service: [u32; 8] = kani::any();
        let task: u8 = kani::any();
        let probe: u8 = kani::any();
        kani::assume(pending[0] & 0xffff == 0 && in_service[0] & 0xffff == 0);
        let mut interrupts = Interrupts {
            pending,
            in_service,
        };
        let priority = (1..16usize).fold(task >> 4, |priority, class| {
            let class_mask = 0xffffu32 << ((class % 2) * 16);
            if in_service[class / 2] & class_mask != 0 {
                priority.max(class as u8)
            } else {
                priority
            }
        });
        let eligible = |v: u8| has_vector(&pending, v) && v >> 4 > priority;

        match interrupts.accept(u32::from(task)) {
            Some(vector) => {
                assert!(eligible(vector));
                assert!(!eligible(probe) || probe <= vector);
                let mut expected_pending = pending;
                let mut expected_service = in_service;
                let word = usize::from(vector / 32);
                let mask = 1 << (vector % 32);
                expected_pending[word] &= !mask;
                expected_service[word] |= mask;
                assert_same_bank(&interrupts.pending, &expected_pending);
                assert_same_bank(&interrupts.in_service, &expected_service);
            }
            None => {
                assert!(!eligible(probe));
                assert_same_bank(&interrupts.pending, &pending);
                assert_same_bank(&interrupts.in_service, &in_service);
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(9)]
    fn eoi_clears_only_the_highest_in_service_vector() {
        let pending: [u32; 8] = kani::any();
        let in_service: [u32; 8] = kani::any();
        let probe: u8 = kani::any();
        let peer: u8 = kani::any();
        kani::assume(pending[0] & 0xffff == 0 && in_service[0] & 0xffff == 0);
        let mut interrupts = Interrupts {
            pending,
            in_service,
        };
        interrupts.eoi();

        assert_same_bank(&interrupts.pending, &pending);
        let mut removed = 0;
        for (before, after) in in_service.into_iter().zip(interrupts.in_service) {
            assert_eq!(after & !before, 0);
            removed += (before & !after).count_ones();
        }
        assert_eq!(removed, u32::from(in_service.iter().any(|word| *word != 0)));
        if has_vector(&in_service, probe) && !has_vector(&interrupts.in_service, probe) {
            assert!(!has_vector(&in_service, peer) || peer <= probe);
        }
    }
}
