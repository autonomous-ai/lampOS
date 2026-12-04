//! Follow the app's shared kit choice without restarting the eyes.
use super::{CameraImage, EVERY, PATH};
use lamp_bus::Bus;
use std::{io, path::Path};

/// A live kit reader around the existing permission-checked frame writer.
/// No publisher or frame file is created while initially Off.
pub struct Stream {
    explicit: bool,
    bus_on: bool,
    enabled: bool,
    checked_at: Option<u64>,
    image: Option<CameraImage>,
    told: bool,
}

impl Stream {
    pub fn from_environment() -> Self {
        Self::new(
            std::env::var(super::ENVIRONMENT).ok().as_deref(),
            std::env::var(crate::bus_out::ENVIRONMENT).ok().as_deref(),
        )
    }

    fn new(explicit: Option<&str>, bus: Option<&str>) -> Self {
        Self {
            explicit: explicit == Some("on"),
            bus_on: bus == Some("on"),
            enabled: false,
            checked_at: None,
            image: None,
            told: false,
        }
    }

    /// Every eyes turn: retry any cleanup debt, even between switch checks.
    /// Switch reads and failed publisher creation are limited to four a second.
    pub fn alive(&mut self, held: Option<u64>) {
        self.update(
            lamp_ipc::monotonic_us(),
            held,
            lamp_msgs::kit::on,
            Bus::from_environment,
            Path::new(PATH),
        );
    }

    fn update(
        &mut self,
        now_us: u64,
        held: Option<u64>,
        kit_on: impl FnOnce() -> bool,
        bus: impl FnOnce() -> io::Result<Bus>,
        path: &Path,
    ) {
        if self
            .checked_at
            .is_none_or(|at| now_us.saturating_sub(at) >= EVERY.as_micros() as u64)
        {
            self.checked_at = Some(now_us);
            self.enabled = self.bus_on && (self.explicit || kit_on());
            if !self.enabled {
                self.closed();
                self.told = false;
            } else if self.image.is_none() {
                match bus().and_then(|bus| CameraImage::new(&bus, path)) {
                    Ok(image) => {
                        self.image = Some(image);
                        self.told = false;
                        eprintln!(
                            "lamp-eyes: camera/image enabled by Connect SDK or the explicit camera-image opt-in"
                        );
                    }
                    Err(error) => {
                        if !std::mem::replace(&mut self.told, true) {
                            eprintln!("lamp-eyes: camera/image is not said: {error}");
                        }
                    }
                }
            }
        }
        if let Some(image) = self.image.as_mut() {
            image.alive(if self.enabled { held } else { None });
            // Retain a failed removal for the next turn, even after Off.
            if !self.enabled && !image.pending() {
                self.image = None;
            }
        }
    }

    /// Capture a camera grant only when there is an enabled writer.
    pub fn held(&self, held: Option<u64>) -> Option<u64> {
        held.filter(|_| self.enabled && self.image.is_some())
    }

    pub fn closed(&mut self) {
        if let Some(image) = self.image.as_mut() {
            image.closed();
        }
    }

    pub fn frame(
        &mut self,
        jpeg: &[u8],
        captured_us: u64,
        hold: u64,
        held: &dyn Fn() -> Option<u64>,
    ) -> bool {
        self.frame_while(jpeg, captured_us, hold, held, &lamp_msgs::kit::on)
    }

    fn frame_while(
        &mut self,
        jpeg: &[u8],
        captured_us: u64,
        hold: u64,
        held: &dyn Fn() -> Option<u64>,
        kit_on: &dyn Fn() -> bool,
    ) -> bool {
        if !self.enabled {
            return false;
        }
        let explicit = self.explicit;
        // Recheck the live flag at the existing write/rename/publication boundaries,
        // not just the periodic discovery check. Camera permission is always required.
        let still = || held().filter(|_| explicit || kit_on());
        self.image
            .as_mut()
            .is_some_and(|image| image.frame(jpeg, captured_us, hold, &still))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::Cell,
        fs,
        os::unix::fs::{MetadataExt, PermissionsExt},
        path::PathBuf,
    };

