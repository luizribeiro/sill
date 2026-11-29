use super::{Aperture, Capability, Observation};
use crate::amdvi_pci::Function;

#[kani::proof]
#[kani::unwind(6)]
fn approved_reads_remain_within_one_exact_emulated_page() {
    let capability = Capability {
        function: Function {
            segment: kani::any(),
            requester: kani::any(),
        },
        offset: kani::any(),
        mmio_base: kani::any(),
        aperture_enabled: kani::any(),
    };
    let tcg: bool = kani::any();
    let result = Aperture::admit(tcg, &capability);
    assert_eq!(
        result.is_ok(),
        tcg && capability.function.segment == 0
            && capability.mmio_base == 0xfed8_0000
            && capability.aperture_enabled
    );

    let Ok(aperture) = result else {
        return;
    };
    let want = [
        0xfed8_0018,
        0xfed8_0000,
        0xfed8_0008,
        0xfed8_0010,
        0xfed8_0030,
    ];
    let features: u64 = kani::any();
    let page = aperture.page();
    assert_eq!(page, 0xfed8_0000..0xfed8_1000);
    let mut calls = 0;
    let result = aperture.observe(|address| {
        assert_eq!(address, want[calls]);
        assert!(address % 8 == 0 && address >= page.start && address + 8 <= page.end);
        calls += 1;
        Some(if calls == 5 { features } else { 0 })
    });
    assert_eq!(calls, want.len());
    assert_eq!(
        result,
        Ok(Observation {
            extended_features: features
        })
    );
}

#[kani::proof]
fn approved_leaf_and_read_offsets_enforce_scope() {
    let capability = Capability {
        function: Function {
            segment: 0,
            requester: 0x10,
        },
        offset: 0x40,
        mmio_base: 0xfed8_0000,
        aperture_enabled: true,
    };
    let aperture = Aperture::admit(true, &capability).unwrap();
    assert_eq!(aperture.read_only_uc_leaf(), 0x8000_0000_fed8_0019);
    let address: u64 = kani::any();
    let result = aperture.read_offset(address);
    assert_eq!(
        result.is_some(),
        (0xfed8_0000..=0xfed8_0ff8).contains(&address) && address & 7 == 0
    );
    if let Some(offset) = result {
        assert_eq!(0xfed8_0000 + offset, address);
    }
}
