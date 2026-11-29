use std::{num::NonZeroU64, os::unix::fs::FileExt};

use sill_storage::AttachmentManifest;

use super::{ErrorKind, ScratchFile, assert_error};

#[test]
fn rejects_wrong_id_or_invalid_access() {
    let id = NonZeroU64::new(1).unwrap();
    let (_scratch, file) = ScratchFile::create(0);
    let mut record = b"SILLAT01".to_vec();
    record.extend_from_slice(&1u64.to_le_bytes());
    record.extend_from_slice(&512u64.to_le_bytes());
    record.extend_from_slice(b"\x01disk.raw");
    file.write_all_at(&record, 0).unwrap();
    assert_eq!(AttachmentManifest::read(&file, id).unwrap().basename, "disk.raw");
    let wrong_id = NonZeroU64::new(2).unwrap();
    assert_error(AttachmentManifest::read(&file, wrong_id), ErrorKind::InvalidData);
    file.write_all_at(&[2], 24).unwrap();
    assert_error(AttachmentManifest::read(&file, id), ErrorKind::InvalidData);
}
