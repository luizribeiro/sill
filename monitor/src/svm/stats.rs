use core::{arch::asm, fmt};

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

impl fmt::Display for Report {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [driver, app, peer] = self.window.guests;
        write!(
            out,
            "SILL_SCHED_STATS tsc_khz={} window_ticks={} max_driver_gap_ticks={} driver_entries={} driver_entry_ticks={} app_entries={} app_entry_ticks={} peer_entries={} peer_entry_ticks={}",
            self.tsc_khz,
            self.ticks,
            self.window.max_gap,
            driver.entries,
            driver.ticks,
            app.entries,
            app.ticks,
            peer.entries,
            peer.ticks,
        )
    }
}

/// Ordered host TSC read for the already admitted one-CPU QEMU preemptive scheduler.
pub(super) fn timestamp() -> u64 {
    let lo: u32;
    let hi: u32;
    // SAFETY: Timestamp reads and fences are available on the admitted QEMU SVM CPU.
    unsafe { asm!("lfence", "rdtsc", "lfence", out("eax") lo, out("edx") hi, options(nostack)) };
    u64::from(lo) | (u64::from(hi) << 32)
}

#[cfg(test)]
#[path = "stats/tests.rs"]
mod tests;

#[cfg(kani)]
#[path = "stats/proof.rs"]
mod proof;
