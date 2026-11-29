use crate::memory::{GuestRole, MAX_GUESTS};

#[derive(Clone, Copy, Default)]
struct Totals {
    entries: u64,
    ticks: u64,
}

struct Window {
    start: u64,
    driver: u64,
    max_gap: u64,
    guests: [Totals; MAX_GUESTS],
}

pub(super) struct Stats {
    period: u64,
    window: Option<Window>,
}

impl Stats {
    pub(super) fn new(tsc_khz: u64) -> Self {
        let period = tsc_khz.checked_mul(1000).expect("scheduler TSC rate");
        assert!(period > 0);
        Self {
            period,
            window: None,
        }
    }

    pub(super) fn start(&mut self, now: u64) {
        self.window = Some(Window {
            start: now,
            driver: now,
            max_gap: 0,
            guests: [Totals::default(); MAX_GUESTS],
        });
    }

    /// Called at the same scheduler point immediately before each Driver entry.
    pub(super) fn driver_boundary(&mut self, now: u64) -> Option<Report> {
        let Some(window) = &mut self.window else {
            self.start(now);
            return None;
        };
        window.max_gap = window.max_gap.max(now.wrapping_sub(window.driver));
        window.driver = now;
        let ticks = now.wrapping_sub(window.start);
        (ticks >= self.period).then(|| {
            let window = self.window.take().expect("active scheduling sample");
            Report {
                ticks,
                window,
                tsc_khz: self.period / 1000,
            }
        })
    }

    pub(super) fn entered(&mut self, role: GuestRole, start: u64, end: u64) {
        if let Some(window) = &mut self.window {
            let totals = &mut window.guests[role.slot()];
            totals.entries = totals.entries.saturating_add(1);
            totals.ticks = totals.ticks.saturating_add(end.wrapping_sub(start));
        }
    }
}

pub(super) struct Report {
    ticks: u64,
    tsc_khz: u64,
    window: Window,
}

#[cfg(test)]
#[path = "stats/tests.rs"]
mod tests;
