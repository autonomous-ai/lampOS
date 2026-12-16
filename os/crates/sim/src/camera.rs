//! The host's camera as the eyes' sight: the newest frame in one JPEG file
//! (`DIR/sight.jpg`, the simulator's own picture, which only the stand-in eyes
//! read: they say it on `camera/image` for lamp-control and every other reader,
//! eyes.rs), kept while the camera is wanted (and for a while after), and
//! removed when the camera closes. The host's camera is
//! opened by `ffmpeg`, so one path serves every OS; its frames come through a
//! pipe, and each is warped to what the lamp's camera would see at the pose of
//! the head (`pose.rs`, `warp.rs`) before it is written: facing the person, the
//! picture as it is; turned away, moved across, faded, then black.
use crate::{
    pose::{self, Model},
    servo::Pose,
    warp::{self, Picture},
};
use std::{
    io::Read,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// The camera stays open this long after the last mark asked for it.
pub(crate) const KEEP_OPEN: Duration = Duration::from_secs(10);
/// The quality of the picture written.
const QUALITY: u8 = 80;

/// What turns the picture: where the servos are, and a gain on how far they
/// turned from the pose that faces the person.
#[derive(Clone)]
pub struct Warp {
    pub pose: Pose,
    pub gain: f64,
}

/// A camera that ended is opened again no sooner than this.
const RETRY_AFTER: Duration = Duration::from_secs(5);

pub struct Camera {
    sight: PathBuf,
    child: Option<Child>,
    asked: Option<Instant>,
    /// No new try to open before this: ffmpeg that ends at once (not
    /// installed, the camera busy, a format refused) is tried again every
    /// [`RETRY_AFTER`], not every tick.
    retry_at: Option<Instant>,
    warp: Option<Warp>,
    /// The thread that turns ffmpeg's pictures into the sight file, and the flag
    /// that tells it to write no more: `close` sets it and waits for the thread
    /// before it removes the file, so no picture comes back after the camera closed.
    pump: Option<(Arc<AtomicBool>, JoinHandle<()>)>,
}

impl Camera {
    pub fn new(sight: &Path, warp: Option<Warp>) -> Camera {
        Camera {
            sight: sight.to_owned(),
            child: None,
            asked: None,
            retry_at: None,
            warp,
            pump: None,
        }
    }

    /// Called often: `marked` is whether the camera should be open now; it
    /// stays open for [`KEEP_OPEN`] after the last time it should have been.
    pub fn step(&mut self, marked: bool) {
        if marked {
            self.asked = Some(Instant::now());
        }
        let wanted = self.asked.is_some_and(|at| at.elapsed() < KEEP_OPEN);
        if let Some(child) = &mut self.child
            && matches!(child.try_wait(), Ok(Some(_)))
        {
            self.child = None;
            self.retry_at = Some(Instant::now() + RETRY_AFTER);
            eprintln!(
                "lamp-sim: the host camera's ffmpeg ended (ffmpeg missing, camera busy or not allowed?); trying again in {} s",
                RETRY_AFTER.as_secs()
            );
        }
        let may_try = self.retry_at.is_none_or(|at| Instant::now() >= at);
        match (wanted, self.child.is_some()) {
            (true, false) if may_try => self.child = self.open(),
            (false, true) => self.close(),
            _ => {}
        }
    }

    fn open(&mut self) -> Option<Child> {
        // The device and the format reach the shell as environment values, never
        // as text of the script, so a value can't break out of it.
        let (format, default) = if cfg!(target_os = "macos") {
            ("avfoundation", "0")
        } else {
            ("v4l2", "/dev/video0")
        };
        let device = std::env::var("LAMP_SIM_CAMERA").unwrap_or_else(|_| default.to_owned());
        let (format, device, rate) = input_of(format, &device);
        let mut child = match ffmpeg_command(format, &device, rate, &self.sight).spawn() {
            Ok(child) => child,
            Err(error) => {
                eprintln!("lamp-sim: no camera: {error}");
                return None;
            }
        };
        let out = child.stdout.take()?;
        let (sight, warp) = (self.sight.clone(), self.warp.clone());
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = std::thread::spawn(move || pump(out, &sight, warp.as_ref(), &flag));
        self.pump = Some((stop, thread));
        Some(child)
    }

    fn close(&mut self) {
        // No more pictures from now on, whatever the pump still holds.
        if let Some((stop, _)) = &self.pump {
            stop.store(true, Ordering::SeqCst);
        }
        if let Some(mut child) = self.child.take() {
            let group = rustix::process::Pid::from_raw(child.id() as i32);
            if let Some(group) = group {
                let _ = rustix::process::kill_process_group(group, rustix::process::Signal::TERM);
            }
            // TERM first, a short wait for the shell, then KILL to the whole group
            // whatever the shell did: an ffmpeg that ignored TERM would otherwise
            // outlive its shell and hold the pipe (no process left is ESRCH, fine).
            let until = Instant::now() + Duration::from_secs(2);
            while Instant::now() < until && matches!(child.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(50));
            }
            if let Some(group) = group {
                let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
            }
            let _ = child.wait();
        }
        // ffmpeg is gone, so the pump ends at once; wait for it, then remove the file.
        if let Some((_, thread)) = self.pump.take() {
            let _ = thread.join();
        }
        // A picture the pump had written but not yet renamed goes too.
        let _ = std::fs::remove_file(self.sight.with_extension("jpg.tmp"));
        let _ = std::fs::remove_file(&self.sight);
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.close();
    }
}

