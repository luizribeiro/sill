use std::{ffi::OsString, fs, num::NonZeroU64, os::unix::fs::FileExt};

use sill_storage::{AttachmentManifest, import_attachment};

use super::{ErrorKind, ScratchFile, assert_error, import::ScratchDirectory};

fn manifest(basename: OsString, read_only: bool) -> AttachmentManifest {
    AttachmentManifest {
        id: NonZeroU64::new(1).unwrap(),
        basename,
        length: 512,
        read_only,
    }
}

#[test]
fn failed_attachment_import_leaves_no_bundle_or_staging_directory() {
    let (scratch, directory) = ScratchDirectory::create();
    let (_source, short) = ScratchFile::create(511);
    let spec = manifest("disk.raw".into(), false);
    assert_error(
        import_attachment(&directory, &short, &spec, 512),
        ErrorKind::InvalidInput,
    );
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 0);

    let (_source, file) = ScratchFile::create(512);
    let occupied = scratch.0.join("attachment-1");
    fs::create_dir(&occupied).unwrap();
    assert_error(
        import_attachment(&directory, &file, &spec, 512),
        ErrorKind::AlreadyExists,
    );
    assert_eq!(fs::read_dir(&occupied).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
}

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
