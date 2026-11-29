mod open;
mod publish;
mod rename;
mod stage;

use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, ErrorKind},
    num::NonZeroU64,
    os::unix::{ffi::OsStrExt, fs::FileExt},
};

use crate::import::valid_name;
pub use open::{open_attachment, open_declared_attachment};
pub(crate) use publish::StagedAttachment;
pub use publish::{AttachmentPublication, import_attachment};

pub const MANIFEST_NAME: &str = "attachment.meta";
const MAGIC: &[u8; 8] = b"SILLAT01";
const HEADER: usize = 25;
const MAX_BASENAME: usize = 255;

pub fn validate_block_length(length: u64) -> io::Result<()> {
    if length != 0 && length <= i64::MAX as u64 && length.is_multiple_of(512) {
        Ok(())
    } else {
        Err(io::Error::new(
            ErrorKind::InvalidData,
            "raw block image requires complete sectors within the Driver offset range",
        ))
    }
}

/// One offline attachment record. The ID is supplied by trusted configuration.
#[derive(Debug, Eq, PartialEq)]
pub struct AttachmentManifest {
    pub id: NonZeroU64,
    pub basename: OsString,
    pub length: u64,
    pub read_only: bool,
}

impl AttachmentManifest {
    /// Reads an immutable manifest from a regular descriptor pinned by the caller.
    pub fn read(file: &File, expected_id: NonZeroU64) -> io::Result<Self> {
        let metadata = file.metadata()?;
        if !metadata.is_file()
            || !((HEADER + 1) as u64..=(HEADER + MAX_BASENAME) as u64).contains(&metadata.len())
        {
            return Err(Self::invalid());
        }
        let mut bytes = [0; HEADER + MAX_BASENAME];
        let bytes = &mut bytes[..metadata.len() as usize];
        file.read_exact_at(bytes, 0)?;
        let id = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
        if &bytes[..8] != MAGIC || id != expected_id.get() || bytes[24] > 1 {
            return Err(Self::invalid());
        }
        let manifest = Self {
            id: expected_id,
            length: u64::from_le_bytes(bytes[16..24].try_into().unwrap()),
            read_only: bytes[24] == 1,
            basename: OsStr::from_bytes(&bytes[HEADER..]).to_owned(),
        };
        manifest.validate()?;
        Ok(manifest)
    }

    fn invalid() -> io::Error {
        io::Error::new(ErrorKind::InvalidData, "invalid attachment manifest")
    }

    fn validate(&self) -> io::Result<()> {
        if self.length == 0
            || self.length > i64::MAX as u64
            || !valid_name(&self.basename)
            || self.basename == MANIFEST_NAME
            || self.basename.as_bytes().len() > MAX_BASENAME
        {
            return Err(Self::invalid());
        }
        Ok(())
    }

    fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(HEADER + self.basename.as_bytes().len());
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&self.id.get().to_le_bytes());
        bytes.extend_from_slice(&self.length.to_le_bytes());
        bytes.push(u8::from(self.read_only));
        bytes.extend_from_slice(self.basename.as_bytes());
        bytes
    }
}
