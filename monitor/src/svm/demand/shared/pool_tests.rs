use super::{AllocationError, Owner, Pool};

#[test]
fn owners_receive_distinct_frames_under_separate_limits() {
    let mut pool = Pool::<5>::new();
    pool.set_limit(2);
    assert_eq!(pool.allocate(Owner::Application), Ok(0));
    assert_eq!(pool.allocate(Owner::Peer), Ok(1));
    assert_eq!(pool.allocate(Owner::Application), Ok(2));
    assert_eq!(
        pool.allocate(Owner::Application),
        Err(AllocationError::Limit)
    );
    assert_eq!(pool.allocate(Owner::Peer), Ok(3));
    assert!(pool.owns_live(Owner::Application, 2));
    assert!(!pool.owns_live(Owner::Peer, 2));
    assert!(!pool.owns_live(Owner::Peer, 4));
}
