mod feed;

use core::{arch::asm, num::NonZeroU64};

use super::{clock, platform};
use feed::FeedSchedule;

const RELOAD_PORT: u16 = 0x443;
const TIMEOUT_TWO_SECONDS: u8 = 0x0e;
const FEED_INTERVAL_MS: u64 = 250;

pub(super) struct Ib700(FeedSchedule);

impl Ib700 {
    pub(super) fn arm(tsc_khz: u64) -> Self {
        assert!(
            platform::is_qemu_tcg(),
            "sill.watchdog=ib700 requires QEMU TCG"
        );
        let interval = tsc_khz
            .checked_mul(FEED_INTERVAL_MS)
            .and_then(NonZeroU64::new)
            .expect("invalid IB700 feed interval");
        Self::reload();
        Self(FeedSchedule::new(clock::timestamp(), interval))
    }

    pub(super) fn progress(&mut self) {
        if self.0.record_progress(clock::timestamp()) {
            Self::reload();
        }
    }

    fn reload() {
        // SAFETY: The operator supplies the IB700 on QEMU, and Sill intercepts this port for all guests.
        unsafe {
            asm!("out dx, al", in("dx") RELOAD_PORT, in("al") TIMEOUT_TWO_SECONDS, options(nomem, nostack))
        };
    }
}
