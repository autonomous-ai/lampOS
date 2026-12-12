//! `camera/image` as this part's frame source (#10152, "everything over
//! topics"): in place of the camera's private frame link, the frame is the
//! file the eyes' newest `camera/image` message names
//! (`lamp_msgs::ImageRef`), in the eyes' folder for it
//! (`/run/lampos-eyes-image`, which only the camera's readers see).
//!
//! The rules of the frame link ([`crate::frames`]) are kept:
//!
//! - **One request at a time**, served only by a message that is still good
//!   (its own `expires_ms`, 2 s from the eyes) and whose capture stamp is no
//!   older than the request's `max_age_us`.
//! - **The privacy lineage**: the eyes say `camera/image` only while the camera
//!   is open under its permission, and remove the file the moment it closes.
//!   A frame is kept only if, after it is read, the file is still the same
//!   file it was read from and the newest message is still good; otherwise
//!   it is dropped and wiped, as a frame under a new grant is. The message's
//!   topic boot is the frame's [`Lineage`]: the eyes begin again with a new
//!   one, and the taker drops everything when it changes.
//! - **A close drops everything at once**, as the link's close does: once a
//!   frame has been handed in this session, every step checks the camera is
//!   still open (a good message, the same publisher boot, the file there).
//!   A gap is said as an error (`ConnectionAborted`), so the taker drops
//!   everything and says sending stopped, and the session counts on: the next
//!   frame's lineage differs. A file replaced while its message stands is a
//!   new frame (the eyes rename each new one over it), not a close.
//! - **Never through a link**: the folder is opened by its path and the file
//!   by its name in it, never followed, a regular file only, at most
//!   [`lamp_camera::MAX_FRAME_BYTES`].
use crate::frames::{Frame, Lineage, Source};
use lamp_bus::{Bus, Message, Subscriber};
use lamp_msgs::ImageRef;
use rustix::fs::{AtFlags, FileType, Mode, OFlags};
use std::{
    fs::File,
    io::{self, Read},
    os::fd::OwnedFd,
    path::{Path, PathBuf},
    time::Duration,
};
use zeroize::Zeroize;

/// The eyes' folder for `camera/image`'s file in the product.
pub const FOLDER: &str = "/run/lampos-eyes-image";
/// This part's subscriber name on `camera/image`.
const NAME: &str = "seen";

/// The two clocks a frame is placed with: this part's (the boot's monotonic
/// microseconds, as the ring's mark) and the wall clock's milliseconds, which
/// the message's capture stamp is on.
pub type Clock = Box<dyn Fn() -> (u64, u64) + Send>;

/// What became of the frames read, for `diagnostics`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Read, then dropped: the file changed or the message went stale while
    /// it was read.
    pub dropped: u64,
    /// The file was gone when it was opened: the camera closed.
    pub gone: u64,
    /// Closes of the camera seen after a frame was handed: each dropped
    /// everything at once.
    pub closed: u64,
}

/// The newest good message's frame, its lineage and when it was captured.
struct Said {
    image: ImageRef,
    boot: String,
    message: Message,
}

/// `camera/image` as a [`Source`].
pub struct TopicImage {
    bus: Bus,
    folder: PathBuf,
    subscriber: Option<Subscriber>,
    newest: Option<Said>,
    outstanding: Option<(u64, u32)>,
    requests: u64,
    clock: Clock,
    counts: Counts,
    /// One more after each close seen; part of every frame's lineage.
    session: u64,
    /// The boot the last frame handed in this session was said under; none
    /// before the first, and after a close.
    handed: Option<String>,
    #[cfg(test)]
    pub(crate) after_read: Option<Box<dyn FnMut() + Send>>,
}

fn monotonic_us() -> u64 {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    let seconds = u64::try_from(now.tv_sec).unwrap_or(0);
    let nanos = u64::try_from(now.tv_nsec).unwrap_or(0);
    seconds
        .saturating_mul(1_000_000)
        .saturating_add(nanos / 1_000)
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_millis() as u64)
        .unwrap_or(0)
}

