//! The camera stream for any program on the lamp, as a ROS image topic
//! (`camera/image`, #9416): with `LAMP_EYES_CAMERA_IMAGE=on` and the bus on
//! (`LAMP_BUS=on`); off unless set, and no product unit sets it.
//!
//! The eyes own the camera, and a frame is too large for a bus message
//! (docs/bus.md, "A camera frame stays off the bus"), so the topic names a
//! file the eyes keep. While the camera is open, its newest frame, as the
//! camera made it (MJPEG: never decoded or encoded for this, so it costs the
//! eyes one file write), replaces [`PATH`] at most every [`EVERY`]: written
//! beside it and renamed over it ([`Kept`]), so a reader gets one whole frame
//! or the one before, mode 0640, so the `lampos` group may read it. Each new
//! frame is then said on `camera/image` as [`ImageRef`], declared as
//! lamp-msgs declares it: the file's absolute path, the frame's width and
//! height from its own header, `jpeg`, and when the camera captured it. The
//! file always holds the newest frame, so a reader takes it when the message
//! comes. A message is good for [`LASTS`]. The file is removed the moment
//! the camera closes, for whatever reason, and when the eyes end: nothing is
//! written or kept while the camera is shut.
use crate::kept::Kept;
use lamp_bus::{Bus, Publisher};
use lamp_msgs::ImageRef;
use std::{
    io,
    path::Path,
    time::{Duration, SystemTime},
};

/// The switch, in the eyes' environment: `on` exactly; off unless set
/// (docs/switches.md).
pub const ENVIRONMENT: &str = "LAMP_EYES_CAMERA_IMAGE";
/// The file `camera/image` names: in the eyes' runtime folder, which is
/// memory, and emptied when the eyes stop.
pub const PATH: &str = "/run/lampos-eyes/camera.jpg";
/// A new frame at most this often, four a second: with the camera's ten a
/// second, one comes within the 500 ms the topic is declared to keep
/// (`ImageRef::declaration`) unless a look between two reads of the camera
/// runs past about 250 ms (the frames are read on the look's thread).
pub const EVERY: Duration = Duration::from_millis(250);
/// How long a message means the camera's picture now, as the faces' do
/// (`bus_out::LASTS`): with the camera shut nothing is said, and the last
/// one runs out.
pub const LASTS: Duration = Duration::from_secs(2);
/// The largest frame kept: any the camera can give
/// (`lamp_camera::MAX_FRAME_BYTES`). A 1280 by 960 frame is far smaller.
pub const MOST_BYTES: usize = lamp_camera::MAX_FRAME_BYTES;

/// The newest frame's file and its topic.
pub struct CameraImage {
    kept: Kept,
    /// The file's absolute path, as every message says it.
    path: String,
    out: Publisher,
    /// When the last frame was said, by the monotonic clock; none since the
    /// camera opened.
    said_at_us: Option<u64>,
    /// A frame that could not be said has been told to the journal since
    /// the last one that was: once, not four times a second.
    told: bool,
}

impl CameraImage {
    /// The stream, if the eyes' environment turns it on ([`Self::when`]).
    pub fn from_environment() -> Option<Self> {
        Self::when(
            std::env::var(ENVIRONMENT).ok().as_deref(),
            std::env::var(crate::bus_out::ENVIRONMENT).ok().as_deref(),
            Bus::from_environment,
            Path::new(PATH),
        )
    }

    /// The stream when `switch` is `on` exactly and the bus switch is too,
    /// with its file at `path` and its topic on `bus`; otherwise none, and
    /// nothing is declared, written or said. A bus that can't be used is said
    /// once, and the eyes go on without the stream.
    pub fn when(
        switch: Option<&str>,
        bus_switch: Option<&str>,
        bus: impl FnOnce() -> io::Result<Bus>,
        path: &Path,
    ) -> Option<Self> {
        if switch != Some("on") {
            return None;
        }
        if bus_switch != Some("on") {
            eprintln!(
                "lamp-eyes: {ENVIRONMENT} is on without the bus (LAMP_BUS=on): {} is not said, and no frame is kept for it",
                ImageRef::TOPIC
            );
            return None;
        }
        match bus().and_then(|bus| Self::new(&bus, path)) {
            Ok(image) => {
                eprintln!(
                    "lamp-eyes: {} said on the bus ({ENVIRONMENT}=on): the camera's newest frame in {} (0640), at most every {} ms while the camera is open",
                    ImageRef::TOPIC,
                    path.display(),
                    EVERY.as_millis()
                );
                Some(image)
            }
            Err(error) => {
                eprintln!("lamp-eyes: {} is not said: {error}", ImageRef::TOPIC);
                None
            }
        }
    }

