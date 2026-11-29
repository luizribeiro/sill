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

#[test]
fn detachment_and_a_confirmed_flush_precede_cross_owner_reuse() {
    let mut pool = Pool::<3>::new();
    pool.set_limit(2);
    assert_eq!(pool.allocate(Owner::Application), Ok(0));
    assert_eq!(pool.allocate(Owner::Application), Ok(1));
    assert_eq!(pool.allocate(Owner::Peer), Ok(2));
    let mut bytes = [0xaa, 0xbb, 0xcc];

    assert_eq!(pool.retire(Owner::Application), Some(2));
    assert_eq!(pool.retire(Owner::Application), None);
    assert_eq!(pool.resident(Owner::Application), 0);
    assert_eq!(
        pool.allocate(Owner::Application),
        Err(AllocationError::Retired)
    );
    assert_eq!(pool.allocate(Owner::Peer), Err(AllocationError::Limit));
    assert_eq!(
        pool.reclaim(Owner::Application, false, |_| panic!("unconfirmed flush")),
        (0, 2)
    );
    assert_eq!(
        pool.reclaim(Owner::Peer, true, |_| panic!("live owner")),
        (0, 1)
    );
    assert_eq!(bytes, [0xaa, 0xbb, 0xcc]);

    assert_eq!(
        pool.reclaim(Owner::Application, true, |index| bytes[index] = 0),
        (2, 0)
    );
    assert_eq!(pool.allocate(Owner::Peer), Ok(0));
    assert_eq!(bytes, [0, 0, 0xcc]);
    assert!(!pool.owns_live(Owner::Application, 0));
    assert!(pool.owns_live(Owner::Peer, 0));
    assert_eq!(pool.resident(Owner::Peer), 2);
}

#[test]
fn each_turn_releases_only_a_bounded_prefix_of_the_retired_list() {
    use crate::memory::FRAME_SCRUB_BATCH;

    const PAGES: usize = FRAME_SCRUB_BATCH + 2;
    let mut pool = Pool::<PAGES>::new();
    pool.set_limit(PAGES);
    for index in 0..PAGES {
        assert_eq!(pool.allocate(Owner::Application), Ok(index));
    }
    assert_eq!(pool.retire(Owner::Application), Some(PAGES));
    let mut bytes = [7; PAGES];
    assert_eq!(
        pool.reclaim(Owner::Application, true, |index| bytes[index] = 0),
        (FRAME_SCRUB_BATCH, 2)
    );
    assert_eq!(bytes[..2], [7, 7]);
    assert!(bytes[2..].iter().all(|byte| *byte == 0));
    assert_eq!(pool.allocate(Owner::Peer), Ok(2));
    assert_eq!(
        pool.reclaim(Owner::Application, true, |index| bytes[index] = 0),
        (2, 0)
    );
    assert_eq!(bytes, [0; PAGES]);
    assert_eq!(pool.allocate(Owner::Peer), Ok(0));
    assert_eq!(
        pool.reclaim(Owner::Application, true, |_| panic!("empty")),
        (0, 0)
    );
}
