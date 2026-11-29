#![allow(dead_code)]

#[path = "../src/memory.rs"]
mod memory;

const PAGE_SIZE: usize = 4096;

mod pool {
    include!("../src/svm/demand/frames/pool.rs");

    #[kani::proof]
    fn frame_indices_are_aligned_contained_and_injective() {
        let index: usize = kani::any();
        let other_index: usize = kani::any();
        let expected = APP_BASE as u128 + index as u128 * 4096;
        let end = APP_BASE as u128 + GUEST_SIZE as u128;
        let address = frame_address(index);
        assert_eq!(address.is_some(), expected + 4096 <= end);
        if let Some(address) = address {
            assert_eq!(address as u128, expected);
            assert_eq!(address & 4095, 0);
            if let Some(other) = frame_address(other_index) {
                assert_eq!(address == other, index == other_index);
            }
        }
    }

    #[kani::proof]
    fn reservations_and_repeats_preserve_exact_leaf_permissions() {
        let limit: usize = kani::any();
        let used: usize = kani::any();
        kani::assume(0 < limit && limit <= PAGE_COUNT && used <= limit);
        let previous: u64 = kani::any();
        let flags: u64 = kani::any();
        let mut pool = Pool::new();
        pool.set_limit(limit);
        pool.used = used;
        let result = pool.map(previous, flags);
        let valid_flags = flags == 5 || flags == 7;

        if previous == 0 && valid_flags && used < limit {
            let mapping = result.unwrap();
            let expected = APP_BASE + 4096 * used;
            assert!(mapping.newly_mapped);
            assert_eq!(mapping.frame, expected);
            assert_eq!(mapping.entry, expected as u64 + flags);
            assert_eq!(pool.resident(), used + 1);
            return;
        }
        assert_eq!(pool.resident(), used);
        assert_eq!(result == Err(MapError::Limit), previous == 0 && valid_flags && used == limit);
        let physical = (previous >> 12) & ((1 << 40) - 1);
        let physical = physical * 4096;
        let issued =
            physical >= APP_BASE as u64 && physical + 4096 <= APP_BASE as u64 + used as u64 * 4096;
        let exact = u128::from(previous & !0x60) == u128::from(physical) + u128::from(flags);
        assert_eq!(result.is_ok(), valid_flags && issued && exact);
        if let Ok(mapping) = result {
            assert!(!mapping.newly_mapped);
            assert_eq!(mapping.frame as u64, physical);
            assert_eq!(mapping.entry, previous);
        }
    }

    #[kani::proof]
    fn retirement_is_permanent_and_preserves_the_issued_prefix() {
        let used: usize = kani::any();
        kani::assume(used <= PAGE_COUNT);
        let mut pool = Pool::new();
        pool.used = used;
        assert_eq!(pool.retire(), Some(used));
        assert_eq!(pool.resident(), 0);
        assert_eq!(pool.map(kani::any(), kani::any()), Err(MapError::Invalid));
        assert_eq!(pool.retire(), None);
        assert_eq!(pool.used, used);
        assert!(pool.retired);
    }

    #[kani::proof]
    #[kani::unwind(33)]
    fn each_scrub_step_is_confirmed_bounded_and_never_reopens_the_pool() {
        let used: usize = kani::any();
        let cursor: usize = kani::any();
        let retired: bool = kani::any();
        let confirmed: bool = kani::any();
        kani::assume(cursor <= used && used <= PAGE_COUNT);
        let mut pool = Pool {
            used,
            retired,
            scrubbed: cursor,
            limit: PAGE_COUNT,
        };
        let mut calls = 0;
        let completed = pool.scrub(confirmed, |frame| {
            assert!(retired && confirmed);
            assert!(cursor + calls < used);
            assert_eq!(frame, APP_BASE + (cursor + calls) * PAGE_SIZE);
            calls += 1;
        });
        let expected = if retired && confirmed {
            (used - cursor).min(SCRUB_BATCH)
        } else {
            0
        };
        assert_eq!(calls, expected);
        assert_eq!(pool.scrubbed, cursor + expected);
        assert_eq!(pool.used, used);
        assert_eq!(pool.retired, retired);
        assert_eq!(
            completed,
            (calls > 0 && cursor + calls == used).then_some(used)
        );
    }
}
