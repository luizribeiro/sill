#[path = "../src/svm/firmware_apic/base.rs"]
mod base;

use base::ApicBase;

#[kani::proof]
fn arbitrary_apic_base_writes_keep_a_single_fixed_xapic_window() {
    let mut apic = ApicBase::reset();
    let start_enabled: bool = kani::any();
    if !start_enabled {
        assert!(apic.write(0xfee0_0100));
    }
    let previous = apic.read();
    let value = kani::any();
    let accepted = apic.write(value);
    assert_eq!(
        accepted,
        matches!(value, 0xfee0_0000 | 0xfee0_0100 | 0xfee0_0800 | 0xfee0_0900)
    );
    if accepted {
        assert_eq!(apic.enabled(), value & 0x800 != 0);
        assert_eq!(apic.read(), value | 0x100);
    } else {
        assert_eq!(apic.read(), previous);
    }
    assert_eq!(apic.read() & !0x800, 0xfee0_0100);
}
