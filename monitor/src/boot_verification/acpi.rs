use core::{fmt::Write, ops::Range, slice};

use crate::{
    acpi::{FirmwareMemory, Region, find_ivrs},
    ivrs::{Descriptor, IvhdFeatures},
    serial::Serial,
};

#[path = "amdvi_pci.rs"]
mod pci;
#[path = "acpi_reclaim.rs"]
mod reclaim;

use reclaim::MAX_RANGES;

/// Only initialized, trusted firmware-backed ACPI reclaim memory can be read.
pub(super) unsafe fn report(rsdp: &[u8], map: &[u8], corroborate_pci: bool) {
    let mut ranges: [Range<u64>; MAX_RANGES] = core::array::from_fn(|_| 0..0);
    let ranges = reclaim::admitted(map, &mut ranges).expect("invalid ACPI reclaim ranges");
    let count = ranges.len();
    let memory: [Region<'_>; MAX_RANGES] = core::array::from_fn(|index| {
        if let Some(span) = ranges.get(index) {
            // SAFETY: These exact disjoint map-approved ACPI spans are identity-mapped
            // initialized firmware memory, and no allocator or vCPU has started.
            let bytes = unsafe {
                slice::from_raw_parts(span.start as *const u8, (span.end - span.start) as usize)
            };
            Region {
                address: span.start,
                bytes,
            }
        } else {
            Region {
                address: 0,
                bytes: &[],
            }
        }
    });
    let memory = FirmwareMemory::new(&memory[..count]).expect("invalid admitted ACPI ranges");
    let ivrs = find_ivrs(rsdp, &memory).expect("ACPI root or IVRS discovery failed");
    let Some(ivrs) = ivrs else {
        let _ = writeln!(Serial, "SILL_HOST_IVRS_ABSENT");
        return;
    };
    let _ = writeln!(Serial, "SILL_HOST_IVRS_PRESENT");
    for descriptor in ivrs.descriptors() {
        if let Descriptor::Hardware(unit) = descriptor {
            let kind = match unit.features {
                IvhdFeatures::Type10 { .. } => 0x10,
                IvhdFeatures::Type11 { .. } => 0x11,
            };
            let _ = writeln!(
                Serial,
                "SILL_HOST_IVHD kind={kind:02x} segment={:04x} requester={:04x} cap={:02x} mmio={:x}",
                unit.segment, unit.requester, unit.capability_offset, unit.mmio_base,
            );
            if corroborate_pci {
                // SAFETY: Discovery runs before guest ownership on the QEMU TCG boot CPU.
                let pci =
                    unsafe { pci::corroborate(&unit) }.expect("AMD-Vi PCI corroboration failed");
                let _ = writeln!(
                    Serial,
                    "SILL_HOST_AMDVI_PCI_CORROBORATED kind={kind:02x} segment={:04x} requester={:04x} cap={:02x} mmio={:x} aperture-enabled={}",
                    pci.function.segment,
                    pci.function.requester,
                    pci.offset,
                    pci.mmio_base,
                    pci.aperture_enabled,
                );
            }
        }
    }
}