fn invalid(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

impl TopicImage {
    /// `camera/image` on `bus`, its files read only from `folder`.
    pub fn new(bus: &Bus, folder: &Path) -> Self {
        Self::with_clock(bus, folder, Box::new(|| (monotonic_us(), unix_ms())))
    }

    pub fn with_clock(bus: &Bus, folder: &Path, clock: Clock) -> Self {
        Self {
            bus: bus.clone(),
            folder: folder.to_path_buf(),
            subscriber: None,
            newest: None,
            outstanding: None,
            requests: 0,
            clock,
            counts: Counts::default(),
            session: 0,
            handed: None,
            #[cfg(test)]
            after_read: None,
        }
    }

    pub fn counts(&self) -> Counts {
        self.counts
    }

    /// Takes every message waiting, and keeps the newest that parses.
    fn drain(&mut self) -> io::Result<()> {
        let Some(subscriber) = self.subscriber.as_mut() else {
            return Ok(());
        };
        while let Some(message) = subscriber.recv(Duration::ZERO)? {
            if let Ok(image) = message.parse::<ImageRef>()
                && image.check().is_ok()
            {
                self.newest = Some(Said {
                    boot: message.header.boot.clone(),
                    image,
                    message,
                });
            }
        }
        Ok(())
    }

    /// Whether the newest message is still good.
    fn newest_good(&self) -> bool {
        match (&self.newest, &self.subscriber) {
            (Some(said), Some(subscriber)) => !said.message.header.expired_by(&subscriber.now()),
            _ => false,
        }
    }

    /// Whether the camera closed since the last frame handed: no good
    /// message, another publisher boot, or the newest message's file gone.
    fn closed_since(&mut self) -> io::Result<bool> {
        let Some(boot) = self.handed.clone() else {
            return Ok(false);
        };
        self.drain()?;
        if !self.newest_good() {
            return Ok(true);
        }
        let Some(said) = self.newest.as_ref() else {
            return Ok(true);
        };
        if said.boot != boot {
            return Ok(true);
        }
        let Some(name) = self.name_in_folder(&said.image.path) else {
            return Ok(true);
        };
        let gone = match rustix::fs::statat(
            rustix::fs::CWD,
            self.folder.join(name),
            AtFlags::SYMLINK_NOFOLLOW,
        ) {
            Ok(stat) => FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile,
            Err(rustix::io::Errno::NOENT) => true,
            Err(error) => return Err(error.into()),
        };
        Ok(gone)
    }

    /// A close seen: everything this source holds goes, the session counts
    /// on, and the taker is told as a link's close tells it.
    fn close(&mut self, jpeg: &mut Vec<u8>) -> io::Error {
        jpeg.zeroize();
        self.handed = None;
        self.newest = None;
        self.outstanding = None;
        self.session += 1;
        self.counts.closed = self.counts.closed.saturating_add(1);
        io::Error::new(io::ErrorKind::ConnectionAborted, "camera/image closed")
    }

    /// The file's name, when `path` is a file directly in this source's
    /// folder.
    fn name_in_folder<'a>(&self, path: &'a str) -> Option<&'a std::ffi::OsStr> {
        let path = Path::new(path);
        (path.parent() == Some(self.folder.as_path()))
            .then(|| path.file_name())
            .flatten()
    }
}

/// A read file's identity, with both handles held through the name check.
struct ReadFile {
    dir: OwnedFd,
    _file: OwnedFd,
    id: (u64, u64),
}

/// The file `name` in `folder`, read whole: never through a link, a regular
/// file only, at most `most` bytes; with its identity and its descriptor, which
/// the caller holds until it has checked the name is still that file: while it
/// is open its inode can't be freed and given to a new file under the name.
/// `None` when it isn't there.
fn read_file(
    folder: &Path,
    name: &std::ffi::OsStr,
    most: u64,
    jpeg: &mut Vec<u8>,
) -> io::Result<Option<ReadFile>> {
    let dir = rustix::fs::open(
        folder,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = match rustix::fs::openat(&dir, name, flags, Mode::empty()) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(rustix::io::Errno::LOOP) => {
            return Err(invalid(format!(
                "{}: a link, not read",
                name.to_string_lossy()
            )));
        }
        Err(error) => return Err(error.into()),
    };
    let stat = rustix::fs::fstat(&fd)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
        return Err(invalid(format!(
            "{}: not a regular file",
            name.to_string_lossy()
        )));
    }
    #[allow(clippy::unnecessary_cast)]
    let id = (stat.st_dev as u64, stat.st_ino as u64);
    jpeg.clear();
    File::from(fd.try_clone()?)
        .take(most + 1)
        .read_to_end(jpeg)?;
    if jpeg.len() as u64 > most {
        jpeg.zeroize();
        return Err(invalid(format!(
            "{}: over {most} bytes",
            name.to_string_lossy()
        )));
    }
    Ok(Some(ReadFile { dir, _file: fd, id }))
}

