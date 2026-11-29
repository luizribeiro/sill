#[path = "../src/boot_options/block_geometry.rs"]
mod block_geometry;

use block_geometry::DiskGeometry;

#[kani::proof]
fn admitted_sizes_round_trip_between_driver_bytes_and_guest_sectors() {
    let bytes: u64 = kani::any();
    let accepted = DiskGeometry::from_bytes(bytes);
    assert_eq!(
        accepted.is_some(),
        bytes > 0 && bytes < 1u64 << 63 && bytes & 511 == 0
    );
    if let Some(geometry) = accepted {
        assert_eq!(geometry.bytes(), bytes);
        assert!(geometry.sectors() > 0);
        assert_eq!(geometry.sectors().checked_mul(512), Some(bytes));
    }
}
