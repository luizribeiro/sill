use std::{
    ffi::OsStr,
    fs,
    os::unix::fs::{DirBuilderExt, FileExt, PermissionsExt, symlink},
    process::Command,
    sync::Barrier,
};

use sill_storage::import_raw;

use super::{
    AtomicUsize, ErrorKind, File, OpenOptions, Ordering, PathBuf, ScratchFile, assert_error,
};

pub(super) struct ScratchDirectory(pub(super) PathBuf);

impl ScratchDirectory {
    pub(super) fn create() -> (Self, File) {
        static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);
        loop {
            let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("sill-import-test-{}-{id}", std::process::id()));
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return (Self(path.clone()), File::open(&path).unwrap()),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => panic!("create scratch directory: {error}"),
            }
        }
    }
}

impl Drop for ScratchDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn cli_publishes_only_complete_fixed_capacity_images() {
    const SIZE: u64 = 1024 * 1024;
    let (directory, _file) = ScratchDirectory::create();
    let (source, file) = ScratchFile::create(SIZE - 1);
    let import = || {
        Command::new(env!("CARGO_BIN_EXE_sill-storage"))
            .arg("--import")
            .arg(&source.0)
            .arg(&directory.0)
            .arg("app.raw")
            .output()
            .unwrap()
    };
    let published = directory.0.join("app.raw");
    assert!(!import().status.success());
    assert!(!published.exists());
    file.write_all_at(&[0xa4], SIZE - 1).unwrap();
    let result = import();
    assert!(result.status.success(), "{:?}", result.stderr);
    assert_eq!(fs::read(&published).unwrap(), fs::read(&source.0).unwrap());
    file.write_all_at(&[0x5b], SIZE - 1).unwrap();
    assert!(!import().status.success());
    assert_eq!(fs::read(published).unwrap()[SIZE as usize - 1], 0xa4);
    assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 1);
}

#[test]
fn publishes_one_complete_image_even_when_imports_compete() {
    let (scratch, directory) = ScratchDirectory::create();
    let payloads = [vec![0x24; 131_072], vec![0x9c; 131_072]];
    let (_left, left) = ScratchFile::create(payloads[0].len() as u64);
    let (_right, right) = ScratchFile::create(payloads[1].len() as u64);
    left.write_all_at(&payloads[0], 0).unwrap();
    right.write_all_at(&payloads[1], 0).unwrap();
    let name = OsStr::new("app.raw");
    let start = Barrier::new(2);
    let import = |source| {
        start.wait();
        import_raw(&directory, name, source, 131_072, 131_072)
    };
    let [first, second] = std::thread::scope(|scope| {
        let first = scope.spawn(|| import(&left));
        let second = import(&right);
        [first.join().unwrap(), second]
    });
    let expected = if first.is_ok() {
        assert_error(second, ErrorKind::AlreadyExists);
        &payloads[0]
    } else {
        second.unwrap();
        assert_error(first, ErrorKind::AlreadyExists);
        &payloads[1]
    };
    let image = scratch.0.join(name);
    assert_eq!(&fs::read(&image).unwrap(), expected);
    assert_eq!(fs::metadata(image).unwrap().permissions().mode() & 0o077, 0);
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
}

#[test]
fn rejects_bad_inputs_and_cleans_up_after_copy_failure() {
    let (scratch, directory) = ScratchDirectory::create();
    let (image, source) = ScratchFile::create(512);
    let name = OsStr::new("app.raw");
    for name in [
        "",
        ".",
        "..",
        "../app.raw",
        "src/app.raw",
        "app.raw/",
        ".sill-import-name",
    ] {
        assert_error(
            import_raw(&directory, OsStr::new(name), &source, 512, 512),
            ErrorKind::InvalidInput,
        );
    }
    for (size, limit) in [(0, 512), (512, 511), (511, 512), (513, 513)] {
        assert_error(
            import_raw(&directory, name, &source, size, limit),
            ErrorKind::InvalidInput,
        );
    }
    assert_error(
        import_raw(&directory, name, &directory, 512, 512),
        ErrorKind::InvalidInput,
    );
    let write_only = OpenOptions::new().write(true).open(&image.0).unwrap();
    assert!(import_raw(&directory, name, &write_only, 512, 512).is_err());
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 0);

    fs::set_permissions(&scratch.0, fs::Permissions::from_mode(0o720)).unwrap();
    assert_error(
        import_raw(&directory, name, &source, 512, 512),
        ErrorKind::PermissionDenied,
    );
}

#[test]
fn stays_in_the_open_directory_and_preserves_a_conflicting_symlink() {
    let (scratch, _parent) = ScratchDirectory::create();
    let original = scratch.0.join("original");
    let renamed = scratch.0.join("renamed");
    fs::create_dir(&original).unwrap();
    let directory = File::open(&original).unwrap();
    fs::rename(&original, &renamed).unwrap();
    fs::create_dir(&original).unwrap();

    let (image, source) = ScratchFile::create(512);
    source.write_all_at(&[0xa4; 512], 0).unwrap();
    let name = OsStr::new("app.raw");
    import_raw(&directory, name, &source, 512, 512).unwrap();
    assert_eq!(fs::read(renamed.join(name)).unwrap(), [0xa4; 512]);
    assert_eq!(fs::read_dir(&original).unwrap().count(), 0);

    let link = OsStr::new("existing.raw");
    let target = &image.0;
    symlink(target, renamed.join(link)).unwrap();
    assert_error(
        import_raw(&directory, link, &source, 512, 512),
        ErrorKind::AlreadyExists,
    );
    assert_eq!(&fs::read_link(renamed.join(link)).unwrap(), target);
    assert_eq!(fs::read_dir(&renamed).unwrap().count(), 2);
}
