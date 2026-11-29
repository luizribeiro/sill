use crate::memory::GuestRole;

use super::ranges::{PAGE_SIZE, contains};

pub const NESTED_PAGE_FAULT: u64 = 0x400;

const WRITE: u64 = 1 << 1;
const USER: u64 = 1 << 2;
const FETCH: u64 = 1 << 4;
const FINAL_ADDRESS: u64 = 1 << 32;
const GUEST_PAGE_TABLE: u64 = 1 << 33;
const ACCESS_FLAGS: u64 = WRITE | USER | FETCH;
const STAGE_FLAGS: u64 = FINAL_ADDRESS | GUEST_PAGE_TABLE;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    FinalAddress,
    GuestPageTable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FaultPage {
    pub page_index: usize,
    pub stage: Stage,
}

/// Filters a fault in the QEMU TCG CPU-only application profile. The caller must
/// independently check that the nested leaf is empty before installing a frame.
pub fn classify(role: GuestRole, exit: u64, info: u64, gpa: u64) -> Option<FaultPage> {
    if role != GuestRole::Application {
        return None;
    }
    classify_application(exit, info, gpa)
}

pub(super) fn classify_application(exit: u64, info: u64, gpa: u64) -> Option<FaultPage> {
    if exit != NESTED_PAGE_FAULT || info & !(ACCESS_FLAGS | STAGE_FLAGS) != 0 {
        return None;
    }
    let access = info & (WRITE | FETCH);
    let stage = match info & STAGE_FLAGS {
        FINAL_ADDRESS if access != (WRITE | FETCH) => Stage::FinalAddress,
        GUEST_PAGE_TABLE if access == WRITE => Stage::GuestPageTable,
        _ => return None,
    };
    let page_base = gpa & !(PAGE_SIZE - 1);
    let page_end = page_base.checked_add(PAGE_SIZE)?;
    if !contains(
        &GuestRole::Application.boot_ram_layout(false),
        page_base,
        page_end,
    ) {
        return None;
    }
    Some(FaultPage {
        page_index: (page_base / PAGE_SIZE) as usize,
        stage,
    })
}
