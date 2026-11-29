use std::{
    ffi::OsString,
    fs::{self, File},
    num::NonZeroU64,
    os::unix::{
        ffi::OsStringExt,
        fs::{FileExt, symlink},
    },
    process::Command,
    sync::Barrier,
};

use sill_storage::{
    AttachmentManifest, AttachmentPublication, MANIFEST_NAME, import_attachment, open_attachment,
    open_declared_attachment,
};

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
fn imports_the_declared_geometry_and_bounds_io_at_the_last_sector() {
    let (scratch, directory) = ScratchDirectory::create();
    let length = 2 * 1024 * 1024;
    let (image, source) = ScratchFile::create(length);
    let tail = [0x7e; 512];
    source.write_all_at(&tail, length - 512).unwrap();
    let import = |id, image: &ScratchFile| {
        Command::new(env!("CARGO_BIN_EXE_sill-storage"))
            .args(["--import-attachment", id])
            .arg(&image.0)
            .arg(&scratch.0)
            .args(["disk.raw", "--read-only"])
            .output()
            .unwrap()
    };
    let result = import("1", &image);
    assert!(result.status.success(), "{:?}", result.stderr);
    let id = NonZeroU64::new(1).unwrap();
    let mut volume = open_declared_attachment(&directory, id).unwrap();
    assert_eq!(volume.capacity(), length);
    let mut readback = [0; 512];
    volume.read(length - 512, &mut readback).unwrap();
    assert_eq!(readback, tail);
    assert!(volume.read(length, &mut readback).is_err());
    assert_error(
        open_attachment(&directory, id, length / 2),
        ErrorKind::InvalidData,
    );

    let (partial, _) = ScratchFile::create(513);
    assert!(!import("2", &partial).status.success());
    assert!(!scratch.0.join("attachment-2").exists());
}