/// The host camera's ffmpeg under a shell that watches lamp-sim: when lamp-sim goes (even killed), the camera closes with it. Its
/// pictures, JPEG after JPEG, go to the standard output. ffmpeg runs 10 nicer (`nice`): a picture is never worth the real voice's
/// capture loop on a busy computer, where a hold-up of 30 ms ends the voice. The device and the format reach the shell as environment
/// values, never as text of the script, so a value can't break out of it.
fn ffmpeg_command(format: &str, device: &str, rate: &str, sight: &Path) -> std::process::Command {
    let script = "${NICE:-} ffmpeg -loglevel error -nostdin -f \"$FORMAT\" $RATE -i \"$DEVICE\" \
         -vf fps=6,scale=320:-1 -q:v 5 -f mjpeg - & F=$!; \
         while kill -0 \"$OWNER\" 2>/dev/null && kill -0 $F 2>/dev/null; do sleep 1; done; \
         kill $F 2>/dev/null; rm -f \"$SIGHT\"";
    let mut command = crate::keys::command("sh");
    command
        .args(["-c", script])
        .env("FORMAT", format)
        .env("DEVICE", device)
        .env("RATE", rate)
        .env("SIGHT", sight)
        .env("OWNER", std::process::id().to_string())
        .env("NICE", "nice -n 10")
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

/// Reads the camera's JPEGs from `out` until it ends, and writes each, warped
/// by the head's pose, as the sight file (whole or not at all).
fn pump(mut out: ChildStdout, sight: &Path, warp: Option<&Warp>, stop: &AtomicBool) {
    let model = Model::shipped();
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 65_536];
    let temp = sight.with_extension("jpg.tmp");
    loop {
        match out.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(_) if stop.load(Ordering::SeqCst) => return,
            Ok(n) => buffer.extend_from_slice(&chunk[..n]),
        }
        while let Some((start, end)) = frame(&buffer) {
            let jpeg = &buffer[start..end];
            let written = match warp {
                Some(warp) => warped(jpeg, &model, warp),
                None => Some(jpeg.to_vec()),
            };
            if let Some(bytes) = written
                && !stop.load(Ordering::SeqCst)
                && std::fs::write(&temp, bytes).is_ok()
                && !stop.load(Ordering::SeqCst)
            {
                let _ = std::fs::rename(&temp, sight);
            }
            buffer.drain(..end);
        }
        // Never hold more than a few frames of a stream that has no frames in it.
        if buffer.len() > 4 * 1024 * 1024 {
            buffer.clear();
        }
    }
}

/// The first whole JPEG in `bytes`, as its start and end (past its last byte):
/// from the first start-of-image to the first end-of-image after it (the entropy
/// coded data stuffs every 0xFF, so an 0xFFD9 is the end). This is right for
/// ffmpeg's plain MJPEG, which carries no embedded thumbnail (a JPEG inside the
/// JPEG would end the picture at the thumbnail's end).
/// One picture from the page's camera (`--page`) as the lamp's sight: turned with the head as the host camera's is, written whole, 0600.
/// A picture that is not one is passed over.
pub(crate) fn sight_from(jpeg: &[u8], sight: &Path, warp: Option<&Warp>) {
    if frame(jpeg) != Some((0, jpeg.len())) {
        return;
    }
    let turned = warp.map(|warp| warped(jpeg, &Model::shipped(), warp));
    let bytes = match &turned {
        Some(Some(bytes)) => bytes.as_slice(),
        Some(None) => return,
        None => jpeg,
    };
    let _ = put_private(&sight.with_extension("jpg.tmp"), sight, bytes);
}

