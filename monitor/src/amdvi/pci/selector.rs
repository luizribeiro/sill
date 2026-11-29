use super::Function;

pub(crate) fn selector(function: Function, offset: u8) -> Option<u32> {
    if function.segment != 0 || !offset.is_multiple_of(4) {
        return None;
    }
    Some(1 << 31 | (u32::from(function.requester) << 8) | u32::from(offset))
}

#[cfg(kani)]
#[kani::proof]
fn mechanism_one_encodes_only_segment_zero_aligned_config_words() {
    let function = Function {
        segment: kani::any(),
        requester: kani::any(),
    };
    let offset: u8 = kani::any();
    let result = super::selector(function, offset);
    assert_eq!(result.is_some(), function.segment == 0 && offset & 3 == 0);
    if let Some(address) = result {
        let [low, high] = function.requester.to_le_bytes();
        assert_eq!(address.to_le_bytes(), [offset, low, high, 0x80]);
    }
}
