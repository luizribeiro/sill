use sill_storage::Volume;
use std::{
    fs::{File, remove_file},
    io::ErrorKind,
    time::SystemTime,
};

#[test]
fn reads_only_within_the_extent() {
    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("sill-volume-{}-{nonce}", std::process::id()));
    let file = File::create_new(&path).unwrap();
    remove_file(path).unwrap();
    file.set_len(1024).unwrap();
    let mut volume = Volume::new(file, 512, 512).unwrap();
    assert_eq!(volume.capacity(), 512);
    volume.read(511, &mut [0]).unwrap();
    assert_eq!(
        volume.read(512, &mut [0]).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
}
