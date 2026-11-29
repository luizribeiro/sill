#[derive(Clone, Copy)]
pub(super) struct Interrupts {
    pending: [u32; 8],
    in_service: [u32; 8],
}

impl Interrupts {
    pub(super) const fn new() -> Self {
        Self {
            pending: [0; 8],
            in_service: [0; 8],
        }
    }

    pub(super) fn read(&self, offset: u64) -> Option<u32> {
        if !offset.is_multiple_of(0x10) {
            return None;
        }
        let index = (offset as usize & 0x7f) / 0x10;
        Some(match offset {
            0x100..=0x170 => self.in_service[index],
            0x180..=0x1f0 => 0,
            0x200..=0x270 => self.pending[index],
            _ => return None,
        })
    }

    pub(super) fn raise(&mut self, vector: u8) {
        if vector >= 16 {
            let (index, bit) = bit(vector);
            self.pending[index] |= bit;
        }
    }

    pub(super) fn priority(&self, task: u32) -> u32 {
        let active = u32::from(highest(&self.in_service).unwrap_or(0)) & 0xf0;
        if task & 0xf0 >= active { task } else { active }
    }

    pub(super) fn accept(&mut self, task: u32) -> Option<u8> {
        let irq = highest(&self.pending)?;
        if u32::from(irq) & 0xf0 <= self.priority(task) & 0xf0 {
            return None;
        }
        let (index, bit) = bit(irq);
        self.pending[index] &= !bit;
        self.in_service[index] |= bit;
        Some(irq)
    }

    pub(super) fn eoi(&mut self) {
        if let Some(irq) = highest(&self.in_service) {
            let (index, bit) = bit(irq);
            self.in_service[index] &= !bit;
        }
    }
}

fn bit(irq: u8) -> (usize, u32) {
    (usize::from(irq / 32), 1 << (irq % 32))
}

fn highest(bank: &[u32; 8]) -> Option<u8> {
    let index = bank.iter().rposition(|group| *group != 0)?;
    Some((index * 32 + 31 - bank[index].leading_zeros() as usize) as u8)
}

#[cfg(test)]
#[test]
fn preserves_priority_until_eoi() {
    let mut irq = Interrupts::new();
    irq.raise(0xff);
    irq.raise(0x10);
    irq.raise(0xf1);
    irq.raise(0x0f);
    assert_eq!(irq.accept(0xf0), None);
    assert_eq!(irq.accept(0), Some(0xff));
    assert_eq!(irq.priority(0xa), 0xf0);
    assert_eq!(irq.read(0x170), Some(1 << 31));
    assert_eq!(irq.accept(0), None);
    irq.eoi();
    assert_eq!(irq.accept(0), Some(0xf1));
    irq.eoi();
    assert_eq!(irq.accept(0), Some(0x10));
    irq.eoi();
    assert_eq!(irq.accept(0), None);
}
