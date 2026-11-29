use crate::memory::GuestRole::{self, Application, ApplicationPeer, Driver};

pub(super) fn schedule(roles: &[GuestRole], reserve_driver: bool) -> &[GuestRole] {
    match roles {
        [Driver, Application, ApplicationPeer] if reserve_driver => {
            &[Driver, Application, Driver, ApplicationPeer]
        }
        _ => roles,
    }
}

#[cfg(test)]
#[test]
fn reserves_an_additional_driver_turn_only_with_two_applications() {
    let dual = [Driver, Application];
    let concurrent = [Driver, Application, ApplicationPeer];
    assert_eq!(schedule(&dual, true), dual);
    assert_eq!(schedule(&concurrent, false), concurrent);
    assert_eq!(
        schedule(&concurrent, true),
        [Driver, Application, Driver, ApplicationPeer]
    );
}

#[cfg(kani)]
#[path = "turns/proof.rs"]
mod proof;
