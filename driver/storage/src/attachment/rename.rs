use std::{ffi::OsStr, fs::File, io};

#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64"
))]
pub(super) fn rename_without_replacing(parent: &File, from: &OsStr, to: &OsStr) -> io::Result<()> {
    use std::{
        ffi::{CString, c_long},
        os::{fd::AsRawFd, unix::ffi::OsStrExt},
    };

    const SYS_RENAMEAT2: c_long = 316;
    const RENAME_NOREPLACE: u32 = 1;
    unsafe extern "C" {
        fn syscall(number: c_long, ...) -> c_long;
    }

    let from = CString::new(from.as_bytes())?;
    let to = CString::new(to.as_bytes())?;
    let dir = parent.as_raw_fd();
    // SAFETY: The directory descriptor is live and both leaf names are NUL-terminated.
    if unsafe {
        syscall(
            SYS_RENAMEAT2,
            dir,
            from.as_ptr(),
            dir,
            to.as_ptr(),
            RENAME_NOREPLACE,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64"
)))]
pub(super) fn rename_without_replacing(
    _parent: &File,
    _from: &OsStr,
    _to: &OsStr,
) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "attachment publication requires Linux x86-64",
    ))
}
