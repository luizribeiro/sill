use super::FwCfg;

const MAX_BYTES_PER_EXIT: u64 = 32;

pub(crate) struct RepInput {
    pub(crate) address: u64,
    pub(crate) remaining: u64,
}

impl RepInput {
    pub(crate) fn write_chunk(
        &mut self,
        device: &mut FwCfg,
        ram: &mut [u8],
        backwards: bool,
        mut destination: impl FnMut(&mut [u8], u64) -> Option<usize>,
    ) -> Option<bool> {
        let stride = if backwards { -1 } else { 1 };
        for _ in 0..self.remaining.min(MAX_BYTES_PER_EXIT) {
            let physical = destination(ram, self.address)?;
            let target = ram.get_mut(physical)?;
            *target = device.read_byte();
            self.address = self.address.wrapping_add_signed(stride);
            self.remaining -= 1;
        }
        Some(self.remaining == 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_before_consuming_a_byte_for_an_invalid_destination() {
        for rejected in [None, Some(4)] {
            let mut device = FwCfg::test_device();
            let mut rep = RepInput {
                address: 0,
                remaining: 4,
            };
            let mut ram = [0x55; 4];
            let resolve = |_: &mut [u8], address: u64| match address {
                2 => rejected,
                address => Some(address as usize),
            };
            assert_eq!(rep.write_chunk(&mut device, &mut ram, false, resolve), None);
            assert_eq!(ram, [b'Q', b'E', 0x55, 0x55]);
            assert_eq!((rep.address, rep.remaining), (2, 2));
            assert_eq!(device.read_byte(), b'M');
        }
    }

    #[test]
    fn bounds_each_exit_and_can_resume_at_the_next_byte() {
        let mut device = FwCfg::test_device();
        let mut rep = RepInput {
            address: 32,
            remaining: 33,
        };
        let mut ram = [0x55; 33];
        let resolve = |_: &mut [u8], address: u64| Some(address as usize);
        assert_eq!(
            rep.write_chunk(&mut device, &mut ram, true, resolve),
            Some(false)
        );
        assert_eq!((rep.address, rep.remaining), (0, 1));
        assert_eq!(&ram[29..], b"UMEQ");
        assert_eq!(ram[0], 0x55);
        assert_eq!(
            rep.write_chunk(&mut device, &mut ram, true, resolve),
            Some(true)
        );
        assert_eq!((rep.address, rep.remaining), (u64::MAX, 0));
        assert_eq!(ram[0], 0);
        assert_eq!(
            rep.write_chunk(&mut device, &mut ram, true, |_, _| panic!()),
            Some(true)
        );
    }
}
