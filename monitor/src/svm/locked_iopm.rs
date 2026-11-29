use super::PAGE_SIZE;

const IOPM_BYTES: usize = 3 * PAGE_SIZE;

pub fn lock_application_iopm(map: &mut [u8; IOPM_BYTES]) {
    map.fill(u8::MAX);
}

#[allow(dead_code, reason = "used in host contracts and Kani bitmap models")]
pub fn intercepts(map: &[u8; IOPM_BYTES], port: u16, width: u8) -> bool {
    if !matches!(width, 1 | 2 | 4) {
        return true;
    }

    // AMD APM Vol. 2 §15.10 gives the linear IOPM three extra bits for wide accesses.
    let first = usize::from(port);
    (first..first + usize::from(width)).any(|bit| map[bit / 8] & (1 << (bit % 8)) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_bitmap_intercepts_every_port_and_width() {
        let mut map = [0; IOPM_BYTES];
        lock_application_iopm(&mut map);
        assert_eq!(map, [u8::MAX; IOPM_BYTES]);
        for port in u16::MIN..=u16::MAX {
            for width in [1, 2, 4] {
                assert!(intercepts(&map, port, width));
            }
        }
    }

    #[test]
    fn wide_check_covers_last_extension_bit() {
        let mut map = [0; IOPM_BYTES];
        let last = u16::MAX;
        let bit = usize::from(last) + 3;
        map[bit / 8] = 1 << (bit % 8);

        assert!(!intercepts(&map, last, 1));
        assert!(!intercepts(&map, last, 2));
        assert!(!intercepts(&map, last - 1, 4));
        assert!(intercepts(&map, last, 4));
        assert!(intercepts(&map, last, 0));
    }
}
