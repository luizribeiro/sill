use std::{
    ffi::OsStr,
    fs,
    os::unix::fs::{DirBuilderExt, FileExt, PermissionsExt},
    sync::Barrier,
};

use sill_storage::import_raw;

use super::{AtomicUsize, ErrorKind, File, Ordering, PathBuf, ScratchFile, assert_error};

struct ScratchDirectory(PathBuf);

impl ScratchDirectory {
    fn create() -> (Self, File) {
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
