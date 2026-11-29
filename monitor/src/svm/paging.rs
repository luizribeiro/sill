const PRESENT: u64 = 1;
const WRITABLE: u64 = 1 << 1;
const ACCESSED: u64 = 1 << 5;
const DIRTY: u64 = 1 << 6;
const HUGE: u64 = 1 << 7;
const ADDRESS: u64 = 0x000f_ffff_ffff_f000;
const NX: u64 = 1 << 63;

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
    walk(cr3, five_levels, address, |offset, _| read_entry(offset))
}

pub(super) fn translate_physical_write(
    cr3: u64,
    address: u64,
    nx_enabled: bool,
    read_entry: impl Fn(usize) -> Option<u64>,
) -> Option<WritableTranslation> {
    let mut updates = [None; 4];
    let mut needed = 0;
    let physical = walk(cr3, false, address, |offset, shift| {
        let entry = read_entry(offset)?;
        if entry & WRITABLE == 0 || (!nx_enabled && entry & NX != 0) {
            return None;
        }
        if entry & HUGE != 0 && shift > 12 {
            if shift > 30 {
                return None;
            }
            let reserved = ((1 << shift) - 1) & ADDRESS & !(1 << 12);
            if entry & reserved != 0 {
                return None;
            }
        }
        let leaf = shift == 12 || entry & HUGE != 0;
        let flags = ACCESSED | if leaf { DIRTY } else { 0 };
        if entry & flags != flags {
            *updates.get_mut(needed)? = Some((offset, flags));
            needed += 1;
        }
        Some(entry)
    })?;
    Some(WritableTranslation { physical, updates })
}

pub(super) struct WritableTranslation {
    physical: usize,
    updates: [Option<(usize, u64)>; 4],
}

impl WritableTranslation {
    pub(super) fn commit(self, ram: &mut [u8], read_only: impl Fn(usize) -> bool) -> Option<usize> {
        if self.physical >= ram.len() || read_only(self.physical) {
            return None;
        }
        for &(offset, _) in self.updates.iter().flatten() {
            let end = offset.checked_add(8)?;
            if end > ram.len() || read_only(offset) || read_only(end - 1) {
                return None;
            }
        }
        for (offset, flags) in self.updates.into_iter().flatten() {
            ram[offset] |= flags as u8;
        }
        Some(self.physical)
    }
}

fn walk(
    cr3: u64,
    five_levels: bool,
    address: u64,
    mut read_entry: impl FnMut(usize, u32) -> Option<u64>,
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
        let entry = read_entry(offset, shift)?;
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

    #[test]
    fn writable_walk_checks_every_level_and_large_page_encoding() {
        let mut ram = [0; 0x5000];
        let root = 0x1000;
        let walk = |ram: &[u8], nx_enabled| {
            translate_physical_write(root, 0x20, nx_enabled, |offset| {
                Some(u64::from_le_bytes(
                    ram.get(offset..offset + 8)?.try_into().ok()?,
                ))
            })
            .map(|result| result.physical)
        };
        write_entry(&mut ram, root as usize, 0, 0x2003);
        write_entry(&mut ram, 0x2000, 0, 0x3003);
        write_entry(&mut ram, 0x3000, 0, 0x4003);
        write_entry(&mut ram, 0x4000, 0, 0x2003);
        assert_eq!(walk(&ram, false), Some(0x2020));
        write_entry(&mut ram, 0x2000, 0, 0x3001);
        assert_eq!(walk(&ram, false), None);
        write_entry(&mut ram, 0x2000, 0, 0x3003);
        write_entry(&mut ram, 0x4000, 0, 0x2001);
        assert_eq!(walk(&ram, false), None);
        write_entry(&mut ram, 0x3000, 0, NX | HUGE | 0x201003);
        assert_eq!(walk(&ram, false), None);
        assert_eq!(walk(&ram, true), Some(0x200020));
        write_entry(&mut ram, 0x3000, 0, HUGE | 0x202003);
        assert_eq!(walk(&ram, true), None);
    }

    #[test]
    fn commits_accessed_and_dirty_bits_only_for_a_writable_destination() {
        let mut ram = [0; 0x6000];
        for (table, next) in [
            (0x1000, 0x2000),
            (0x2000, 0x3000),
            (0x3000, 0x4000),
            (0x4000, 0x5000),
        ] {
            write_entry(&mut ram, table, 0, next | 3);
        }
        let translate = |ram: &[u8]| {
            translate_physical_write(0x1000, 7, false, |offset| {
                Some(u64::from_le_bytes(
                    ram.get(offset..offset + 8)?.try_into().ok()?,
                ))
            })
            .unwrap()
        };
        let before = ram;
        for protected in [0x2000, 0x5007] {
            assert_eq!(
                translate(&ram).commit(&mut ram, |byte| byte == protected),
                None
            );
            assert_eq!(ram, before);
        }
        assert_eq!(translate(&ram).commit(&mut ram, |_| false), Some(0x5007));
        for table in [0x1000, 0x2000, 0x3000] {
            assert_eq!(ram[table], 3 | ACCESSED as u8);
        }
        assert_eq!(ram[0x4000], 3 | (ACCESSED | DIRTY) as u8);
        assert_eq!(ram[0x5007], 0);
    }
}
