#[derive(Debug, Eq, PartialEq)]
pub(crate) enum State {
    Waiting,
    Ready,
    Expired,
}

pub(super) const EPOCH: u64 = 1;

pub(super) fn state(start: u64, now: u64, limit: u64, acknowledged: u64) -> State {
    if now.wrapping_sub(start) >= limit {
        State::Expired
    } else if acknowledged == EPOCH {
        State::Ready
    } else {
        State::Waiting
    }
}

#[cfg(test)]
#[test]
fn accepts_only_the_current_epoch_before_the_deadline() {
    assert_eq!(state(0, 9, 10, 0), State::Waiting);
    assert_eq!(state(0, 9, 10, EPOCH + 1), State::Waiting);
    assert_eq!(state(0, 9, 10, EPOCH), State::Ready);
    assert_eq!(state(0, 10, 10, EPOCH), State::Expired);
    assert_eq!(state(u64::MAX - 3, 6, 10, 0), State::Expired);
}
