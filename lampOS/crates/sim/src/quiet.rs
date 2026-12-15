//! `lamp-sim run DIR --log FILE` (native-sim.sh gives it): everything lamp-sim and its parts print goes to the file, and the terminal gets
//! only what a person needs: the page's link, the kit's address, the log's path, and the one line of an error that stops the lamp.

use std::fs::{File, OpenOptions};
use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static TERMINAL: OnceLock<(File, PathBuf)> = OnceLock::new();

/// From here on stdout and stderr, and every child's, are the file at `path` (appended, mode 0600). The terminal is kept for [`say`].
pub fn to_log(path: &Path) -> io::Result<()> {
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    // A copy no child inherits (`try_clone` sets close-on-exec).
    let terminal = File::from(std::os::fd::AsFd::as_fd(&io::stderr()).try_clone_to_owned()?);
    rustix::stdio::dup2_stdout(&log)?;
    rustix::stdio::dup2_stderr(&log)?;
    let _ = TERMINAL.set((terminal, path.to_owned()));
    Ok(())
}

/// The log's path, when there is one.
pub fn log() -> Option<&'static Path> {
    TERMINAL.get().map(|(_, path)| path.as_path())
}

/// One line on the terminal that `--log` left behind; nothing without `--log` (the terminal then has everything).
pub fn say(line: &str) {
    if let Some((terminal, _)) = TERMINAL.get() {
        let _ = writeln!(&*terminal, "{line}");
    }
}
