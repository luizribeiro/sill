#[path = "ivrs/ivhd.rs"]
mod ivhd;
pub(crate) use ivhd::{Ivhd, IvhdFeatures};

#[cfg(kani)]
#[path = "ivrs/proof.rs"]
mod proof;

const HEADER_BYTES: usize = 48;
const BLOCK_HEADER_BYTES: usize = 6;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ParseError {
    Header,
    Checksum,
    BlockLength,
    IvhdEncoding,
}

pub(crate) struct Ivrs<'a>(&'a [u8]);

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Descriptor<'a> {
    Hardware(Ivhd<'a>),
    Opaque { kind: u8, bytes: &'a [u8] },
}

impl<'a> Ivrs<'a> {
    pub(crate) fn parse(bytes: &'a [u8]) -> Result<Self, ParseError> {
        if bytes.len() < HEADER_BYTES
            || &bytes[..4] != b"IVRS"
            || u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize != bytes.len()
        {
            return Err(ParseError::Header);
        }
        if bytes.iter().copied().fold(0u8, u8::wrapping_add) != 0 {
            return Err(ParseError::Checksum);
        }
        let payload = &bytes[HEADER_BYTES..];
        let mut remaining = payload;
        while !remaining.is_empty() {
            let (block, tail) = split_block(remaining)?;
            decode(block)?;
            remaining = tail;
        }
        Ok(Self(payload))
    }

    pub(crate) fn descriptors(&self) -> impl Iterator<Item = Descriptor<'a>> {
        let mut remaining = self.0;
        core::iter::from_fn(move || {
            if remaining.is_empty() {
                return None;
            }
            let (block, tail) = split_block(remaining).expect("validated IVRS block extent");
            remaining = tail;
            Some(decode(block).expect("validated IVRS descriptor"))
        })
    }
}

fn split_block(bytes: &[u8]) -> Result<(&[u8], &[u8]), ParseError> {
    let header = bytes
        .get(..BLOCK_HEADER_BYTES)
        .ok_or(ParseError::BlockLength)?;
    let length = usize::from(u16::from_le_bytes([header[2], header[3]]));
    if length < BLOCK_HEADER_BYTES {
        return Err(ParseError::BlockLength);
    }
    bytes
        .split_at_checked(length)
        .ok_or(ParseError::BlockLength)
}

fn decode(bytes: &[u8]) -> Result<Descriptor<'_>, ParseError> {
    match bytes[0] {
        0x10 | 0x11 => Ivhd::decode(bytes).map(Descriptor::Hardware),
        kind => Ok(Descriptor::Opaque { kind, bytes }),
    }
}