    /// The file at `path`, an absolute UTF-8 path, and the topic declared on
    /// `bus`.
    pub fn new(bus: &Bus, path: &Path) -> io::Result<Self> {
        let text = path
            .to_str()
            .filter(|_| path.is_absolute())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "the camera image's file is not an absolute UTF-8 path",
                )
            })?
            .to_owned();
        let mut out = bus.publisher_declared(
            ImageRef::TOPIC,
            &ImageRef::declaration(),
            crate::bus_out::SOURCE,
        )?;
        out.expires_after(Some(LASTS));
        Ok(Self {
            kept: Kept::up_to(path.to_path_buf(), MOST_BYTES).shared(),
            path: text,
            out,
            said_at_us: None,
            told: false,
        })
    }

    /// The camera's newest frame, captured at `captured_us` by
    /// CLOCK_MONOTONIC (0 when the driver gave no time): kept and said if
    /// [`EVERY`] has passed since the last one. Whether it was.
    pub fn frame(&mut self, jpeg: &[u8], captured_us: u64) -> bool {
        let now_unix_us = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |since| since.as_micros() as u64);
        self.frame_at(jpeg, captured_us, lamp_ipc::monotonic_us(), now_unix_us)
    }

    /// [`Self::frame`] at `now_us` by the monotonic clock and `now_unix_us`
    /// by the wall clock.
    pub fn frame_at(
        &mut self,
        jpeg: &[u8],
        captured_us: u64,
        now_us: u64,
        now_unix_us: u64,
    ) -> bool {
        if self
            .said_at_us
            .is_some_and(|at| now_us.saturating_sub(at) < EVERY.as_micros() as u64)
        {
            return false;
        }
        let said = jpeg_size(jpeg)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "a frame with no size"))
            .and_then(|(width, height)| {
                // The file first, so the message never names a frame not
                // yet in place.
                self.kept.keep(jpeg)?;
                let image = ImageRef {
                    path: self.path.clone(),
                    width,
                    height,
                    encoding: "jpeg".into(),
                    stamp: stamp(captured_us, now_us, now_unix_us),
                };
                self.out.publish_json(now_us, &image).map(|_| image)
            });
        match said {
            Ok(image) => {
                if self.said_at_us.is_none() {
                    eprintln!(
                        "lamp-eyes: {}: the first frame since the camera opened, {} by {}, {} KB",
                        ImageRef::TOPIC,
                        image.width,
                        image.height,
                        jpeg.len() / 1024
                    );
                }
                (self.said_at_us, self.told) = (Some(now_us), false);
                true
            }
            Err(error) => {
                if !std::mem::replace(&mut self.told, true) {
                    eprintln!("lamp-eyes: {}: a frame not said: {error}", ImageRef::TOPIC);
                }
                false
            }
        }
    }

    /// The camera closed, for whatever reason: its file goes at once, and
    /// the next frame is said as soon as one comes.
    pub fn closed(&mut self) {
        self.kept.forget();
        self.said_at_us = None;
    }

    /// That the eyes are there while nothing is said (the camera shut), so
    /// a subscriber sees the topic late, not its source gone. Costs nothing
    /// when shown a moment ago.
    pub fn alive(&mut self) {
        let _ = self.out.alive();
    }
}

/// A JPEG's width and height from its frame header (a SOF segment), looked
/// for up to the start of its scan; none without one or with no pixels.
pub fn jpeg_size(jpeg: &[u8]) -> Option<(u32, u32)> {
    if !jpeg.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let mut at = 2usize;
    // Segments: marker, length, contents.
    while let Some(&[0xff, marker, high, low]) = jpeg.get(at..at + 4) {
        // A frame header is SOF0 to SOF15, but for DHT, JPG and DAC: its
        // precision, then its height and width.
        if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            let &[height_high, height_low, width_high, width_low] = jpeg.get(at + 5..at + 9)?
            else {
                return None;
            };
            let height = u32::from(u16::from_be_bytes([height_high, height_low]));
            let width = u32::from(u16::from_be_bytes([width_high, width_low]));
            return (width > 0 && height > 0).then_some((width, height));
        }
        if marker == 0xda {
            return None;
        }
        at += 2 + usize::from(u16::from_be_bytes([high, low]));
    }
    None
}

