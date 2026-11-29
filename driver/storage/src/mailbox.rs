mod operation;
mod readiness;

use std::{
    ptr::{NonNull, read_volatile, write_volatile},
    sync::atomic::{AtomicU32, Ordering},
};

use crate::Volume;
use operation::{MAX_PAYLOAD, execute};
use readiness::Readiness;

const HEADER: usize = 4;
const STATUS: usize = 28;
const DATA: usize = 0x1000;
pub const MAILBOX_SIZE: usize = DATA + MAX_PAYLOAD;
const REQUEST: u32 = 1;
const RESPONSE: u32 = 2;

pub struct Mailbox {
    base: NonNull<u8>,
    bounce: Box<[u8]>,
    can_poll: bool,
}

/// A service session holding the exact volume accepted by the mailbox claim.
///
/// ```compile_fail,E0061
/// use sill_storage::{MailboxSession, Volume};
/// fn substitute(mut session: MailboxSession, mut other: Volume) {
///     session.poll(&mut other);
/// }
/// ```
pub struct MailboxSession {
    mailbox: Mailbox,
    volume: Volume,
}

impl Mailbox {
    /// # Safety
    ///
    /// `base` must point to `len` initialized, writable bytes of coherent RAM
    /// for the lifetime of this endpoint. Both peers must use atomic accesses
    /// for state and readiness. The peer must publish any offer before this
    /// call and keep it fixed. A REQUEST transfers use of the request header
    /// and payload to Linux until it publishes a RESPONSE. The peer must drain
    /// that response before reusing the mailbox, even if it cancels a request.
    pub unsafe fn from_mapping(base: NonNull<u8>, len: usize) -> Option<Self> {
        if len < DATA || !base.cast::<Readiness>().is_aligned() {
            return None;
        }
        // SAFETY: The control bytes include the aligned readiness record.
        let readiness = unsafe { base.add(readiness::OFFSET).cast::<Readiness>().as_ref() };
        Some(Self {
            base,
            bounce: vec![0; (len - DATA).min(MAX_PAYLOAD)].into_boxed_slice(),
            can_poll: readiness.epoch.load(Ordering::Acquire) == 0,
        })
    }

    /// Claims a fixed attachment after the caller acquires the service lock.
    /// Use this same volume for the life of the endpoint.
    pub fn claim_attachment(&mut self, image: Option<u64>, volume: &Volume) -> std::io::Result<()> {
        // SAFETY: The live mapping contains the aligned readiness record.
        let readiness = unsafe {
            self.base
                .add(readiness::OFFSET)
                .cast::<Readiness>()
                .as_ref()
        };
        readiness.claim(image, volume.capacity(), !volume.writable)?;
        self.can_poll = true;
        Ok(())
    }

    /// Claims and takes ownership of the exact volume used for all later requests.
    pub fn bind_attachment(
        mut self,
        image: Option<u64>,
        volume: Volume,
    ) -> std::io::Result<MailboxSession> {
        self.claim_attachment(image, &volume)?;
        Ok(MailboxSession {
            mailbox: self,
            volume,
        })
    }

    pub fn poll(&mut self, volume: &mut Volume) -> bool {
        if !self.can_poll {
            return false;
        }
        let base = self.base.as_ptr();
        // SAFETY: The mapping contract reserves an aligned atomic state word.
        let state = unsafe { AtomicU32::from_ptr(base.cast()) };
        if u32::from_le(state.load(Ordering::Acquire)) != REQUEST {
            return false;
        }

        // SAFETY: REQUEST grants this endpoint exclusive access past the state word.
        let header = unsafe { read_volatile(base.add(HEADER).cast::<[u8; STATUS - HEADER]>()) };
        let op = u32::from_le_bytes(header[0..4].try_into().unwrap());
        let offset = u64::from_le_bytes(header[12..20].try_into().unwrap());
        let len = u32::from_le_bytes(header[20..24].try_into().unwrap()) as usize;
        // SAFETY: REQUEST grants ownership and bounce fits within the payload.
        let payload = unsafe { base.add(DATA) };
        // SAFETY: The caller guarantees a live mapping and REQUEST grants exclusive access.
        let ok = unsafe { execute(volume, op, offset, len, payload, &mut self.bounce) };
        let status = u32::from(!ok).to_le();
        // SAFETY: STATUS is within the control page and aligned for u32.
        unsafe { write_volatile(base.add(STATUS).cast::<u32>(), status) };
        state.store(RESPONSE.to_le(), Ordering::Release);
        true
    }
}

impl MailboxSession {
    pub fn poll(&mut self) -> bool {
        self.mailbox.poll(&mut self.volume)
    }
}