#[test]
fn publishes_one_consistent_attachment_after_competing_imports() {
    let (scratch, directory) = ScratchDirectory::create();
    let (_left_file, left) = ScratchFile::create(512);
    let (_right_file, right) = ScratchFile::create(512);
    left.write_all_at(&[0x33; 512], 0).unwrap();
    right.write_all_at(&[0xa6; 512], 0).unwrap();
    let left_manifest = manifest(OsString::from_vec(b"left-\xff.raw".to_vec()), true);
    let right_manifest = manifest("right.raw".into(), false);
    let start = Barrier::new(2);
    let publish = |source, manifest| {
        start.wait();
        import_attachment(&directory, source, manifest, 512)
    };
    let [first, second] = std::thread::scope(|scope| {
        let first = scope.spawn(|| publish(&left, &left_manifest));
        let second = publish(&right, &right_manifest);
        [first.join().unwrap(), second]
    });
    let (expected, contents) = if first.is_ok() {
        assert!(matches!(first.unwrap(), AttachmentPublication::Synced));
        assert_error(second, ErrorKind::AlreadyExists);
        (left_manifest, [0x33; 512])
    } else {
        assert!(matches!(second.unwrap(), AttachmentPublication::Synced));
        assert_error(first, ErrorKind::AlreadyExists);
        (right_manifest, [0xa6; 512])
    };
    let bundle = scratch.0.join("attachment-1");
    let record = File::open(bundle.join(MANIFEST_NAME)).unwrap();
    assert_eq!(
        AttachmentManifest::read(&record, expected.id).unwrap(),
        expected
    );
    assert_eq!(fs::read(bundle.join(expected.basename)).unwrap(), contents);
    assert_eq!(fs::read_dir(&bundle).unwrap().count(), 2);
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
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
fn rejects_corrupt_or_mismatched_manifest_records() {
    let id = NonZeroU64::new(1).unwrap();
    let (_scratch, file) = ScratchFile::create(0);
    let mut record = b"SILLAT01".to_vec();
    record.extend_from_slice(&1u64.to_le_bytes());
    record.extend_from_slice(&512u64.to_le_bytes());
    record.extend_from_slice(&[1]);
    record.extend_from_slice(b"disk-\xff.raw");
    file.write_all_at(&record, 0).unwrap();
    assert_eq!(
        AttachmentManifest::read(&file, id).unwrap(),
        manifest(OsString::from_vec(b"disk-\xff.raw".to_vec()), true)
    );
    assert_error(
        AttachmentManifest::read(&file, NonZeroU64::new(2).unwrap()),
        ErrorKind::InvalidData,
    );
    for offset in [0, 16, 24, 25] {
        let corrupted = if offset == 16 {
            &[0; 8][..]
        } else if offset == 24 {
            &[2][..]
        } else {
            &[0][..]
        };
        file.write_all_at(corrupted, offset as u64).unwrap();
        assert_error(AttachmentManifest::read(&file, id), ErrorKind::InvalidData);
        file.write_all_at(&record[offset..offset + corrupted.len()], offset as u64)
            .unwrap();
    }
    file.set_len(281).unwrap();
    assert_error(AttachmentManifest::read(&file, id), ErrorKind::InvalidData);
}

#[test]
fn cli_imports_a_read_only_bundle_and_the_open_volume_pins_the_image() {
    let size = 1024 * 1024;
    let (scratch, directory) = ScratchDirectory::create();
    let (source, file) = ScratchFile::create(size);
    file.write_all_at(&[0x54], 0).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_sill-storage"))
        .args(["--import-attachment", "1"])
        .arg(&source.0)
        .arg(&scratch.0)
        .args(["disk.raw", "--read-only"])
        .output()
        .unwrap();
    assert!(result.status.success(), "{:?}", result.stderr);
    let id = NonZeroU64::new(1).unwrap();
    let mut volume = open_attachment(&directory, id, size).unwrap();

    let image = scratch.0.join("attachment-1/disk.raw");
    fs::rename(&image, image.with_extension("old")).unwrap();
    File::create_new(&image).unwrap().set_len(size).unwrap();
    let mut byte = [0];
    volume.read(0, &mut byte).unwrap();
    assert_eq!(byte, [0x54]);
    assert_error(volume.write(0, &[0xff]), ErrorKind::PermissionDenied);
}

#[test]
fn opening_rejects_replaced_lengths_and_symlinked_bundle_members() {
    let (scratch, directory) = ScratchDirectory::create();
    let (_source, source) = ScratchFile::create(512);
    let spec = manifest("disk.raw".into(), false);
    assert!(matches!(
        import_attachment(&directory, &source, &spec, 512).unwrap(),
        AttachmentPublication::Synced
    ));
    assert_error(
        open_attachment(&directory, spec.id, 1024),
        ErrorKind::InvalidData,
    );

    let bundle = scratch.0.join("attachment-1");
    let raw = bundle.join("disk.raw");
    let enlarged = File::options().write(true).open(&raw).unwrap();
    enlarged.set_len(513).unwrap();
    assert_error(
        open_attachment(&directory, spec.id, 512),
        ErrorKind::InvalidData,
    );
    enlarged.set_len(512).unwrap();

    let target = bundle.join("disk-other.raw");
    fs::rename(&raw, &target).unwrap();
    symlink(&target, &raw).unwrap();
    assert_error(
        open_attachment(&directory, spec.id, 512),
        ErrorKind::InvalidInput,
    );
    fs::remove_file(&raw).unwrap();
    fs::rename(&target, &raw).unwrap();

    let record = bundle.join(MANIFEST_NAME);
    let target = bundle.join("other.meta");
    fs::rename(&record, &target).unwrap();
    symlink(&target, &record).unwrap();
    assert_error(
        open_attachment(&directory, spec.id, 512),
        ErrorKind::InvalidInput,
    );
    fs::remove_file(&record).unwrap();
    fs::rename(&target, &record).unwrap();

    let target = scratch.0.join("other-bundle");
    fs::rename(&bundle, &target).unwrap();
    symlink(&target, &bundle).unwrap();
    assert_error(
        open_attachment(&directory, spec.id, 512),
        ErrorKind::PermissionDenied,
    );
}
