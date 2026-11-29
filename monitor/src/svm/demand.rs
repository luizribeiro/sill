mod classifier;
pub(crate) mod eager_retirement;
mod frames;
mod ranges;
pub(super) mod revocation;
pub(crate) mod shared;

use core::{
    fmt::Write,
    ptr::copy_nonoverlapping,
    sync::atomic::{AtomicUsize, Ordering},
};

use crate::{
    memory::{GUEST_SIZE, GuestRole},
    serial::Serial,
};

use super::{PAGE_SIZE, Vmcb, exits::GuestExit};

const APP: GuestRole = GuestRole::Application;

static FAULTS: AtomicUsize = AtomicUsize::new(0);

/// # Safety
/// The admitted Application window and leaf tables must be exclusive to this
/// profile on the monitor's single CPU, with the vCPU stopped for every update.
pub(crate) unsafe fn prepare(limit: usize) {
    assert!(super::platform::is_qemu_tcg());
    frames::prepare(limit);
    let layout = APP.boot_ram_layout(false);
    // Linux reads the legacy firmware area even though E820 reserves it.
    for page in layout.low.end / PAGE_SIZE..layout.high.start / PAGE_SIZE {
        frames::map(page, frames::FIRMWARE)
            .expect("Application backing limit cannot hold firmware probe pages");
    }
}

pub(super) fn leaf_tables() -> usize {
    frames::leaf_tables()
}

pub(crate) fn write(gpa: usize, data: &[u8]) -> Result<(), &'static str> {
    let chunks = ranges::Chunks::new(&APP.boot_ram_layout(false), gpa as u64, data.len() as u64)
        .ok_or("Linux boot write outside sparse Application RAM")?;
    let mut data = data;
    for chunk in chunks {
        let (frame, _) =
            frames::map(chunk.page_index, frames::RAM).map_err(|error| match error {
                frames::MapError::Invalid => "invalid Application RAM leaf",
                frames::MapError::Limit => "Application backing limit cannot hold Linux boot data",
            })?;
        let (piece, rest) = data.split_at(chunk.len);
        // SAFETY: The admitted frame is uniquely owned and the chunk fits within its page.
        unsafe { copy_nonoverlapping(piece.as_ptr(), frame.add(chunk.page_offset), piece.len()) };
        data = rest;
    }
    Ok(())
}

pub(super) fn handle(role: GuestRole, vmcb: &Vmcb) -> Result<bool, GuestExit> {
    let Some(fault) =
        classifier::classify(role, vmcb.exit_code(), vmcb.exit_info1(), vmcb.exit_info2())
    else {
        return Ok(false);
    };
    match frames::map(fault.page_index, frames::RAM) {
        Ok((_, true)) => {}
        Err(frames::MapError::Limit) => return Err(GuestExit::BackingLimit),
        _ => return Ok(false),
    }
    let faults = FAULTS.fetch_add(1, Ordering::Relaxed) + 1;
    if faults <= 16 || faults.is_power_of_two() {
        report();
    }
    Ok(true)
}

pub(super) fn report() {
    let resident = frames::resident();
    let faults = FAULTS.load(Ordering::Relaxed);
    let _ = writeln!(
        Serial,
        "\nSILL_DEMAND_APPLICATION_PAGES resident={resident} faults={faults}"
    );
    let driver = GUEST_SIZE / PAGE_SIZE;
    let total = driver + resident;
    let _ = writeln!(
        Serial,
        "SILL_DEMAND_GUEST_BACKING driver={driver} application={resident} total={total}"
    );
}

pub(super) fn retire() {
    super::tables::detach_application();
    if let Some(pages) = frames::retire() {
        let _ = writeln!(Serial, "\nSILL_DEMAND_APPLICATION_RETIRED pages={pages}");
    }
}

pub(super) fn scrub(revocation: &revocation::Revocation) {
    if let Some(pages) = frames::scrub(revocation) {
        let _ = writeln!(Serial, "\nSILL_DEMAND_APPLICATION_SCRUBBED pages={pages}");
    }
}
