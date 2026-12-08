//! Monitor mode's flag and words socket (#9211, `lamp_ipc::monitor`).
//!
//! The voice and lamp-tasks don't know lamp-peek's mode, and the bus is a
//! folder any lamp part may subscribe in, so a turn's words never go on it
//! (`voice/exchange`, `tasks/step` carry names, numbers and times only).
//! In monitor mode lamp-peek makes its flag, `monitor`, beside its admin
//! socket (`/run/lampos-peek/`), and listens on `words.sock` there; in any
//! other mode it removes the flag, and systemd removes the whole folder
//! (`RuntimeDirectory=lampos-peek`) whenever lamp-peek stops, so the flag
//! never outlives the mode, even when lamp-peek then fails to start.
//!
//! Each connection hands over one line, `{"topic":…,"message":…}`: a turn's
//! exchange or a task's step with its words. It is taken only from a
//! connector the kernel names the voice or lamp-tasks
//! (`lamp_ipc::monitor::writer_may`), as the eyes take only lamp-control
//! for their frames; the writers, in turn, hand words only to a listener the
//! kernel names lamp-peek. What comes goes to the timeline, which keeps
//! words in monitor mode only ([`crate::timeline::Timeline::take_words`]).
use crate::watch::Seen;
use lamp_ipc::{
    caller::Caller,
    monitor::{FLAG_NAME, MOST_LINE_BYTES, WORDS_SOCKET_NAME},
};
use std::{
    fs,
    io::{self, BufRead, BufReader, Read},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    sync::{Mutex, PoisonError},
    time::Duration,
};

/// How long a connector has to hand its line over.
const READ_WITHIN: Duration = Duration::from_millis(200);

/// Monitor mode's flag in `folder` (lamp-peek's, beside its admin socket):
/// made, an empty file only lamp-peek's user may change, when `on`;
/// removed otherwise. A flag already gone is no error.
pub fn set_flag(folder: &Path, on: bool) -> io::Result<()> {
    let flag = folder.join(FLAG_NAME);
    if on {
        fs::write(&flag, b"")?;
        fs::set_permissions(&flag, fs::Permissions::from_mode(0o600))
    } else {
        match fs::remove_file(&flag) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

/// Listens on the words socket in `folder` (a stale one is replaced),
/// mode 0600: lamp-peek's user, and root.
pub fn bind(folder: &Path) -> io::Result<UnixListener> {
    let path = folder.join(WORDS_SOCKET_NAME);
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Takes one line from each connector `may` lets in, into `seen`'s
/// timeline, for as long as the process runs ([`take_one`]).
pub fn serve(listener: &UnixListener, seen: &Mutex<Seen>, may: impl Fn(Option<&Caller>) -> bool) {
    for stream in listener.incoming().flatten() {
        take_one(stream, seen, &may);
    }
}

/// One connector's line into `seen`'s timeline, if `may` lets in the
/// connector the kernel names, before a byte of it is read. One refused,
/// slow, or past [`MOST_LINE_BYTES`] gives nothing. Whether a line came.
fn take_one(
    stream: UnixStream,
    seen: &Mutex<Seen>,
    may: &impl Fn(Option<&Caller>) -> bool,
) -> bool {
    if !may(lamp_ipc::caller::of_stream(&stream).as_ref()) {
        return false;
    }
    let _ = stream.set_read_timeout(Some(READ_WITHIN));
    let mut line = Vec::new();
    let limit = u64::try_from(MOST_LINE_BYTES).unwrap_or(u64::MAX) + 1;
    if BufReader::new(stream.take(limit))
        .read_until(b'\n', &mut line)
        .is_err()
        || line.pop() != Some(b'\n')
    {
        return false;
    }
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        });
    seen.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .timeline
        .take_words(&line, at);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::Timeline;
    use std::io::Write;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::path::PathBuf::from(format!("/tmp/lpw-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The flag is made in monitor mode and removed in any other; removing
    /// one that is not there is no error.
    #[test]
    fn the_flag_is_made_in_monitor_mode_and_removed_otherwise() {
        let dir = folder("flag");
        let flag = dir.join(FLAG_NAME);
        set_flag(&dir, true).unwrap();
        assert!(lamp_ipc::monitor::flag_at(&flag));
        assert_eq!(
            fs::metadata(&flag).unwrap().permissions().mode() & 0o777,
            0o600
        );
        set_flag(&dir, false).unwrap();
        assert!(!flag.exists());
        set_flag(&dir, false).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    /// A connector the kernel names neither the voice nor lamp-tasks hands
    /// nothing over; one let in has its exchange's words on the timeline,
    /// with words on only.
    #[test]
    fn only_a_writer_let_in_reaches_the_timeline() {
        let dir = folder("serve");
        let listener = bind(&dir).unwrap();
        let path = dir.join(WORDS_SOCKET_NAME);
        let line = "{\"topic\":\"voice/exchange\",\"message\":{\"request\":3,\"calls\":[{\"name\":\"weather\",\"args\":{\"text\":\"{}\"}}],\"sent\":{\"text\":\"Weather?\"},\"reply\":{\"text\":\"Warm.\"}}}\n";
        let lampos = Some(1_001);
        for (seen_words, writers) in [(true, true), (true, false), (false, true)] {
            let seen = Mutex::new(Seen {
                timeline: Timeline::new(seen_words),
                ..Seen::default()
            });
            let mut stream = UnixStream::connect(&path).unwrap();
            stream.write_all(line.as_bytes()).unwrap();
            drop(stream);
            let (stream, _) = listener.accept().unwrap();
            let may =
                |caller: Option<&Caller>| writers || lamp_ipc::monitor::writer_may(caller, lampos);
            assert_eq!(take_one(stream, &seen, &may), writers);
            let newest = seen.lock().unwrap().timeline.newest();
            let reply = newest.first().and_then(|entry| {
                entry.steps.iter().find_map(|(_, step)| match step {
                    crate::timeline::Step::Exchanged(exchange) => exchange.reply.clone(),
                    _ => None,
                })
            });
            assert_eq!(
                reply.map(|reply| reply.text),
                (seen_words && writers).then(|| "Warm.".to_owned()),
                "words {seen_words}, writer let in {writers}"
            );
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
