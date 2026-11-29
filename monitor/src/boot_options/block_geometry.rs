const PRIMARY: &[u8] = b"sill.block.bytes=";
const PEER: &[u8] = b"sill.block.peer-bytes=";
const SECTOR_BYTES: u64 = 512;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DiskGeometry(u64);

impl DiskGeometry {
    pub(crate) const DEFAULT: Self = Self(1024 * 1024);

    pub(crate) const fn from_bytes(bytes: u64) -> Option<Self> {
        // Driver positional I/O uses a signed offset.
        if bytes != 0 && bytes <= i64::MAX as u64 && bytes.is_multiple_of(SECTOR_BYTES) {
            Some(Self(bytes))
        } else {
            None
        }
    }

    pub(crate) const fn bytes(self) -> u64 {
        self.0
    }

    pub(crate) const fn sectors(self) -> u64 {
        self.0 / SECTOR_BYTES
    }
}

pub(crate) fn block_geometry(
    arguments: &[u8],
    manual_profile: bool,
    paired: bool,
) -> Option<[DiskGeometry; 2]> {
    let primary = geometry(arguments, PRIMARY);
    let peer = geometry(arguments, PEER);
    if primary.is_none() && peer.is_none() {
        return None;
    }
    assert!(
        manual_profile,
        "custom disk capacity requires fixed sill.block.ready with sill.serial"
    );
    assert!(
        paired || peer.is_none(),
        "custom peer disk capacity requires sill.block.pair"
    );
    Some([primary, peer].map(|geometry| geometry.unwrap_or(DiskGeometry::DEFAULT)))
}

fn geometry(arguments: &[u8], key: &[u8]) -> Option<DiskGeometry> {
    let mut matches = arguments
        .split(|byte| byte.is_ascii_whitespace())
        .filter_map(|argument| argument.strip_prefix(key));
    let bytes = matches.next()?;
    assert!(matches.next().is_none(), "duplicate disk capacity");
    assert!(
        !bytes.is_empty() && bytes.iter().all(u8::is_ascii_digit),
        "invalid disk capacity"
    );
    let size = core::str::from_utf8(bytes)
        .unwrap()
        .parse::<u64>()
        .expect("disk capacity overflow");
    Some(
        DiskGeometry::from_bytes(size)
            .expect("disk capacity requires complete sectors within the Driver offset range"),
    )
}

#[cfg(test)]
#[test]
fn keeps_defaults_and_accepts_different_configured_capacities() {
    assert_eq!(block_geometry(b"", false, false), None);
    let [first, peer] = block_geometry(
        b"sill.block.bytes=16777216 sill.block.peer-bytes=512",
        true,
        true,
    )
    .unwrap();
    assert_eq!((first.bytes(), first.sectors()), (16_777_216, 32_768));
    assert_eq!((peer.bytes(), peer.sectors()), (512, 1));
    assert_eq!(
        block_geometry(b"sill.block.bytes=512", true, false).unwrap()[1],
        DiskGeometry::DEFAULT
    );
}

#[cfg(test)]
#[test]
fn rejects_malformed_capacities_and_profiles_without_a_claim() {
    for (arguments, ready, paired) in [
        ("sill.block.bytes=0", true, true),
        ("sill.block.bytes=513", true, true),
        ("sill.block.bytes=+512", true, true),
        ("sill.block.bytes=9223372036854775808", true, true),
        ("sill.block.bytes=18446744073709551616", true, true),
        ("sill.block.bytes=512 sill.block.bytes=1024", true, true),
        ("sill.block.bytes=512", false, false),
        ("sill.block.peer-bytes=512", true, false),
    ] {
        assert!(
            std::panic::catch_unwind(|| block_geometry(arguments.as_bytes(), ready, paired))
                .is_err()
        );
    }
}
