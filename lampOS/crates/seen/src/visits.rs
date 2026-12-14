//! The eyes' visits file (#6543, docs/seen.md, "The product unit").
//!
//! `lamp-seen visits --folder DIR`, run by `lamp-seen.service` before
//! `lamp-seen serve`, keeps one line in [`FILE`] in `lamp-seen`'s runtime
//! folder with `LAMP_SEEN_ACTIVITY=on`, and removes it with the switch off:
//!
//! ```text
//! LAMP_EYES_VISITS=--visits on
//! ```
//!
//! `lamp-eyes.service` loads it as an `EnvironmentFile=` and puts
//! `$LAMP_EYES_VISITS` on its command line: the eyes' `--visits`,
//! `humans/familiar`, a level with no name, face or picture (the first
//! builder's yes on #6543), once read by the gate's stranger check. The gate
//! has none since the owner's word on #6543, and the line is kept as it was.
//! No file, no visits. Kept until the lamp restarts (the folder is tmpfs,
//! kept across a stop of `lamp-seen`).
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// The file's name, in `lamp-seen`'s runtime folder.
pub const FILE: &str = "eyes-visits.env";

/// The file's one line: the eyes' familiarity levels on `humans/familiar`
/// (once read by the gate's stranger check, now gone).
pub const LINE: &str = "LAMP_EYES_VISITS=--visits on";

/// The switch on: [`FILE`] in `folder` kept as [`LINE`], written whole (a
/// file beside it, mode 0600, renamed over it) when it says anything else.
/// Off: removed.
pub fn keep(folder: &Path, on: bool) -> io::Result<()> {
    let visits = folder.join(FILE);
    if !on {
        return remove(&visits);
    }
    let text = format!("{LINE}\n");
    if fs::read_to_string(&visits).ok().as_deref() != Some(text.as_str()) {
        write_whole(&visits, text.as_bytes())?;
    }
    Ok(())
}

/// `file` removed; none there is no error.
fn remove(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// `bytes` written whole to `file`: a file beside it, mode 0600, renamed
/// over it.
fn write_whole(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut next = file.as_os_str().to_owned();
    next.push(".next");
    let next = PathBuf::from(next);
    let _ = fs::remove_file(&next);
    let mut written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&next)?;
    written.write_all(bytes)?;
    written.sync_all()?;
    drop(written);
    fs::rename(&next, file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("seen-visits-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// The start step keeps the eyes' visits line, 0600, with the switch on,
    /// and removes it with the switch off.
    #[test]
    fn on_keeps_the_visits_line_and_off_removes_it() {
        let folder = folder("on");
        keep(&folder, true).unwrap();
        assert_eq!(
            fs::read_to_string(folder.join(FILE)).unwrap(),
            "LAMP_EYES_VISITS=--visits on\n"
        );
        assert_eq!(
            fs::metadata(folder.join(FILE))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        keep(&folder, false).unwrap();
        assert!(!folder.join(FILE).exists());
        keep(&folder, false).unwrap();
        fs::remove_dir_all(&folder).unwrap();
    }

    /// A file that says anything else is written again whole.
    #[test]
    fn another_line_is_written_again() {
        let folder = folder("again");
        for text in [
            "",
            "LAMP_EYES_VISITS=--visits off\n",
            "LAMP_EYES_VISITS=--visits on",
        ] {
            fs::write(folder.join(FILE), text).unwrap();
            keep(&folder, true).unwrap();
            assert_eq!(
                fs::read_to_string(folder.join(FILE)).unwrap(),
                format!("{LINE}\n"),
                "{text:?}"
            );
        }
        fs::remove_dir_all(&folder).unwrap();
    }
}
