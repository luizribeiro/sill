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
}
