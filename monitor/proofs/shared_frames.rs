#![allow(dead_code)]

#[path = "../src/memory.rs"]
mod memory;
#[path = "../src/svm/demand/shared/pool.rs"]
mod pool;

use pool::{AllocationError, Owner, Pool};

#[kani::proof]
#[kani::unwind(7)]
fn bounded_handoffs_preserve_exclusive_clean_ownership() {
    const N: usize = 3;
    let limit = kani::any::<usize>();
    kani::assume((1..=N).contains(&limit));
    let mut pool = Pool::<N>::new();
    pool.set_limit(limit);
    let mut owned = [None; N];
    let mut dirty = [false; N];
    let mut retired = [false; 2];

    for _ in 0..6 {
        let slot = usize::from(kani::any::<bool>());
        let owner = Owner::ALL[slot];
        let pages = owned.iter().filter(|entry| **entry == Some(owner)).count();
        match kani::any::<u8>() {
            0 => match pool.allocate(owner) {
                Ok(frame) => {
                    assert!(frame < N && !retired[slot] && pages < limit);
                    assert_eq!(owned[frame], None);
                    assert!(!dirty[frame]);
                    owned[frame] = Some(owner);
                    dirty[frame] = true;
                }
                Err(AllocationError::Retired) => {
                    assert!(retired[slot]);
                }
                Err(AllocationError::Limit) => {
                    assert!(!retired[slot]);
                    assert!(pages == limit || owned.iter().all(Option::is_some));
                }
            },
            1 => {
                assert_eq!(pool.retire(owner), (!retired[slot]).then_some(pages));
                retired[slot] = true;
            }
            _ => {
                let confirmed = kani::any::<bool>();
                let mut callbacks = 0;
                let (released, remaining) = pool.reclaim(owner, confirmed, |frame| {
                    assert!(frame < N && retired[slot] && confirmed);
                    assert_eq!(owned[frame], Some(owner));
                    assert!(dirty[frame]);
                    dirty[frame] = false;
                    owned[frame] = None;
                    callbacks += 1;
                });
                assert_eq!(released, callbacks);
                assert_eq!(remaining, pages - released);
                assert_eq!(
                    remaining,
                    if retired[slot] && confirmed { 0 } else { pages }
                );
            }
        }

        for (guest_slot, owner) in Owner::ALL.into_iter().enumerate() {
            let mut expected = 0;
            for (index, entry) in owned.iter().enumerate() {
                let live = *entry == Some(owner) && !retired[guest_slot];
                assert_eq!(pool.owns_live(owner, index), live);
                expected += usize::from(live);
            }
            assert_eq!(pool.resident(owner), expected);
        }
    }
}
