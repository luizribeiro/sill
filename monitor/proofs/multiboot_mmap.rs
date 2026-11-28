#![allow(dead_code)]

mod multiboot_mmap {
    include!("../src/multiboot_mmap.rs");

    #[kani::proof]
    #[kani::unwind(33)]
    fn entry_decoding_and_bounds() {
        let mut bytes: [u8; 32] = kani::any();
        let input_len: usize = kani::any();
        let size: u32 = kani::any();
        let start: u64 = kani::any();
        let length: u64 = kani::any();
        let kind: u32 = kani::any();
        kani::assume(input_len <= bytes.len());

        bytes[..4].copy_from_slice(&size.to_le_bytes());
        bytes[4..12].copy_from_slice(&start.to_le_bytes());
        bytes[12..20].copy_from_slice(&length.to_le_bytes());
        bytes[20..24].copy_from_slice(&kind.to_le_bytes());
        let input = &bytes[..input_len];
        let total = u64::from(size) + 4;
        let end = u128::from(start) + u128::from(length);

        match parse_entry(input) {
            Err(MapError::TruncatedSize) => {
                assert!(input_len < 4);
            }
            Err(MapError::ShortEntry) => {
                assert!(input_len >= 4 && size < 20);
            }
            Err(MapError::TruncatedEntry) => {
                assert!(input_len >= 4 && size >= 20 && total > input_len as u64);
            }
            Err(MapError::ExtentOverflow) => {
                assert!(size >= 20 && total <= input_len as u64 && end > u128::from(u64::MAX));
            }
            Ok((region, rest)) => {
                assert!(size >= 20 && total <= input_len as u64);
                assert_eq!(region.start, start);
                assert_eq!(u128::from(region.end), end);
                assert_eq!(region.kind, kind);
                assert_eq!(rest, &input[total as usize..]);
            }
        }
    }
}