/// The identity of `name` in `dir` now, never through a link.
fn identity(dir: &OwnedFd, name: &std::ffi::OsStr) -> Option<(u64, u64)> {
    let stat = rustix::fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW).ok()?;
    #[allow(clippy::unnecessary_cast)]
    let id = (stat.st_dev as u64, stat.st_ino as u64);
    (FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile).then_some(id)
}

impl Source for TopicImage {
    fn connected(&self) -> bool {
        self.subscriber.is_some()
    }

    fn connect(&mut self) -> io::Result<bool> {
        if self.subscriber.is_none() {
            self.subscriber = Some(self.bus.subscribe_typed(
                ImageRef::TOPIC,
                NAME,
                ImageRef::TYPE,
            )?);
        }
        Ok(true)
    }

    fn outstanding(&self) -> Option<u64> {
        self.outstanding.map(|(id, _)| id)
    }

    fn request(&mut self, max_age_us: u32) -> io::Result<u64> {
        self.requests += 1;
        self.outstanding = Some((self.requests, max_age_us));
        Ok(self.requests)
    }

    fn poll(&mut self, jpeg: &mut Vec<u8>) -> io::Result<Option<Frame>> {
        // Every step, a request out or not: a close after a frame was handed
        // drops everything at once.
        if self.closed_since()? {
            return Err(self.close(jpeg));
        }
        let Some((request, max_age_us)) = self.outstanding else {
            return Ok(None);
        };
        self.drain()?;
        if !self.newest_good() {
            return Ok(None);
        }
        let Some(said) = self.newest.as_ref() else {
            return Ok(None);
        };
        let (now_us, now_unix_ms) = (self.clock)();
        let stamp_us = (said.image.stamp * 1_000_000.0).max(0.0) as u64;
        let age_us = now_unix_ms.saturating_mul(1_000).saturating_sub(stamp_us);
        if age_us > u64::from(max_age_us) {
            // Too old for this request: a newer frame may come.
            return Ok(None);
        }
        let Some(name) = self.name_in_folder(&said.image.path).map(ToOwned::to_owned) else {
            return Err(invalid(format!(
                "camera/image names {}, not a file in {}",
                said.image.path,
                self.folder.display()
            )));
        };
        let (boot, width, height, encoding) = (
            said.boot.clone(),
            said.image.width,
            said.image.height,
            said.image.encoding.clone(),
        );
        let most = lamp_camera::MAX_FRAME_BYTES as u64;
        // `read` holds the file open through the check below, keeping its inode.
        let Some(read) = read_file(&self.folder, &name, most, jpeg)? else {
            // The camera closed: the eyes removed the file.
            self.counts.gone = self.counts.gone.saturating_add(1);
            if self.handed.is_some() {
                return Err(self.close(jpeg));
            }
            self.newest = None;
            return Ok(None);
        };
        #[cfg(test)]
        if let Some(hook) = self.after_read.as_mut() {
            hook();
        }
        // Kept only if it is still the file read and the camera still says
        // so: a close or a new file in between drops it.
        self.drain()?;
        let same_lineage = self
            .newest
            .as_ref()
            .is_some_and(|newest| newest.boot == boot);
        let now = identity(&read.dir, &name);
        if now.is_none() || !self.newest_good() || !same_lineage {
            // Closed while it was read.
            if self.handed.is_some() {
                return Err(self.close(jpeg));
            }
            jpeg.zeroize();
            self.counts.dropped = self.counts.dropped.saturating_add(1);
            return Ok(None);
        }
        if now != Some(read.id) {
            // A newer frame renamed over it while it was read: this one goes,
            // the next request takes the newer.
            jpeg.zeroize();
            self.counts.dropped = self.counts.dropped.saturating_add(1);
            return Ok(None);
        }
        self.outstanding = None;
        self.handed = Some(boot.clone());
        Ok(Some(Frame {
            request,
            lineage: Lineage::Topic {
                boot,
                session: self.session,
            },
            format: if encoding == "jpeg" { *b"MJPG" } else { [0; 4] },
            width,
            height,
            derived: None,
            dequeue_completed_at_us: now_us.saturating_sub(age_us),
        }))
    }

    fn disconnect(&mut self) {
        // The session is kept: a frame after a disconnect is never under the
        // lineage of one before a close.
        self.subscriber = None;
        self.newest = None;
        self.outstanding = None;
        self.handed = None;
    }
}

#[cfg(test)]
mod tests;
