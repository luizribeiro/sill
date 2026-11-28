#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum State {
    Empty,
    Starting,
    Running,
    Stopped(StopReason),
    Failed(Failure),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum StopReason {
    Operator,
    GuestShutdown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Failure {
    Prepare,
    Entry,
    GuestExit,
}

#[derive(Clone, Copy)]
pub(super) enum Event {
    Create,
    Entered,
    Stop,
    GuestShutdown,
    PrepareFailed,
    EntryFailed,
    GuestFailed,
}

impl State {
    pub(super) fn runnable(self) -> bool {
        matches!(self, Self::Starting | Self::Running)
    }

    pub(super) fn apply(&mut self, event: Event) -> bool {
        *self = match (*self, event) {
            (Self::Empty, Event::Create) => Self::Starting,
            (Self::Empty, Event::PrepareFailed) => Self::Failed(Failure::Prepare),
            (Self::Starting, Event::Entered) => Self::Running,
            (Self::Starting, Event::EntryFailed) => Self::Failed(Failure::Entry),
            (Self::Running, Event::GuestShutdown) => Self::Stopped(StopReason::GuestShutdown),
            (Self::Running, Event::GuestFailed) => Self::Failed(Failure::GuestExit),
            (Self::Starting | Self::Running, Event::Stop) => Self::Stopped(StopReason::Operator),
            _ => return false,
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_creation_admits_entry_and_terminals_absorb_all_events() {
        use Event::*;
        use State::*;
        let mut state = Empty;
        assert!(!state.runnable());
        assert!(!state.apply(Entered));
        assert!(state.apply(Create));
        assert!(state.runnable());
        assert!(!state.apply(Create));
        assert!(state.apply(Entered));
        assert!(state.runnable());

        for (mut state, event, terminal) in [
            (Empty, PrepareFailed, Failed(Failure::Prepare)),
            (Starting, EntryFailed, Failed(Failure::Entry)),
            (Starting, Stop, Stopped(StopReason::Operator)),
            (Running, Stop, Stopped(StopReason::Operator)),
            (Running, GuestShutdown, Stopped(StopReason::GuestShutdown)),
            (Running, GuestFailed, Failed(Failure::GuestExit)),
        ] {
            assert!(state.apply(event));
            assert_eq!(state, terminal);
            assert!(!state.runnable());
            for later in [
                Create,
                Entered,
                Stop,
                GuestShutdown,
                PrepareFailed,
                EntryFailed,
                GuestFailed,
            ] {
                assert!(!state.apply(later));
                assert_eq!(state, terminal);
            }
        }
    }
}
