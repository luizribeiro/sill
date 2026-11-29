const PRESENT: u64 = 1;
const HUGE: u64 = 1 << 7;
const ADDRESS: u64 = 0x000f_ffff_ffff_f000;

pub fn translate(ram: &[u8], cr3: u64, five_levels: bool, address: u64) -> Option<usize> {
    let physical = translate_physical(cr3, five_levels, address, |offset| {
        Some(u64::from_le_bytes(
            ram.get(offset..offset + 8)?.try_into().ok()?,
        ))
    })?;
    (physical < ram.len()).then_some(physical)
}

pub(super) fn translate_physical(
    cr3: u64,
    five_levels: bool,
    address: u64,
    read_entry: impl Fn(usize) -> Option<u64>,
) -> Option<usize> {
    let top = if five_levels { 48 } else { 39 };
    let sign = address >> (top + 8);
    if sign != 0 && sign != u64::MAX >> (top + 8) {
        return None;
    }

    let mut table = cr3 & ADDRESS;
    for shift in (12..=top).rev().step_by(9) {
        let index = (address >> shift) & 0x1ff;
        let offset = (table + index * 8) as usize;
        let entry = read_entry(offset)?;
        if entry & PRESENT == 0 {
            return None;
        }
        table = entry & ADDRESS;
        if shift == 12 || ((shift == 21 || shift == 30) && entry & HUGE != 0) {
            let page_mask = (1 << shift) - 1;
            return Some(((table & !page_mask) | (address & page_mask)) as usize);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_entry(ram: &mut [u8], table: usize, index: usize, entry: u64) {
        let address = table + index * 8;
        ram[address..address + 8].copy_from_slice(&entry.to_le_bytes());
    }

    #[test]
    fn walks_kernel_address_with_pcid_and_four_kilobyte_page() {
        let mut ram = [0; 0x6000];
        write_entry(&mut ram, 0x1000, 511, 0x2001);
        write_entry(&mut ram, 0x2000, 510, 0x3001);
        write_entry(&mut ram, 0x3000, 0, 0x4001);
        write_entry(&mut ram, 0x4000, 1, 0x5001);
        assert_eq!(
            translate(&ram, 0x1042, false, 0xffff_ffff_8000_1030),
            Some(0x5030)
        );
        assert_eq!(translate(&ram, 0x1042, false, 0xffff_ffff_8000_2030), None);
    }

    #[test]
    fn walks_five_level_address_with_huge_page() {
        let mut ram = [0; 0x6000];
        write_entry(&mut ram, 0x1000, 1, 0x2001);
        write_entry(&mut ram, 0x2000, 0, 0x3001);
        write_entry(&mut ram, 0x3000, 0, 0x4001);
        write_entry(&mut ram, 0x4000, 1, HUGE | PRESENT);
        assert_eq!(
            translate(&ram, 0x1000, true, 0x0001_0000_0020_1234),
            Some(0x1234)
        );
        assert_eq!(translate(&ram, 0x1000, false, 0x0001_0000_0020_1234), None);
    }

    #[test]
    fn rejects_page_tables_and_physical_results_outside_guest_ram() {
        let mut ram = [0; 0x5000];
        write_entry(&mut ram, 0x1000, 0, 0x2001);
        write_entry(&mut ram, 0x2000, 0, 0x3001);
        write_entry(&mut ram, 0x3000, 0, 0x4001);
        write_entry(&mut ram, 0x4000, 0, 0x5001);
        assert_eq!(translate(&ram, 0x1000, false, 0x20), None);
        assert_eq!(translate(&ram, 0x6000, false, 0x20), None);
    }

    #[test]
    fn accepts_a_rom_leaf_gpa_only_when_a_caller_can_resolve_it() {
        let mut ram = [0; 0x5000];
        write_entry(&mut ram, 0x1000, 0, 0x2001);
        write_entry(&mut ram, 0x2000, 0, 0x3001);
        write_entry(&mut ram, 0x3000, 0, 0x4001);
        write_entry(&mut ram, 0x4000, 0, 0xffc0_0001);
        assert_eq!(translate(&ram, 0x1000, false, 0x20), None);
        let physical = translate_physical(0x1000, false, 0x20, |offset| {
            Some(u64::from_le_bytes(
                ram.get(offset..offset + 8)?.try_into().ok()?,
            ))
        });
        assert_eq!(physical, Some(0xffc0_0020));
    }
}
