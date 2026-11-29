use super::Queue;

#[kani::proof]
fn ring_metadata_is_aligned_disjoint_and_within_guest_ram() {
    let queue = Queue {
        size: kani::any(),
        descriptor: kani::any(),
        available: kani::any(),
        used: kani::any(),
        ..Queue::default()
    };
    let ram_size: usize = kani::any();

    let size = u128::from(queue.size);
    let descriptor = u128::from(queue.descriptor);
    let available = u128::from(queue.available);
    let used = u128::from(queue.used);
    let descriptor_end = descriptor + 16 * size;
    let available_end = available + 4 + 2 * size;
    let used_end = used + 4 + 8 * size;
    let supported = matches!(queue.size, 1 | 2 | 4 | 8 | 16 | 32 | 64)
        && descriptor % 16 == 0
        && available % 2 == 0
        && used % 4 == 0
        && descriptor_end.max(available_end).max(used_end) <= ram_size as u128
        && (descriptor_end <= available || available_end <= descriptor)
        && (descriptor_end <= used || used_end <= descriptor)
        && (available_end <= used || used_end <= available);

    let result = queue.ring(ram_size);
    assert_eq!(result.is_ok(), supported);
    if let Ok(ring) = result {
        assert_eq!(ring.descriptor.start as u128, descriptor);
        assert_eq!(ring.descriptor.end as u128, descriptor_end);
        assert_eq!(ring.available.start as u128, available);
        assert_eq!(ring.available.end as u128, available_end);
        assert_eq!(ring.used.start as u128, used);
        assert_eq!(ring.used.end as u128, used_end);
    }
}
