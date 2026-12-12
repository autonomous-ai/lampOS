//! A file the updater reads (as root) in a folder another of the lamp's users can write: read through its folder's
//! handle as one regular file (`lamp_bus::files`), never through a link, never waiting on what is there, and at most
//! a bound the caller names. The file's own folder is opened from the one above it without following a link.
use std::ffi::OsStr;
use std::io;
use std::path::Path;

/// The bytes of the regular file at `path`, at most `most` of them.
/// - Not there (nor its folder): an error of kind `NotFound`.
/// - A link in its place: the error a no-follow open gives (`ELOOP`), as `O_NOFOLLOW` always told.
/// - Anything else that isn't a regular file: `InvalidData`.
/// - A regular file over `most`: `FileTooLarge`, so a caller can keep it
///   apart from one that isn't a file at all.
pub(crate) fn read(path: &Path, most: u64) -> io::Result<Vec<u8>> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;
    let folder = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let folder = match (folder.parent(), folder.file_name()) {
        (Some(above), Some(last)) if !above.as_os_str().is_empty() => {
            lamp_bus::files::dir_at(&lamp_bus::files::dir(above)?, last)?
        }
        _ => lamp_bus::files::dir(folder)?,
    };
    read_in(&folder, name, most)
}

fn read_in(folder: &std::os::fd::OwnedFd, name: &OsStr, most: u64) -> io::Result<Vec<u8>> {
    match lamp_bus::files::read_regular_at(folder, name, most) {
        Ok(Some(bytes)) if bytes.len() as u64 > most => Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            format!("{}: over {most} bytes", name.to_string_lossy()),
        )),
        Ok(Some(bytes)) => Ok(bytes),
        Ok(None) => Err(io::ErrorKind::NotFound.into()),
        Err(error) => {
            // A link in its place keeps the error its callers already tell apart (`ELOOP`).
            if matches!(
                lamp_bus::files::kind_at(folder, name),
                Ok(Some(rustix::fs::FileType::Symlink))
            ) {
                Err(io::Error::from_raw_os_error(
                    rustix::io::Errno::LOOP.raw_os_error(),
                ))
            } else {
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_regular_file_is_read_and_anything_else_is_refused_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("on");
        assert_eq!(read(&file, 64).unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(
            read(&dir.path().join("gone").join("on"), 64)
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
        fs::write(&file, "weather\n").unwrap();
        assert_eq!(read(&file, 64).unwrap(), b"weather\n");
        fs::remove_file(&file).unwrap();
        let elsewhere = dir.path().join("elsewhere");
        fs::write(&elsewhere, "secret\n").unwrap();
        std::os::unix::fs::symlink(&elsewhere, &file).unwrap();
        assert_eq!(
            read(&file, 64).unwrap_err().raw_os_error(),
            Some(rustix::io::Errno::LOOP.raw_os_error())
        );
        fs::remove_file(&file).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&file)
                .status()
                .unwrap()
                .success()
        );
        let began = std::time::Instant::now();
        assert_eq!(
            read(&file, 64).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert!(began.elapsed() < std::time::Duration::from_secs(1));
        fs::remove_file(&file).unwrap();
        fs::write(&file, "x".repeat(65)).unwrap();
        assert_eq!(
            read(&file, 64).unwrap_err().kind(),
            io::ErrorKind::FileTooLarge
        );
        // The file's own folder swapped for a link: refused.
        let real = dir.path().join("real");
        fs::create_dir(&real).unwrap();
        fs::write(real.join("on"), "weather\n").unwrap();
        std::os::unix::fs::symlink(&real, dir.path().join("swapped")).unwrap();
        assert!(read(&dir.path().join("swapped").join("on"), 64).is_err());
        assert_eq!(read(&real.join("on"), 64).unwrap(), b"weather\n");
    }
}
