//! A file the voice reads in a folder another part of the lamp writes (the eyes', the cloud's, the skills', the
//! actions', Hermes's): read through its folder's handle, the file opened once without following a link or waiting
//! on what is there, nothing but a regular file, and at most a bound the caller names (`lamp_bus::files`).
//! `None` when it isn't there; anything else read is an error, and every caller takes an error as nothing.
use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::time::SystemTime;

/// The folder's handle and the file's name in it; `None` when the folder isn't there (so neither is the file).
/// The file's own folder is opened from the one above it without following a link (`dir_at`): that folder is
/// the other service's, and it could put a link in its place; the folders above it are opened by path, as named.
fn place(path: &Path) -> io::Result<Option<(std::os::fd::OwnedFd, &OsStr)>> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;
    let folder = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let opened = match (folder.parent(), folder.file_name()) {
        (Some(above), Some(last)) if !above.as_os_str().is_empty() => {
            lamp_bus::files::dir(above).and_then(|above| lamp_bus::files::dir_at(&above, last))
        }
        _ => lamp_bus::files::dir(folder),
    };
    match opened {
        Ok(handle) => Ok(Some((handle, name))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// The bytes of the regular file at `path`, at most `most`: over it is an error.
pub(crate) fn read(path: &Path, most: u64) -> io::Result<Option<Vec<u8>>> {
    let Some((folder, name)) = place(path)? else {
        return Ok(None);
    };
    read_in(&folder, name, most)
}

/// The bytes of the regular file at `path`, at most `most` + 1 of them, for a caller that says itself what a file
/// over `most` is.
pub(crate) fn read_up_to(path: &Path, most: u64) -> io::Result<Option<Vec<u8>>> {
    let Some((folder, name)) = place(path)? else {
        return Ok(None);
    };
    lamp_bus::files::read_regular_at(&folder, name, most)
}

fn read_in(folder: &std::os::fd::OwnedFd, name: &OsStr, most: u64) -> io::Result<Option<Vec<u8>>> {
    match lamp_bus::files::read_regular_at(folder, name, most)? {
        Some(bytes) if bytes.len() as u64 > most => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: over {most} bytes", name.to_string_lossy()),
        )),
        found => Ok(found),
    }
}

fn text(bytes: Vec<u8>) -> io::Result<String> {
    String::from_utf8(bytes).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "not UTF-8"))
}

/// [`read`] as text (UTF-8).
pub(crate) fn read_text(path: &Path, most: u64) -> io::Result<Option<String>> {
    read(path, most)?.map(text).transpose()
}

/// [`read_text`], and when the file was written: the time of the name in the same folder, never through a link.
pub(crate) fn read_text_with_time(
    path: &Path,
    most: u64,
) -> io::Result<Option<(String, SystemTime)>> {
    let Some((folder, name)) = place(path)? else {
        return Ok(None);
    };
    let Some(bytes) = read_in(&folder, name, most)? else {
        return Ok(None);
    };
    let stat = rustix::fs::statat(&folder, name, rustix::fs::AtFlags::SYMLINK_NOFOLLOW)
        .map_err(|error| io::Error::from_raw_os_error(error.raw_os_error()))?;
    // `st_mtime_nsec` is signed on some targets and unsigned on others: a conversion that suits both.
    let written = SystemTime::UNIX_EPOCH
        + std::time::Duration::new(
            u64::try_from(stat.st_mtime).unwrap_or(0),
            u32::try_from(stat.st_mtime_nsec).unwrap_or(0),
        );
    Ok(Some((text(bytes)?, written)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("voice-others-file-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_regular_file_is_read_and_a_missing_one_is_none() {
        let dir = scratch("read");
        let file = dir.join("known");
        assert_eq!(read_text(&file, 64).unwrap(), None);
        assert_eq!(
            read_text(&dir.join("no-folder").join("known"), 64).unwrap(),
            None
        );
        fs::write(&file, "Ann\n").unwrap();
        assert_eq!(read_text(&file, 64).unwrap().as_deref(), Some("Ann\n"));
        let (said, written) = read_text_with_time(&file, 64).unwrap().unwrap();
        assert_eq!(said, "Ann\n");
        assert_eq!(written, fs::metadata(&file).unwrap().modified().unwrap());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_link_a_fifo_and_a_file_over_the_bound_are_each_refused_and_nothing_is_read() {
        let dir = scratch("refused");
        let file = dir.join("known");
        let elsewhere = dir.join("elsewhere");
        fs::write(&elsewhere, "secret\n").unwrap();
        std::os::unix::fs::symlink(&elsewhere, &file).unwrap();
        assert!(read_text(&file, 64).is_err());
        assert!(read_text_with_time(&file, 64).is_err());
        fs::remove_file(&file).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&file)
                .status()
                .unwrap()
                .success()
        );
        let began = std::time::Instant::now();
        assert!(read(&file, 64).is_err());
        assert!(began.elapsed() < std::time::Duration::from_secs(1));
        fs::remove_file(&file).unwrap();
        fs::write(&file, "x".repeat(65)).unwrap();
        assert!(read(&file, 64).is_err());
        fs::write(&file, "x".repeat(64)).unwrap();
        assert_eq!(read(&file, 64).unwrap().map(|bytes| bytes.len()), Some(64));
        // The file's own folder swapped for a link to a folder holding a file of that name: refused.
        let real = dir.join("real");
        fs::create_dir(&real).unwrap();
        fs::write(real.join("known"), "Ann\n").unwrap();
        let swapped = dir.join("swapped");
        std::os::unix::fs::symlink(&real, &swapped).unwrap();
        assert!(read_text(&swapped.join("known"), 64).is_err());
        assert!(read_text_with_time(&swapped.join("known"), 64).is_err());
        assert_eq!(
            read_text(&real.join("known"), 64).unwrap().as_deref(),
            Some("Ann\n")
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
