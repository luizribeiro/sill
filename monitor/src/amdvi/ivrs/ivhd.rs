use super::ParseError;

const TYPE10_PREFIX: usize = 24;
const TYPE11_PREFIX: usize = 40;
const MIN_MMIO_SPAN: u64 = 16 * 1024;

/// Raw firmware fields. Interpreting them requires IVRS revision and IVinfo policy.
#[derive(Debug, Eq, PartialEq)]
pub(crate) enum IvhdFeatures {
    Type10 {
        reporting: u32,
    },
    Type11 {
        attributes: u32,
        efr: u64,
        efr2: u64,
    },
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Ivhd<'a> {
    pub flags: u8,
    pub requester: u16,
    pub capability_offset: u16,
    pub mmio_base: u64,
    pub segment: u16,
    pub information: u16,
    pub features: IvhdFeatures,
    pub entries: &'a [u8],
}

impl<'a> Ivhd<'a> {
    pub(super) fn decode(bytes: &'a [u8]) -> Result<Self, ParseError> {
        let prefix_bytes = match bytes.first() {
            Some(0x10) => TYPE10_PREFIX,
            Some(0x11) => TYPE11_PREFIX,
            _ => return Err(ParseError::IvhdEncoding),
        };
        let (prefix, entries) = bytes
            .split_at_checked(prefix_bytes)
            .ok_or(ParseError::BlockLength)?;
        if entries.len() < 4 || !entries.len().is_multiple_of(4) {
            return Err(ParseError::BlockLength);
        }
        let capability_offset = u16::from_le_bytes(prefix[6..8].try_into().unwrap());
        let mmio_base = u64::from_le_bytes(prefix[8..16].try_into().unwrap());
        if !(0x40..=0xf4).contains(&capability_offset)
            || !capability_offset.is_multiple_of(4)
            || mmio_base == 0
            || !mmio_base.is_multiple_of(MIN_MMIO_SPAN)
            || mmio_base.checked_add(MIN_MMIO_SPAN).is_none()
        {
            return Err(ParseError::IvhdEncoding);
        }
        let reporting = u32::from_le_bytes(prefix[20..24].try_into().unwrap());
        let features = if prefix_bytes == TYPE10_PREFIX {
            IvhdFeatures::Type10 { reporting }
        } else {
            IvhdFeatures::Type11 {
                attributes: reporting,
                efr: u64::from_le_bytes(prefix[24..32].try_into().unwrap()),
                efr2: u64::from_le_bytes(prefix[32..40].try_into().unwrap()),
            }
        };
        Ok(Self {
            flags: prefix[1],
            requester: u16::from_le_bytes(prefix[4..6].try_into().unwrap()),
            capability_offset,
            mmio_base,
            segment: u16::from_le_bytes(prefix[16..18].try_into().unwrap()),
            information: u16::from_le_bytes(prefix[18..20].try_into().unwrap()),
            features,
            entries,
        })
    }
}
