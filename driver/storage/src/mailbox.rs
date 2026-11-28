mod operation;

use std::{
    ptr::{NonNull, read_volatile, write_volatile},
    sync::atomic::{AtomicU32, Ordering},
};

use crate::Volume;
use operation::{MAX_PAYLOAD, execute};

const HEADER: usize = 4;
const STATUS: usize = 28;
const DATA: usize = 0x1000;
pub const MAILBOX_SIZE: usize = DATA + MAX_PAYLOAD;
const REQUEST: u32 = 1;
const RESPONSE: u32 = 2;

pub struct Mailbox {
    base: NonNull<u8>,
    bounce: Box<[u8]>,
}

impl Mailbox {
    /// # Safety
    ///
    /// `base` must point to `len` initialized, writable bytes of coherent RAM
    /// for the lifetime of this endpoint. Both peers must use atomic 32-bit
    /// accesses for state. Only the Linux endpoint may access the rest of the
    /// mailbox while state is REQUEST. The peer must drain RESPONSE before
    /// reusing the mailbox, even if it cancels a request.
    pub unsafe fn from_mapping(base: NonNull<u8>, len: usize) -> Option<Self> {
        if len < DATA || !base.cast::<AtomicU32>().is_aligned() {
            return None;
        }
        Some(Self {
            base,
            bounce: vec![0; (len - DATA).min(MAX_PAYLOAD)].into_boxed_slice(),
        })
    }

    pub fn poll(&mut self, volume: &mut Volume) -> bool {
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