    struct Place {
        root: PathBuf,
        path: PathBuf,
        flag: PathBuf,
        owner: u32,
    }
    impl Place {
        fn new(name: &str) -> Self {
            let root =
                PathBuf::from("/tmp").join(format!("kit-image-{name}-{}", std::process::id()));
            fs::create_dir_all(root.join("config/developer")).unwrap();
            for dir in [root.join("config"), root.join("config/developer")] {
                fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
            }
            let owner = fs::metadata(&root).unwrap().uid();
            Self {
                path: root.join("camera.jpg"),
                flag: root.join("config/developer/on"),
                root,
                owner,
            }
        }
        fn kit(&self) -> bool {
            lamp_msgs::kit::read(&self.flag, self.owner).unwrap_or(false)
        }
        fn on(&self) {
            fs::write(&self.flag, lamp_msgs::kit::ON).unwrap();
            fs::set_permissions(&self.flag, fs::Permissions::from_mode(0o644)).unwrap();
        }
        fn update(&self, stream: &mut Stream, now: u64) {
            stream.update(
                now,
                Some(7),
                || self.kit(),
                || Bus::new(self.root.join("bus")),
                &self.path,
            );
        }
        fn jpeg(&self) -> Vec<u8> {
            let mut jpeg = Vec::new();
            jpeg_encoder::Encoder::new(&mut jpeg, 80)
                .encode(&[128; 16 * 16 * 3], 16, 16, jpeg_encoder::ColorType::Rgb)
                .unwrap();
            jpeg
        }
    }
    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn shared_choice_enables_disables_and_reenables_without_restart() {
        let at = Place::new("toggle");
        let mut stream = Stream::new(None, Some("on"));
        at.update(&mut stream, 0);
        assert!(stream.image.is_none());
        assert!(
            !at.root.join("bus").exists(),
            "default Off must not declare a topic"
        );
        at.on();
        at.update(&mut stream, 249_999);
        assert!(stream.image.is_none());
        at.update(&mut stream, 250_000);
        assert_eq!(stream.held(Some(7)), Some(7));
        assert!(stream.frame_while(&at.jpeg(), 0, 7, &|| Some(7), &|| at.kit()));
        assert!(at.path.exists());
        // Invalid flags, like removed flags, fail closed through the shared reader.
        fs::write(&at.flag, "invalid\n").unwrap();
        at.update(&mut stream, 500_000);
        assert!(!at.path.exists());
        assert!(stream.image.is_none());
        assert_eq!(stream.held(Some(7)), None);
        at.on();
        at.update(&mut stream, 750_000);
        assert!(stream.frame_while(&at.jpeg(), 0, 7, &|| Some(7), &|| at.kit()));
        fs::remove_file(&at.flag).unwrap();
        at.update(&mut stream, 1_000_000);
        assert!(!at.path.exists());
    }

    #[test]
    fn explicit_opt_in_still_requires_bus_and_camera_permission() {
        let at = Place::new("explicit");
        for value in [None, Some("off"), Some("true")] {
            let mut stream = Stream::new(value, Some("on"));
            at.update(&mut stream, 0);
            assert!(stream.image.is_none());
        }
        let mut no_bus = Stream::new(Some("on"), None);
        at.on();
        at.update(&mut no_bus, 0);
        assert!(no_bus.image.is_none());
        fs::remove_file(&at.flag).unwrap();
        let mut stream = Stream::new(Some("on"), Some("on"));
        at.update(&mut stream, 0);
        assert!(stream.frame_while(&at.jpeg(), 0, 7, &|| Some(7), &|| false));
        stream.alive(None);
        assert!(!at.path.exists());
        assert!(!stream.frame_while(&at.jpeg(), 0, 7, &|| None, &|| true));
    }