/// `bytes` as the file `at`, whole and for this account only (0600): written beside it at `temp`, then renamed over it.
pub(crate) fn put_private(temp: &Path, at: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let _ = std::fs::remove_file(temp);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(temp)?;
    std::io::Write::write_all(&mut file, bytes)?;
    std::fs::rename(temp, at)
}

pub fn frame(bytes: &[u8]) -> Option<(usize, usize)> {
    let start = bytes.windows(2).position(|w| w == [0xff, 0xd8])?;
    let end = bytes[start + 2..]
        .windows(2)
        .position(|w| w == [0xff, 0xd9])?
        + start
        + 4;
    Some((start, end))
}

/// The input `ffmpeg` is given for `LAMP_SIM_CAMERA`: the host's camera (`format`, the
/// device, 15 frames a second asked of it), or, when the value starts with `lavfi:`, a
/// picture ffmpeg makes itself (`lavfi:testsrc2=size=320x180:rate=15`, a test pattern in
/// place of the camera: the room's picture of a test, or of a machine with no webcam;
/// its own rate, no host device opened). A lavfi source can read local files (`movie=...`):
/// fine, because only the developer's own environment sets `LAMP_SIM_CAMERA`, never a request.
fn input_of<'a>(format: &'a str, device: &'a str) -> (&'a str, String, &'static str) {
    match device.strip_prefix("lavfi:") {
        Some(source) => ("lavfi", source.to_owned(), ""),
        None => (format, device.to_owned(), "-framerate 15"),
    }
}

/// `jpeg` as the camera would see it at the head's pose now, as a JPEG.
fn warped(jpeg: &[u8], model: &Model, warp: &Warp) -> Option<Vec<u8>> {
    use zune_jpeg::{
        JpegDecoder,
        zune_core::{colorspace::ColorSpace, options::DecoderOptions},
    };
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(jpeg, options);
    let rgb = decoder.decode().ok()?;
    let (width, height) = decoder.dimensions()?;
    let counts: [f64; 5] = std::array::from_fn(|i| f64::from(warp.pose[i].load(Ordering::Relaxed)));
    let m = pose::relative(model, counts, warp.gain);
    let picture = warp::turned(&Picture { width, height, rgb }, &m);
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, QUALITY)
        .encode(
            &picture.rgb,
            u16::try_from(picture.width).ok()?,
            u16::try_from(picture.height).ok()?,
            jpeg_encoder::ColorType::Rgb,
        )
        .ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The camera's ffmpeg runs 10 nicer than lamp-sim, so a picture cannot take the CPU from the real voice's capture loop: a stub
    /// `ffmpeg` first on the PATH says its own niceness.
    #[test]
    fn the_cameras_ffmpeg_runs_ten_nicer_than_lamp_sim() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::test_root().join(format!("lsm-camera-nice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let stub = dir.join("ffmpeg");
        std::fs::write(&stub, "#!/bin/sh\nps -o ni= -p $$ > \"$NICE_NOTE\"\n").unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        let note = dir.join("ni");
        let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap());
        let mut child = ffmpeg_command("v4l2", "/dev/video-test", "", &dir.join("sight.jpg"))
            .env("PATH", path)
            .env("NICE_NOTE", &note)
            .spawn()
            .unwrap();
        child.wait().unwrap();
        let ps = |pid: u32| -> i32 {
            let out = std::process::Command::new("ps")
                .args(["-o", "ni=", "-p", &pid.to_string()])
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
        };
        let mine = ps(std::process::id());
        let theirs: i32 = std::fs::read_to_string(&note)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert_eq!(
            theirs,
            (mine + 10).min(19),
            "ffmpeg is 10 nicer than lamp-sim"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_frame_runs_from_its_start_to_its_end_and_a_cut_one_waits() {
        let bytes = [0, 0, 0xff, 0xd8, 1, 2, 3, 0xff, 0xd9, 0xff, 0xd8, 9];
        assert_eq!(frame(&bytes), Some((2, 9)));
        assert_eq!(frame(&bytes[9..]), None);
        assert_eq!(frame(&[0xff, 0xd8, 1, 2]), None);
    }

    #[test]
    fn a_lavfi_value_is_a_test_pattern_and_anything_else_is_the_hosts_camera() {
        assert_eq!(
            input_of("v4l2", "lavfi:testsrc2=size=320x180:rate=15"),
            ("lavfi", "testsrc2=size=320x180:rate=15".to_owned(), "")
        );
        assert_eq!(
            input_of("v4l2", "/dev/video2"),
            ("v4l2", "/dev/video2".to_owned(), "-framerate 15")
        );
        assert_eq!(
            input_of("avfoundation", "0"),
            ("avfoundation", "0".to_owned(), "-framerate 15")
        );
    }
}