/// When a frame captured at `captured_us` by the monotonic clock was, in
/// seconds since 1970 (ROS's stamp): the wall clock now less the frame's
/// age. A frame with no capture time (0), or one ahead of now, is now.
pub fn stamp(captured_us: u64, now_us: u64, now_unix_us: u64) -> f64 {
    let age_us = if captured_us == 0 {
        0
    } else {
        now_us.saturating_sub(captured_us)
    };
    now_unix_us.saturating_sub(age_us) as f64 / 1e6
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

    /// A short bus root: a subscriber's socket path holds 103 bytes at most.
    fn root(name: &str) -> PathBuf {
        let root = PathBuf::from(format!("/tmp/{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    /// A JPEG of `width` by `height` as an encoder makes it, with its own
    /// tables, as the lamp's camera gives (eyes.md, "What the model sees").
    fn jpeg(width: u16, height: u16) -> Vec<u8> {
        let rgb: Vec<u8> = (0..usize::from(width) * usize::from(height))
            .flat_map(|at| [(at % 251) as u8, 128, (at % 13) as u8])
            .collect();
        let mut out = Vec::new();
        jpeg_encoder::Encoder::new(&mut out, 80)
            .encode(&rgb, width, height, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        out
    }

    #[test]
    fn with_the_switch_on_a_frame_is_put_in_place_readable_and_said_on_camera_image() {
        let root = root("lci-on");
        let bus = Bus::new(&root).unwrap();
        let mut follow = bus
            .subscribe_typed(ImageRef::TOPIC, "follow", ImageRef::TYPE)
            .unwrap();
        let folder = root.join("eyes");
        fs::create_dir(&folder).unwrap();
        let path = folder.join("camera.jpg");
        // A half-written file an earlier run left, its owner's only: written
        // over, and the frame still readable by the group.
        let mut beside = path.clone().into_os_string();
        beside.push(".new");
        fs::write(&beside, b"half").unwrap();
        fs::set_permissions(&beside, fs::Permissions::from_mode(0o600)).unwrap();
        let mut image = CameraImage::when(Some("on"), Some("on"), || Ok(bus.clone()), &path)
            .expect("on with the bus");
        // Declared as lamp-msgs declares it, before anything is said.
        assert_eq!(
            bus.declaration(ImageRef::TOPIC).unwrap(),
            Some(ImageRef::declaration())
        );
        // Captured 30 ms before it is said, by the camera's monotonic clock.
        let (now_us, now_unix_us) = (5_000_000, 1_791_878_400_125_000);
        let frame = jpeg(64, 48);
        assert!(image.frame_at(&frame, now_us - 30_000, now_us, now_unix_us));
        let message = follow
            .recv(Duration::from_secs(2))
            .unwrap()
            .expect("a message on camera/image");
        let said: ImageRef = message.parse().unwrap();
        assert_eq!(
            said,
            ImageRef {
                path: path.to_str().unwrap().into(),
                width: 64,
                height: 48,
                encoding: "jpeg".into(),
                stamp: 1_791_878_400.095,
            }
        );
        assert_eq!(said.check(), Ok(()));
        assert_eq!(message.header.type_name.as_deref(), Some(ImageRef::TYPE));
        assert_eq!(message.header.source, crate::bus_out::SOURCE);
        assert_eq!(message.header.expires_ms, Some(2_000));
        // The file it names holds that frame whole, renamed into place with
        // nothing left beside it, readable by the group and nobody else.
        assert_eq!(fs::read(&path).unwrap(), frame);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        let mut decoder = zune_jpeg::JpegDecoder::new(fs::read(&path).unwrap());
        decoder.decode().expect("a decodable JPEG");
        assert_eq!(decoder.dimensions(), Some((64, 48)));
        // A reader that comes later finds it kept.
        let kept = bus.latest(ImageRef::TOPIC).unwrap().expect("kept");
        assert_eq!(kept.parse::<ImageRef>().unwrap(), said);
        // Within 250 ms of it the next frame waits; the file stays.
        let second = jpeg(32, 24);
        let soon = now_us + 100_000;
        assert!(!image.frame_at(&second, soon, soon, now_unix_us + 100_000));
        assert!(follow.recv(Duration::from_millis(100)).unwrap().is_none());
        assert_eq!(fs::read(&path).unwrap(), frame);
        // Once that has passed, it replaces the file and is said.
        let later = now_us + 260_000;
        assert!(image.frame_at(&second, later, later, now_unix_us + 260_000));
        let next: ImageRef = follow
            .recv(Duration::from_secs(2))
            .unwrap()
            .expect("the next frame")
            .parse()
            .unwrap();
        assert_eq!((next.width, next.height), (32, 24));
        assert_eq!(fs::read(&path).unwrap(), second);
        // A frame that isn't a whole JPEG is neither kept nor said: the last
        // good one stays.
        let cut = &second[..second.len() - 2];
        let after = later + 300_000;
        assert!(!image.frame_at(cut, after, after, now_unix_us + 560_000));
        assert!(follow.recv(Duration::from_millis(100)).unwrap().is_none());
        assert_eq!(fs::read(&path).unwrap(), second);
        // The camera closed: the file goes at once, and nothing is said.
        image.closed();
        assert!(!path.exists());
        assert!(follow.recv(Duration::from_millis(100)).unwrap().is_none());
        // Opened again, its first frame goes at once.
        let again = after + 10_000;
        assert!(image.frame_at(&frame, again, again, now_unix_us + 570_000));
        assert!(follow.recv(Duration::from_secs(2)).unwrap().is_some());
        assert!(path.exists());
        // The eyes end: nothing is left.
        drop(image);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn with_the_switch_off_nothing_is_declared_written_or_said() {
        let root = root("lci-off");
        let bus = Bus::new(&root).unwrap();
        let mut follow = bus
            .subscribe_typed(ImageRef::TOPIC, "follow", ImageRef::TYPE)
            .unwrap();
        let folder = root.join("eyes");
        fs::create_dir(&folder).unwrap();
        let path = folder.join("camera.jpg");
        // `on` exactly, and the bus on too; anything else is off.
        for (switch, bus_switch) in [
            (None, Some("on")),
            (Some(""), Some("on")),
            (Some("off"), Some("on")),
            (Some("ON"), Some("on")),
            (Some("1"), Some("on")),
            (Some("true"), Some("on")),
            (Some(" on"), Some("on")),
            (Some("on"), None),
            (Some("on"), Some("off")),
        ] {
            assert!(
                CameraImage::when(switch, bus_switch, || Ok(bus.clone()), &path).is_none(),
                "{switch:?} with the bus {bus_switch:?}"
            );
        }
        assert_eq!(bus.declaration(ImageRef::TOPIC).unwrap(), None);
        assert!(bus.latest(ImageRef::TOPIC).unwrap().is_none());
        assert!(bus.publishers(ImageRef::TOPIC).unwrap().is_empty());
        assert!(follow.recv(Duration::from_millis(200)).unwrap().is_none());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        // On, with a bus that can't be used: none, and the eyes go on.
        assert!(
            CameraImage::when(
                Some("on"),
                Some("on"),
                || Err(io::Error::other("no bus")),
                &path
            )
            .is_none()
        );
        // A relative file is refused before anything is declared.
        assert!(CameraImage::new(&bus, Path::new("camera.jpg")).is_err());
        assert_eq!(bus.declaration(ImageRef::TOPIC).unwrap(), None);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_frames_size_is_read_from_its_header_up_to_the_scan() {
        assert_eq!(jpeg_size(&jpeg(64, 48)), Some((64, 48)));
        assert_eq!(jpeg_size(&jpeg(1280, 960)), Some((1280, 960)));
        // Not a JPEG, cut before its frame header, or none before the scan.
        let whole = jpeg(64, 48);
        assert_eq!(jpeg_size(b""), None);
        assert_eq!(jpeg_size(&whole[1..]), None);
        assert_eq!(jpeg_size(&whole[..20]), None);
        let mut no_header = vec![0xff, 0xd8];
        no_header.extend([0xff, 0xdb, 0x00, 0x04, 0x00, 0x00]);
        no_header.extend([0xff, 0xda, 0x00, 0x08, 0, 0, 0, 0, 0, 0, 0xff, 0xd9]);
        assert_eq!(jpeg_size(&no_header), None);
        // A header with no rows is no size.
        let mut empty = vec![0xff, 0xd8, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0, 0, 0, 64];
        empty.extend([1, 1, 0x11, 0]);
        assert_eq!(jpeg_size(&empty), None);
    }

    #[test]
    fn a_frames_stamp_is_its_capture_on_the_wall_clock() {
        // 40 ms old by the monotonic clock: 40 ms before the wall clock now.
        assert_eq!(
            stamp(960_000, 1_000_000, 1_791_878_400_000_000),
            1_791_878_399.96
        );
        // No capture time, or one ahead of now: now.
        assert_eq!(stamp(0, 1_000_000, 1_791_878_400_000_000), 1_791_878_400.0);
        assert_eq!(
            stamp(2_000_000, 1_000_000, 1_791_878_400_000_000),
            1_791_878_400.0
        );
    }
}