    #[test]
    fn switch_off_at_each_write_boundary_keeps_no_frame_and_says_nothing() {
        for boundary in 0..3 {
            let at = Place::new(&format!("boundary-{boundary}"));
            let mut stream = Stream::new(None, Some("on"));
            at.on();
            at.update(&mut stream, 0);
            let bus = Bus::new(at.root.join("bus")).unwrap();
            let mut follow = bus
                .subscribe_typed(
                    lamp_msgs::ImageRef::TOPIC,
                    "test",
                    lamp_msgs::ImageRef::TYPE,
                )
                .unwrap();
            let checks = Cell::new(0);
            let kit = || {
                let was = checks.replace(checks.get() + 1);
                if was == boundary {
                    fs::remove_file(&at.flag).unwrap();
                }
                at.kit()
            };
            assert!(!stream.frame_while(&at.jpeg(), 0, 7, &|| Some(7), &kit));
            assert_eq!(checks.get(), boundary + 1);
            assert!(!at.path.exists());
            assert!(!at.root.join("camera.jpg.new").exists());
            assert!(
                follow
                    .recv(std::time::Duration::from_millis(10))
                    .unwrap()
                    .is_none()
            );
        }
    }

    #[test]
    fn off_cleanup_debt_is_retried_between_switch_polls() {
        let at = Place::new("cleanup");
        let mut stream = Stream::new(None, Some("on"));
        at.on();
        at.update(&mut stream, 0);
        assert!(stream.frame_while(&at.jpeg(), 0, 7, &|| Some(7), &|| at.kit()));
        fs::remove_file(&at.flag).unwrap();
        fs::set_permissions(&at.root, fs::Permissions::from_mode(0o500)).unwrap();
        at.update(&mut stream, 250_000);
        if !rustix::process::geteuid().is_root() {
            assert!(stream.image.as_ref().unwrap().pending());
            assert!(at.path.exists());
        }
        fs::set_permissions(&at.root, fs::Permissions::from_mode(0o700)).unwrap();
        at.update(&mut stream, 250_001);
        assert!(!at.path.exists());
        assert!(stream.image.is_none());
    }

    #[test]
    fn local_first_and_repeated_toggle_cost() {
        let at = Place::new("cost");
        let frame = at.jpeg();
        let mut stream = Stream::new(None, Some("on"));
        let mut samples = Vec::new();
        for cycle in 0..8 {
            let start = std::time::Instant::now();
            at.on();
            at.update(&mut stream, cycle * 500_000);
            assert!(stream.frame_while(&frame, 0, 7, &|| Some(7), &|| at.kit()));
            samples.push(start.elapsed().as_micros());
            let start = std::time::Instant::now();
            fs::remove_file(&at.flag).unwrap();
            at.update(&mut stream, cycle * 500_000 + 250_000);
            assert!(!at.path.exists());
            eprintln!(
                "kit camera local Off cleanup {} us",
                start.elapsed().as_micros()
            );
        }
        eprintln!(
            "kit camera local On-to-file first/repeated us: {samples:?}; excludes the 0..250 ms poll phase, real camera and inference"
        );
    }

    #[test]
    fn bus_failure_retries_are_bounded_and_switch_reads_are_not_per_turn() {
        let at = Place::new("retry");
        let mut stream = Stream::new(None, Some("on"));
        let reads = Cell::new(0);
        let attempts = Cell::new(0);
        for now in 0..=500_000 {
            stream.update(
                now,
                Some(7),
                || {
                    reads.set(reads.get() + 1);
                    true
                },
                || {
                    attempts.set(attempts.get() + 1);
                    Err(io::Error::other("synthetic bus failure"))
                },
                &at.path,
            );
        }
        assert_eq!(reads.get(), 3);
        assert_eq!(attempts.get(), 3);
        assert!(!at.path.exists());
        at.on();
        at.update(&mut stream, 750_000);
        assert!(
            stream.image.is_some(),
            "a recovered bus starts without an eyes restart"
        );
    }
}
