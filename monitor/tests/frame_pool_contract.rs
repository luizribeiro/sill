#[allow(dead_code)]
#[path = "../src/memory.rs"]
mod memory;

const PAGE_SIZE: usize = 4096;

mod pool {
    include!("../src/svm/demand/frames/pool.rs");

    #[test]
    fn maps_out_of_order_and_preserves_the_existing_leaf() {
        let mut pool = Pool::new();
        let mut leaves = [0; 8];
        for (index, gpa) in [6, 4, 1].into_iter().enumerate() {
            let result = pool.map(leaves[gpa], RAM).unwrap();
            assert!(result.newly_mapped);
            assert_eq!(result.frame, APP_BASE + index * PAGE_SIZE);
            assert_ne!(result.frame, APP_BASE + gpa * PAGE_SIZE);
            leaves[gpa] = result.entry | ACCESSED_DIRTY;
        }
        let repeated = pool.map(leaves[6], RAM).unwrap();
        assert!(!repeated.newly_mapped);
        assert_eq!(repeated.frame, APP_BASE);
        assert_eq!(repeated.entry, leaves[6]);
        assert_eq!(pool.resident(), 3);
    }

    #[test]
    fn refuses_exhaustion_and_rejects_unissued_or_incompatible_leaves() {
        let mut pool = Pool::new();
        pool.used = PAGE_COUNT - 1;
        let last = frame_address(PAGE_COUNT - 1).unwrap() as u64 | FIRMWARE;
        assert_eq!(pool.map(last, FIRMWARE), Err(MapError::Invalid));
        assert_eq!(pool.map(0, FIRMWARE).unwrap().entry, last);
        assert_eq!(pool.map(0, RAM), Err(MapError::Limit));
        assert_eq!(pool.map(last, RAM), Err(MapError::Invalid));
        assert_eq!(pool.map(last | (1 << 63), FIRMWARE), Err(MapError::Invalid));
        assert_eq!(pool.map(last, FIRMWARE).unwrap().entry, last);
        assert_eq!(pool.resident(), PAGE_COUNT);
    }

    #[test]
    fn configured_limit_guards_new_leaves_and_preserves_existing_leaves() {
        let mut pool = Pool::new();
        pool.set_limit(2);
        let firmware = pool.map(0, FIRMWARE).unwrap();
        let ram = pool.map(0, RAM).unwrap();
        assert_eq!(pool.map(0, RAM), Err(MapError::Limit));
        let repeated = pool.map(ram.entry | ACCESSED_DIRTY, RAM).unwrap();
        assert_eq!(repeated.entry, ram.entry | ACCESSED_DIRTY);
        assert!(!repeated.newly_mapped);
        assert_eq!(pool.map(firmware.entry, RAM), Err(MapError::Invalid));
        assert_eq!(pool.resident(), 2);
    }

    #[test]
    fn retirement_accounts_once_and_prevents_new_or_repeated_mappings() {
        let mut pool = Pool::new();
        let firmware = pool.map(0, FIRMWARE).unwrap();
        let ram = pool.map(0, RAM).unwrap();
        assert_eq!(pool.retire(), Some(2));
        assert_eq!(pool.resident(), 0);
        assert_eq!(pool.retire(), None);
        assert_eq!(pool.map(firmware.entry, FIRMWARE), Err(MapError::Invalid));
        assert_eq!(pool.map(ram.entry, RAM), Err(MapError::Invalid));
        assert_eq!(pool.map(0, RAM), Err(MapError::Invalid));
        assert_eq!(pool.used, 2);
    }

    #[test]
    fn scrubs_the_retired_prefix_after_confirmation_in_bounded_steps() {
        let pages = 2 * SCRUB_BATCH + 1;
        let mut bytes = vec![0xa5; (pages + 1) * PAGE_SIZE];
        let mut pool = Pool::new();
        for _ in 0..pages {
            pool.map(0, RAM).unwrap();
        }
        assert_eq!(pool.scrub(true, |_| panic!("live frame scrub")), None);
        assert_eq!(pool.retire(), Some(pages));
        assert_eq!(pool.scrub(false, |_| panic!("unconfirmed scrub")), None);

        let mut scrub = |pool: &mut Pool| {
            pool.scrub(true, |frame| {
                let start = frame - APP_BASE;
                bytes[start..start + PAGE_SIZE].fill(0);
            })
        };
        assert_eq!(scrub(&mut pool), None);
        assert_eq!(pool.scrubbed, SCRUB_BATCH);
        assert_eq!(scrub(&mut pool), None);
        assert_eq!(pool.scrubbed, 2 * SCRUB_BATCH);
        assert_eq!(scrub(&mut pool), Some(pages));
        assert_eq!(pool.scrub(true, |_| panic!("duplicate scrub")), None);
        assert_eq!(pool.map(0, RAM), Err(MapError::Invalid));
        assert!(bytes[..pages * PAGE_SIZE].iter().all(|&byte| byte == 0));
        assert!(bytes[pages * PAGE_SIZE..].iter().all(|&byte| byte == 0xa5));
    }
}
